use std::{
	cell::{Cell, RefCell},
	collections::HashMap,
	rc::Rc,
	time::Instant,
};

use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, TreeInfo, TreeUpdate};
use accesskit_windows::SubclassingAdapter;
use windows::Win32::Foundation::HWND;
use wxdragon::{prelude::*, widgets::scrolled_window::ScrollBarConfig};

const ROOT_ID: NodeId = NodeId(1);
/// Row ids start here; they're never reused, so a screen reader never mistakes
/// a new row for one it already knows.
const FIRST_ROW_ID: u64 = 16;
const HALF_WINDOW: usize = 100;
const MARGIN: usize = 20;
const TYPE_AHEAD_RESET_MS: u128 = 1000;
const ROW_PADDING: i32 = 12;
const WX_WANTS_CHARS: i64 = 0x0004_0000;

struct Row {
	id: u64,
	key: String,
	text: String,
	checked: bool,
	units: u8,
	measured: bool,
}

#[derive(Default)]
struct State {
	rows: Vec<Row>,
	next_id: u64,
	selected: Option<usize>,
	hovered: Option<usize>,
	top: usize,
	top_offset: i32,
	row_height: i32,
	scrollbar: (usize, i32),
	/// The rows described to the screen reader.
	exposed: std::ops::Range<usize>,
	/// The label the screen reader has for the focused row, while its text has
	/// changed under it: a changed name on the focused item makes NVDA read it
	/// again, so the new text is only described once the cursor leaves it.
	frozen: Option<(u64, String)>,
	search: String,
	last_search: Option<Instant>,
	before: usize,
	after: usize,
	checkable: bool,
	/// Rows Page Up and Page Down move; 0 is a screenful.
	page_step: usize,
	measured_width: i32,
	starts: Vec<usize>,
	/// Messages that arrived while the newest wasn't in view, for the jump
	/// button's badge.
	unseen: usize,
	/// Where the jump-to-latest button was last drawn: centre x, centre y,
	/// radius.
	jump_button: Option<(i32, i32, i32)>,
}

impl State {
	fn new_row(&mut self, key: &str, text: &str) -> Row {
		let id = self.next_id.max(FIRST_ROW_ID);
		self.next_id = id + 1;
		Row { id, key: key.to_string(), text: text.to_string(), checked: false, units: 1, measured: false }
	}

	fn reflow(&mut self) {
		let mut at = 0;
		self.starts.clear();
		self.starts.reserve(self.rows.len() + 1);
		for row in &self.rows {
			self.starts.push(at);
			at += row.units as usize;
		}
		self.starts.push(at);
	}

	fn total_units(&self) -> usize {
		self.starts.last().copied().unwrap_or(0)
	}

	fn view_position(&self) -> usize {
		let height = self.row_height.max(1);
		let offset = self.top_offset.clamp(0, self.rows.get(self.top).map_or(0, |r| r.units as i32 * height - 1));
		self.start_of(self.top) * height as usize + offset as usize
	}

	fn start_of(&self, row: usize) -> usize {
		self.starts.get(row).copied().unwrap_or_else(|| self.total_units())
	}

	fn row_at_unit(&self, unit: usize) -> usize {
		self.starts.partition_point(|&s| s <= unit).saturating_sub(1).min(self.rows.len().saturating_sub(1))
	}

	fn expose(&mut self, force: bool) {
		let count = self.rows.len();
		let center = self.selected.unwrap_or(count.saturating_sub(1)).min(count.saturating_sub(1));
		let near_edge = |r: &std::ops::Range<usize>| {
			(r.start > 0 && center < r.start + MARGIN) || (r.end < count && center + MARGIN >= r.end)
		};
		if !force && self.exposed.end <= count && self.exposed.contains(&center) && !near_edge(&self.exposed) {
			return;
		}
		let start = center.saturating_sub(HALF_WINDOW);
		let end = (start + 2 * HALF_WINDOW).min(count);
		self.exposed = end.saturating_sub(2 * HALF_WINDOW).min(start)..end;
	}

	fn focus_id(&self) -> NodeId {
		self.selected.and_then(|i| self.rows.get(i)).map_or(ROOT_ID, |r| NodeId(r.id))
	}

	fn tree(&self, label: &str) -> TreeUpdate {
		let mut nodes = Vec::with_capacity(self.exposed.len() + 1);
		let mut children = Vec::with_capacity(self.exposed.len());
		for i in self.exposed.clone() {
			let Some(row) = self.rows.get(i) else { break };
			let mut node = Node::new(Role::ListBoxOption);
			let text = match &self.frozen {
				Some((id, text)) if *id == row.id => text.clone(),
				_ => row.text.clone(),
			};
			node.set_label(text);
			node.add_action(Action::Focus);
			node.add_action(Action::Click);
			node.set_position_in_set(self.before + i);
			if self.checkable {
				node.set_toggled(row.checked.into());
			}
			node.set_selected(self.selected == Some(i));
			children.push(NodeId(row.id));
			nodes.push((NodeId(row.id), node));
		}
		let mut root = Node::new(Role::ListBox);
		root.set_label(label.to_string());
		root.set_size_of_set(self.before + self.rows.len() + self.after);
		root.set_children(children);
		nodes.push((ROOT_ID, root));
		TreeUpdate { nodes, tree: None, focus: self.focus_id(), tree_id: accesskit::TreeId::ROOT }
	}

	/// Replaces the rows, giving a row whose key was already there the same
	/// id, and keeping the cursor and the top row on their keys. A cursor row
	/// whose text changed keeps its old text for the screen reader while the
	/// list has focus, as `set_string` does.
	fn replace_keyed(&mut self, keys: &[&str], texts: &[&str], has_focus: bool) {
		let old = std::mem::take(&mut self.rows);
		let key_at = |i: Option<usize>| i.and_then(|i| old.get(i)).map(|r| r.key.clone()).filter(|k| !k.is_empty());
		let (selected_key, top_key) = (key_at(self.selected), key_at(Some(self.top)));
		let mut kept: HashMap<String, Row> = HashMap::with_capacity(old.len());
		for row in old {
			if !row.key.is_empty() {
				kept.entry(row.key.clone()).or_insert(row);
			}
		}
		let mut rows = Vec::with_capacity(texts.len());
		let mut cursor_text = None;
		for (i, text) in texts.iter().enumerate() {
			let key = keys.get(i).copied().unwrap_or("");
			match kept.remove(key) {
				Some(old) if !key.is_empty() => {
					// Its height stays until it's measured again, so the rows
					// below don't jump.
					let measured = old.measured && old.text == *text;
					let row = Row {
						id: old.id,
						key: old.key,
						text: text.to_string(),
						checked: false,
						units: old.units,
						measured,
					};
					if selected_key.as_deref() == Some(key) {
						cursor_text = Some((old.id, old.text));
					}
					rows.push(row);
				}
				_ => rows.push(self.new_row(key, text)),
			}
		}
		let position = |key: &Option<String>| key.as_ref().and_then(|k| rows.iter().position(|r| &r.key == k));
		self.selected = position(&selected_key);
		let top = position(&top_key);
		self.top = top.unwrap_or(0);
		if top.is_none() {
			self.top_offset = 0;
		}
		self.frozen = match (cursor_text, self.frozen.take()) {
			// Still frozen from an earlier change: the screen reader has the older text.
			(Some((id, _)), Some((fid, frozen))) if fid == id => Some((id, frozen)),
			(Some((id, old_text)), _) if has_focus && rows[self.selected.unwrap_or(0)].text != old_text => {
				Some((id, old_text))
			}
			_ => None,
		};
		self.rows = rows;
		self.reflow();
		self.expose(true);
	}

	fn index_of(&self, id: u64) -> Option<usize> {
		// A screen reader can only point at a described row, so look there first.
		self.rows[self.exposed.start.min(self.rows.len())..self.exposed.end.min(self.rows.len())]
			.iter()
			.position(|r| r.id == id)
			.map(|i| i + self.exposed.start)
			.or_else(|| self.rows.iter().position(|r| r.id == id))
	}
}

type SelectionCallback = Rc<dyn Fn(u32)>;

struct Shared {
	panel: ScrolledWindow,
	label: String,
	state: RefCell<State>,
	adapter: RefCell<Option<SubclassingAdapter>>,
	on_selection_changed: RefCell<Option<SelectionCallback>>,
	on_toggled: RefCell<Option<SelectionCallback>>,
	on_typed: RefCell<Option<Rc<dyn Fn(char) -> bool>>>,
	on_context_menu: RefCell<Option<Rc<dyn Fn()>>>,
	on_media_action: RefCell<Option<Rc<dyn Fn(crate::UiCommand)>>>,
	looks: RefCell<Option<LookSource>>,
	on_scrolled: RefCell<Option<Rc<dyn Fn(u32, u32)>>>,
	date_source: RefCell<Option<Rc<dyn Fn(usize) -> Option<String>>>>,
	on_jump: RefCell<Option<Rc<dyn Fn()>>>,
	on_cursor_placed: RefCell<Option<Rc<dyn Fn()>>>,
	cursor_placed_pending: Cell<bool>,
	/// Where the view was at the last paint, and where the list itself last
	/// put it: a paint finding the view moved somewhere else means the user
	/// scrolled it (wheel, scrollbar).
	view_painted: Cell<i32>,
	view_placed: Cell<i32>,
	measure_pending: Cell<bool>,
	measure_retries: Cell<u8>,
}

type LookSource = Rc<dyn Fn(usize, &str) -> Option<super::message_art::Look>>;

thread_local! {
	static LISTS: RefCell<Vec<Rc<Shared>>> = const { RefCell::new(Vec::new()) };
}

struct Activation {
	shared: Rc<Shared>,
}

impl ActivationHandler for Activation {
	fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
		let state = self.shared.state.try_borrow().ok()?;
		let mut update = state.tree(&self.shared.label);
		update.tree = Some(TreeInfo::new(ROOT_ID));
		Some(update)
	}
}

/// A screen reader asking to move to a row (NVDA's object navigation, say).
/// It may come from another thread, so it's handed to the UI thread.
struct Actions {
	slot: usize,
}

impl ActionHandler for Actions {
	fn do_action(&mut self, request: ActionRequest) {
		if !matches!(request.action, Action::Focus | Action::Click) {
			return;
		}
		let slot = self.slot;
		let id = request.target_node.0;
		let click = request.action == Action::Click;
		wxdragon::call_after(Box::new(move || {
			if let Some(list) = MessageList::from_slot(slot) {
				list.select_by_user_id(id);
				// A screen reader's default action on a check box row checks it.
				if click && let Some(index) = list.get_selection() {
					list.toggle_by_user(index as usize);
				}
			}
		}));
	}
}

#[derive(Clone, Copy)]
pub struct MessageList {
	panel: ScrolledWindow,
	slot: usize,
}

impl WxWidget for MessageList {
	fn handle_ptr(&self) -> *mut wxdragon::ffi::wxd_Window_t {
		self.panel.handle_ptr()
	}
}

impl std::ops::Deref for MessageList {
	type Target = ScrolledWindow;

	fn deref(&self) -> &ScrolledWindow {
		&self.panel
	}
}

impl MessageList {
	/// Builds the list. Must run before its window is first shown (AccessKit
	/// hooks the window then). `label` is what a screen reader calls the list.
	pub fn new(parent: &impl WxWidget, label: &str) -> Self {
		let panel = ScrolledWindow::builder(parent).with_style(ScrolledWindowStyle::VScroll).build();
		panel.set_name(label);
		unsafe {
			let ptr = panel.handle_ptr();
			wxdragon::ffi::wxd_Window_SetWindowStyle(
				ptr,
				wxdragon::ffi::wxd_Window_GetWindowStyle(ptr) | WX_WANTS_CHARS,
			);
		}
		unsafe {
			use windows::Win32::UI::WindowsAndMessaging::{
				GWL_STYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_TABSTOP,
			};
			let hwnd = HWND(panel.get_handle().cast());
			SetWindowLongPtrW(hwnd, GWL_STYLE, GetWindowLongPtrW(hwnd, GWL_STYLE) | WS_TABSTOP.0 as isize);
		}
		panel.set_background_style(BackgroundStyle::Paint);
		panel.set_background_color(SystemSettings::get_colour(SystemColour::Window));
		panel.set_foreground_color(SystemSettings::get_colour(SystemColour::WindowText));
		let shared = Rc::new(Shared {
			panel,
			label: label.to_string(),
			state: RefCell::new(State {
				next_id: FIRST_ROW_ID,
				row_height: panel.get_char_height().max(1) + ROW_PADDING,
				starts: vec![0],
				..Default::default()
			}),
			adapter: RefCell::new(None),
			on_selection_changed: RefCell::new(None),
			on_toggled: RefCell::new(None),
			on_typed: RefCell::new(None),
			on_context_menu: RefCell::new(None),
			on_media_action: RefCell::new(None),
			on_scrolled: RefCell::new(None),
			on_cursor_placed: RefCell::new(None),
			cursor_placed_pending: Cell::new(false),
			date_source: RefCell::new(None),
			on_jump: RefCell::new(None),
			view_painted: Cell::new(0),
			view_placed: Cell::new(0),
			looks: RefCell::new(None),
			measure_pending: Cell::new(false),
			measure_retries: Cell::new(0),
		});
		let slot = LISTS.with(|l| {
			let mut l = l.borrow_mut();
			l.push(shared.clone());
			l.len() - 1
		});
		let adapter = SubclassingAdapter::new(
			// accesskit_windows has its own windows crate version, and with it its own HWND.
			accesskit_windows::HWND(panel.get_handle().cast()),
			Activation { shared: shared.clone() },
			Actions { slot },
		);
		*shared.adapter.borrow_mut() = Some(adapter);
		let list = Self { panel, slot };
		list.bind_events();
		list
	}

	fn from_slot(slot: usize) -> Option<Self> {
		LISTS.with(|l| l.borrow().get(slot).map(|shared| Self { panel: shared.panel, slot }))
	}

	fn shared(&self) -> Rc<Shared> {
		LISTS.with(|l| l.borrow()[self.slot].clone())
	}

	pub fn get_count(&self) -> u32 {
		self.shared().state.borrow().rows.len() as u32
	}

	pub fn on_context_menu(&self, callback: impl Fn() + 'static) {
		*self.shared().on_context_menu.borrow_mut() = Some(Rc::new(callback));
	}

	pub fn on_media_action(&self, callback: impl Fn(crate::UiCommand) + 'static) {
		*self.shared().on_media_action.borrow_mut() = Some(Rc::new(callback));
	}

	fn show_context_menu(&self) {
		let callback = self.shared().on_context_menu.borrow().clone();
		if let Some(callback) = callback {
			callback();
		}
	}

	pub fn get_selection(&self) -> Option<u32> {
		self.shared().state.borrow().selected.map(|i| i as u32)
	}

	pub fn get_string(&self, index: u32) -> Option<String> {
		self.shared().state.borrow().rows.get(index as usize).map(|r| r.text.clone())
	}

	/// Selects (or, with `select` false, deselects) a row without firing
	/// `on_selection_changed`, as `ListBox::set_selection` does. The screen
	/// reader still follows it.
	pub fn set_selection(&self, index: u32, select: bool) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			let index = index as usize;
			if select {
				if index >= state.rows.len() {
					return;
				}
				state.selected = Some(index);
			} else if state.selected == Some(index) {
				state.selected = None;
			} else {
				return;
			}
		}
		self.after_cursor_move(&shared);
		self.notify_cursor_placed(&shared);
	}

	/// Runs the `on_cursor_placed` callback once the caller is done, since
	/// callers often hold app state that the callback reads.
	fn notify_cursor_placed(&self, shared: &Rc<Shared>) {
		if shared.on_cursor_placed.borrow().is_none() || shared.cursor_placed_pending.replace(true) {
			return;
		}
		let slot = self.slot;
		wxdragon::call_after(Box::new(move || {
			let Some(list) = MessageList::from_slot(slot) else { return };
			let shared = list.shared();
			shared.cursor_placed_pending.set(false);
			let callback = shared.on_cursor_placed.borrow().clone();
			if let Some(callback) = callback {
				callback();
			}
		}));
	}

	pub fn set_string(&self, index: u32, text: &str) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			let index = index as usize;
			let selected = state.selected == Some(index);
			let Some(row) = state.rows.get_mut(index) else { return };
			if row.text == text {
				return;
			}
			row.measured = false;
			let (id, old) = (row.id, std::mem::replace(&mut row.text, text.to_string()));
			if selected && self.panel.has_focus() && state.frozen.as_ref().is_none_or(|(fid, _)| *fid != id) {
				state.frozen = Some((id, old));
			}
		}
		self.sync(&shared);
		self.panel.refresh(false, None);
		self.schedule_measure();
	}

	pub fn append(&self, text: &str) {
		self.insert_items(&[text], self.get_count());
	}

	pub fn append_keyed(&self, key: &str, text: &str) {
		self.insert_keyed_items(&[key], &[text], self.get_count());
	}

	pub fn append_items(&self, texts: &[&str]) {
		self.insert_items(texts, self.get_count());
	}

	pub fn insert(&self, text: &str, pos: usize) {
		self.insert_items(&[text], pos as u32);
	}

	pub fn insert_items(&self, texts: &[&str], pos: u32) {
		self.insert_keyed_items(&[], texts, pos);
	}

	pub fn insert_keyed_items(&self, keys: &[&str], texts: &[&str], pos: u32) {
		if texts.is_empty() {
			return;
		}
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			self.capture_view(&mut state);
			let pos = (pos as usize).min(state.rows.len());
			let had_rows = !state.rows.is_empty();
			let new: Vec<Row> =
				texts.iter().enumerate().map(|(i, t)| state.new_row(keys.get(i).copied().unwrap_or(""), t)).collect();
			state.rows.splice(pos..pos, new);
			let n = texts.len();
			if let Some(sel) = state.selected.filter(|&s| s >= pos) {
				state.selected = Some(sel + n);
			}
			if had_rows && state.top >= pos {
				state.top += n;
			}
			state.reflow();
			state.expose(true);
		}
		self.apply_view(&shared);
		self.sync(&shared);
		self.panel.refresh(false, None);
		self.schedule_measure();
	}

	pub fn delete(&self, index: u32) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			let index = index as usize;
			if index >= state.rows.len() {
				return;
			}
			self.capture_view(&mut state);
			state.rows.remove(index);
			state.selected = match state.selected {
				Some(s) if s == index => None,
				Some(s) if s > index => Some(s - 1),
				other => other,
			};
			if state.top > index {
				state.top -= 1;
			}
			state.top = state.top.min(state.rows.len().saturating_sub(1));
			state.reflow();
			state.expose(true);
		}
		self.apply_view(&shared);
		self.sync(&shared);
		self.panel.refresh(false, None);
	}

	pub fn set_items(&self, texts: &[&str]) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			let rows: Vec<Row> = texts.iter().map(|t| state.new_row("", t)).collect();
			state.rows = rows;
			state.selected = None;
			state.hovered = None;
			state.frozen = None;
			state.top = 0;
			state.top_offset = 0;
			state.reflow();
			state.expose(true);
		}
		self.apply_view(&shared);
		self.sync(&shared);
		self.panel.refresh(false, None);
		self.schedule_measure();
	}

	/// Replaces every row, each with the key at the same place in `keys` (a
	/// message id; empty for none). Unlike `set_items`, the selection stays on
	/// the row with the same key, if it's still there, and so does the top of
	/// the view; a row that keeps its key stays the same object to the screen
	/// reader, so the cursor row isn't read out again.
	pub fn set_keyed_items(&self, keys: &[&str], texts: &[&str]) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			self.capture_view(&mut state);
			state.replace_keyed(keys, texts, self.panel.has_focus());
		}
		self.apply_view(&shared);
		self.sync(&shared);
		self.panel.refresh(false, None);
		self.schedule_measure();
	}

	pub fn clear(&self) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			state.rows = Vec::new();
			state.selected = None;
			state.hovered = None;
			state.frozen = None;
			state.top = 0;
			state.exposed = 0..0;
			state.before = 0;
			state.after = 0;
			state.unseen = 0;
			state.reflow();
		}
		self.apply_view(&shared);
		self.sync(&shared);
		self.panel.refresh(false, None);
	}

	/// Numbers the rows as if `before` more came above them and `after` below:
	/// the chat's messages that aren't loaded, so the screen reader says "2 of
	/// 28000" for a window of a big chat.
	pub fn set_numbering(&self, before: usize, after: usize) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			if (state.before, state.after) == (before, after) {
				return;
			}
			state.before = before;
			state.after = after;
		}
		self.sync(&shared);
	}

	/// Gives every row a check box, as a `CheckListBox`: Space (or a screen
	/// reader's default action) checks the cursor row, and screen readers say
	/// "checked" / "not checked".
	pub fn set_checkable(&self, checkable: bool) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			state.checkable = checkable;
			state.rows.iter_mut().for_each(|r| r.measured = false);
		}
		self.sync(&shared);
		self.panel.refresh(false, None);
		self.schedule_measure();
	}

	/// How many rows Page Up and Page Down move; 0 is a screenful.
	pub fn set_page_step(&self, step: usize) {
		self.shared().state.borrow_mut().page_step = step;
	}

	pub fn is_checked(&self, index: u32) -> bool {
		self.shared().state.borrow().rows.get(index as usize).is_some_and(|r| r.checked)
	}

	pub fn check(&self, index: u32, checked: bool) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			let Some(row) = state.rows.get_mut(index as usize) else { return };
			if row.checked == checked {
				return;
			}
			row.checked = checked;
		}
		self.sync(&shared);
		self.panel.refresh(false, None);
	}

	/// Offers each character typed on the list (no Ctrl or Alt, not a space)
	/// to `callback`, which returns whether it took it.
	pub fn on_typed(&self, callback: impl Fn(char) -> bool + 'static) {
		*self.shared().on_typed.borrow_mut() = Some(Rc::new(callback));
	}

	pub fn on_toggled(&self, callback: impl Fn(u32) + 'static) {
		*self.shared().on_toggled.borrow_mut() = Some(Rc::new(callback));
	}

	/// Runs `callback` with the first and last rows in view whenever the user
	/// scrolls the view (wheel, scrollbar) without moving the cursor.
	/// The day a row belongs to, drawn as a pill at the top of the view while
	/// that day's own date row is scrolled out of sight. Drawing only.
	pub fn set_date_source(&self, source: impl Fn(usize) -> Option<String> + 'static) {
		*self.shared().date_source.borrow_mut() = Some(Rc::new(source));
	}

	/// Runs `callback` when the jump-to-latest button drawn over the list is
	/// clicked. The button is drawn only; End does the same from the keys.
	pub fn on_jump(&self, callback: impl Fn() + 'static) {
		*self.shared().on_jump.borrow_mut() = Some(Rc::new(callback));
	}

	/// Moves the cursor to the last row as the user would, so the app follows
	/// it like any other move.
	pub fn select_last_by_user(&self) {
		let count = self.shared().state.borrow().rows.len();
		if count > 0 {
			self.select_by_user(count - 1);
		}
	}

	/// A message arrived: counted on the jump button while the newest
	/// messages are out of view.
	pub fn note_arrival(&self) {
		let shared = self.shared();
		let Ok(mut state) = shared.state.try_borrow_mut() else { return };
		if state.jump_button.is_some() || state.after > 0 {
			state.unseen += 1;
			drop(state);
			self.panel.refresh(false, None);
		}
	}

	pub fn on_scrolled(&self, callback: impl Fn(u32, u32) + 'static) {
		*self.shared().on_scrolled.borrow_mut() = Some(Rc::new(callback));
	}

	/// Runs `callback` with the new row whenever the user moves the cursor
	/// (keys, mouse, a screen reader), not when the app calls `set_selection`.
	pub fn on_selection_changed(&self, callback: impl Fn(u32) + 'static) {
		*self.shared().on_selection_changed.borrow_mut() = Some(Rc::new(callback));
	}

	/// Runs `callback` soon after the app moves the cursor with
	/// `set_selection`, so what goes with the selected row can follow it.
	pub fn on_cursor_placed(&self, callback: impl Fn() + 'static) {
		*self.shared().on_cursor_placed.borrow_mut() = Some(Rc::new(callback));
	}

	pub fn set_look_source(&self, source: impl Fn(usize, &str) -> Option<super::message_art::Look> + 'static) {
		*self.shared().looks.borrow_mut() = Some(Rc::new(source));
		self.remeasure_all();
	}

	pub fn remeasure_all(&self) {
		let shared = self.shared();
		shared.state.borrow_mut().rows.iter_mut().for_each(|r| r.measured = false);
		self.schedule_measure();
	}

	fn schedule_measure(&self) {
		let shared = self.shared();
		if shared.measure_pending.replace(true) {
			return;
		}
		let list = *self;
		wxdragon::call_after(Box::new(move || {
			list.shared().measure_pending.set(false);
			list.remeasure();
		}));
	}

	fn remeasure(&self) {
		let shared = self.shared();
		let Some(looks) = shared.looks.borrow().clone() else { return };
		let Some(font) = self.panel.get_font() else { return };
		let width = self.layout_width();
		if width <= 0 {
			return;
		}
		let dc = ClientDC::new(&self.panel);
		dc.set_font(&font);
		let Ok(mut state) = shared.state.try_borrow_mut() else {
			self.schedule_measure();
			return;
		};
		if state.measured_width != width {
			state.measured_width = width;
			state.rows.iter_mut().for_each(|r| r.measured = false);
		}
		let (unit, checkable) = (state.row_height.max(1), state.checkable);
		let mut changed = false;
		let mut missing = false;
		for index in 0..state.rows.len() {
			let row = &state.rows[index];
			if row.measured {
				continue;
			}
			let units = match looks(index, &row.key) {
				Some(look) => super::message_art::units(&dc, &font, &look, width, unit, checkable),
				None if row.key.is_empty() => 1,
				None => {
					missing = true;
					continue;
				}
			};
			let row = &mut state.rows[index];
			row.measured = true;
			if row.units != units {
				row.units = units;
				changed = true;
			}
		}
		if changed {
			self.capture_view(&mut state);
			state.reflow();
		}
		drop(state);
		if missing && shared.measure_retries.get() < 5 {
			shared.measure_retries.set(shared.measure_retries.get() + 1);
			self.schedule_measure();
		} else {
			shared.measure_retries.set(0);
		}
		if changed {
			self.apply_view(&shared);
			self.panel.refresh(false, None);
		}
	}

	/// Hands the screen reader the current tree, if one is listening.
	fn sync(&self, shared: &Shared) {
		let events = shared
			.adapter
			.borrow_mut()
			.as_mut()
			.and_then(|a| a.update_if_active(|| shared.state.borrow().tree(&shared.label)));
		if let Some(events) = events {
			events.raise();
		}
	}

	/// Follows a cursor move: re-centres what's described, scrolls it into
	/// view, and tells the screen reader. A row whose text changed while it
	/// had the cursor gets its new text in a second update, once the cursor
	/// has left it, so NVDA doesn't read the row it's leaving again.
	fn after_cursor_move(&self, shared: &Shared) {
		let thawed = {
			let mut state = shared.state.borrow_mut();
			state.expose(false);
			self.capture_view(&mut state);
			self.scroll_into_view(&mut state);
			let focus = state.focus_id();
			state.frozen.as_ref().is_some_and(|(id, _)| NodeId(*id) != focus)
		};
		self.apply_view(shared);
		self.sync(shared);
		if thawed {
			shared.state.borrow_mut().frozen = None;
			self.sync(shared);
		}
		self.panel.refresh(false, None);
	}

	fn layout_width(&self) -> i32 {
		use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVSCROLL};
		let scrollbar = unsafe { GetSystemMetrics(SM_CXVSCROLL) };
		(self.panel.get_size().width - scrollbar).min(self.panel.get_client_size().width)
	}

	fn visible_units(&self, state: &State) -> usize {
		let height = self.panel.get_client_size().height;
		(height / state.row_height.max(1)).max(1) as usize
	}

	fn visible_rows(&self, state: &State) -> usize {
		let room = state.start_of(state.top) + self.visible_units(state);
		(state.top..state.rows.len()).take_while(|&i| state.start_of(i + 1) <= room).count().max(1)
	}

	fn view_top(&self, state: &State) -> usize {
		state.row_at_unit((self.panel.get_view_start().1.max(0) / state.row_height.max(1)) as usize)
	}

	fn capture_view(&self, state: &mut State) {
		state.top = self.view_top(state);
		state.top_offset =
			self.panel.get_view_start().1.max(0) - state.start_of(state.top) as i32 * state.row_height.max(1);
	}

	fn apply_view(&self, shared: &Shared) {
		let (len, row_height, top, changed) = {
			let mut state = shared.state.borrow_mut();
			let shape = (state.total_units(), state.row_height.max(1));
			let changed = state.scrollbar != shape;
			state.scrollbar = shape;
			state.top = state.top.min(state.rows.len().saturating_sub(1));
			(shape.0, shape.1, state.view_position(), changed)
		};
		let top = top.min(i32::MAX as usize) as i32;
		if changed {
			self.panel.set_scrollbars(ScrollBarConfig {
				pixels_per_unit_x: 0,
				pixels_per_unit_y: 1,
				no_units_x: 0,
				no_units_y: len.saturating_mul(row_height as usize).min(i32::MAX as usize) as i32,
				x_pos: 0,
				y_pos: top,
				no_refresh: true,
			});
		}
		if self.panel.get_view_start().1 != top {
			self.panel.scroll_coords(-1, top);
		}
		shared.view_placed.set(self.panel.get_view_start().1);
	}

	fn scroll_into_view(&self, state: &mut State) {
		let Some(sel) = state.selected else { return };
		let room = self.visible_units(state);
		if sel < state.top || (sel == state.top && state.top_offset > 0) {
			state.top = sel;
			state.top_offset = 0;
		} else if state.start_of(sel + 1) > state.start_of(state.top) + room {
			let end = state.start_of(sel + 1);
			let mut top = sel;
			while top > state.top && end - state.start_of(top - 1) <= room {
				top -= 1;
			}
			state.top = top;
			state.top_offset = 0;
		}
	}

	fn select_by_user(&self, index: usize) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			if index >= state.rows.len() || state.selected == Some(index) {
				return;
			}
			state.selected = Some(index);
		}
		self.after_cursor_move(&shared);
		let callback = shared.on_selection_changed.borrow().clone();
		if let Some(callback) = callback {
			callback(index as u32);
		}
	}

	fn select_by_pointer(&self, index: usize) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			if index >= state.rows.len() || state.selected == Some(index) {
				return;
			}
			state.selected = Some(index);
			state.frozen = None;
			state.expose(false);
		}
		self.sync(&shared);
		self.panel.refresh(false, None);
		let callback = shared.on_selection_changed.borrow().clone();
		if let Some(callback) = callback {
			callback(index as u32);
		}
	}

	fn toggle_by_user(&self, index: usize) {
		let shared = self.shared();
		{
			let mut state = shared.state.borrow_mut();
			if !state.checkable {
				return;
			}
			let Some(row) = state.rows.get_mut(index) else { return };
			row.checked = !row.checked;
		}
		self.sync(&shared);
		self.panel.refresh(false, None);
		let callback = shared.on_toggled.borrow().clone();
		if let Some(callback) = callback {
			callback(index as u32);
		}
	}

	fn select_by_user_id(&self, id: u64) {
		let index = self.shared().state.borrow().index_of(id);
		if let Some(index) = index {
			self.select_by_user(index);
		}
	}

	fn bind_events(&self) {
		let timer = Rc::new(Timer::new(&self.panel));
		let target = Rc::new(Cell::new(None::<i32>));
		let last_position = Rc::new(Cell::new(0));
		let list = *self;
		let (target_tick, last_tick, timer_tick) = (target.clone(), last_position.clone(), Rc::downgrade(&timer));
		timer.on_tick(move |_| {
			let Some(timer) = timer_tick.upgrade() else { return };
			let Some(goal) = target_tick.get() else {
				timer.stop();
				return;
			};
			let current = list.panel.get_view_start().1;
			// A keyboard command, resize, or scrollbar drag takes over immediately.
			if current != last_tick.get() {
				target_tick.set(None);
				timer.stop();
				return;
			}
			let delta = goal - current;
			let next = if delta.abs() <= 2 { goal } else { current + delta / 3 };
			list.panel.scroll_coords(-1, next);
			last_tick.set(list.panel.get_view_start().1);
			list.panel.refresh(false, None);
			if next == goal || last_tick.get() == current {
				target_tick.set(None);
				timer.stop();
			}
		});
		let list = *self;
		self.panel.bind_internal(EventType::MOUSEWHEEL, move |event| {
			if event.get_wheel_axis() != wxdragon::event::MouseWheelAxis::Vertical {
				event.skip(true);
				return;
			}
			let height = list.shared().state.borrow().row_height.max(1);
			let distance = event.get_wheel_rotation() * height * 3 / event.get_wheel_delta().max(1);
			let y = list.panel.get_view_start().1;
			let max = (list.shared().state.borrow().total_units() as i32 * height
				- list.panel.get_client_size().height)
				.max(0);
			let base = if last_position.get() == y { target.get().unwrap_or(y) } else { y };
			target.set(Some((base - distance).clamp(0, max)));
			last_position.set(y);
			if !timer.is_running() {
				timer.start(16, false);
			}
			event.skip(false);
		});
		let list = *self;
		self.panel.bind_internal(EventType::CONTEXT_MENU, move |_| list.show_context_menu());
		let list = *self;
		self.panel.on_paint(move |_| list.paint());
		let list = *self;
		self.panel.on_size(move |event| {
			let shared = list.shared();
			{
				let mut state = shared.state.borrow_mut();
				list.capture_view(&mut state);
			}
			list.apply_view(&shared);
			list.panel.refresh(false, None);
			if shared.state.borrow().measured_width != list.layout_width() {
				list.schedule_measure();
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_set_focus(move |event| {
			list.panel.refresh(false, None);
			event.skip(true);
		});
		let list = *self;
		self.panel.on_kill_focus(move |event| {
			let shared = list.shared();
			if shared.state.borrow_mut().frozen.take().is_some() {
				list.sync(&shared);
			}
			list.panel.refresh(false, None);
			event.skip(true);
		});
		let list = *self;
		self.panel.on_key_down(move |event| {
			if let WindowEventData::Keyboard(ref key) = event
				&& key.get_key_code() == Some(WXK_TAB)
				&& !key.control_down()
				&& !key.alt_down()
			{
				list.tab_away(key.shift_down());
				event.skip(false);
				return;
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_char(move |event| {
			let WindowEventData::Keyboard(ref key) = event else { return };
			let typed = (!key.control_down() && !key.alt_down())
				.then(|| key.get_unicode_key())
				.flatten()
				.and_then(|c| char::from_u32(c as u32))
				.filter(|c| !c.is_control() && *c != ' ');
			if let Some(c) = typed {
				let callback = list.shared().on_typed.borrow().clone();
				if callback.is_some_and(|callback| callback(c)) {
					event.skip(false);
					return;
				}
			}
			// Moving keys the list leaves alone (with Ctrl, say) mustn't reach
			// the scrolled window either, which would scroll away from the cursor.
			let moving = key.get_key_code().is_some_and(|code| {
				matches!(
					code,
					WXK_UP
						| WXK_DOWN
						| WXK_PAGEUP
						| WXK_PAGEDOWN
						| WXK_HOME
						| WXK_END
						| WXK_LEFT
						| WXK_RIGHT
						| WXK_NUMPAD_UP
						| WXK_NUMPAD_DOWN
						| WXK_NUMPAD_PAGEUP
						| WXK_NUMPAD_PAGEDOWN
						| WXK_NUMPAD_HOME
						| WXK_NUMPAD_END
						| WXK_NUMPAD_LEFT
						| WXK_NUMPAD_RIGHT
				)
			});
			let handled = list.handle_char(key) || moving;
			event.skip(!handled);
		});
		let list = *self;
		self.panel.on_mouse_left_down(move |event| {
			if let WindowEventData::MouseButton(ref mouse) = event
				&& let Some(pos) = mouse.get_position()
			{
				let hit = list.shared().state.borrow().jump_button.is_some_and(|(cx, cy, r)| {
					let (dx, dy) = (pos.x - cx, pos.y - cy);
					dx * dx + dy * dy <= r * r
				});
				if hit {
					let callback = list.shared().on_jump.borrow().clone();
					if let Some(callback) = callback {
						list.panel.set_focus();
						callback();
						return;
					}
				}
				list.panel.set_focus();
				if let Some(index) = list.row_at(pos.y) {
					list.select_by_pointer(index);
				}
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_mouse_right_down(move |event| {
			if let WindowEventData::MouseButton(ref mouse) = event
				&& let Some(pos) = mouse.get_position()
				&& let Some(index) = list.row_at(pos.y)
			{
				list.panel.set_focus();
				list.select_by_pointer(index);
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_mouse_left_up(move |event| {
			if let WindowEventData::MouseButton(ref mouse) = event
				&& let Some(pos) = mouse.get_position()
				&& let Some(index) = list.row_at(pos.y)
			{
				let shared = list.shared();
				let source = shared.looks.borrow().clone();
				let (key, y, checkable) = {
					let state = shared.state.borrow();
					(
						state.rows[index].key.clone(),
						state.start_of(index) as i32 * state.row_height - list.panel.get_view_start().1,
						state.checkable,
					)
				};
				if let Some(look) = source.and_then(|source| source(index, &key))
					&& let Some(font) = list.panel.get_font()
					&& let Some(command) = super::message_art::media_command_at(
						&ClientDC::new(&list.panel),
						&font,
						&look,
						list.layout_width(),
						y,
						checkable,
						pos.x,
						pos.y,
					) {
					let callback = shared.on_media_action.borrow().clone();
					if let Some(callback) = callback {
						callback(command);
					}
				}
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_mouse_motion(move |event| {
			if let WindowEventData::MouseMotion(ref mouse) = event
				&& let Some(pos) = mouse.get_position()
			{
				let hit = list.row_at(pos.y);
				let changed = {
					let shared = list.shared();
					let mut state = shared.state.borrow_mut();
					if state.hovered != hit {
						state.hovered = hit;
						true
					} else {
						false
					}
				};
				if changed {
					list.panel.refresh(false, None);
				}
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_mouse_leave(move |event| {
			let changed = {
				let shared = list.shared();
				let mut state = shared.state.borrow_mut();
				state.hovered.take().is_some()
			};
			if changed {
				list.panel.refresh(false, None);
			}
			event.skip(true);
		});
		let list = *self;
		self.panel.on_mouse_right_up(move |event| {
			if let WindowEventData::MouseButton(ref mouse) = event
				&& let Some(pos) = mouse.get_position()
				&& list.row_at(pos.y).is_some()
			{
				list.show_context_menu();
			}
			event.skip(false);
		});
	}

	fn row_at(&self, y: i32) -> Option<usize> {
		let shared = self.shared();
		let state = shared.state.borrow();
		let unit = ((self.panel.get_view_start().1.max(0) + y.max(0)) / state.row_height.max(1)) as usize;
		(unit < state.total_units()).then(|| state.row_at_unit(unit))
	}

	fn tab_away(&self, backwards: bool) {
		use windows::Win32::UI::{
			Input::KeyboardAndMouse::{IsWindowEnabled, SetFocus},
			WindowsAndMessaging::{
				GA_ROOT, GW_CHILD, GW_HWNDNEXT, GWL_STYLE, GetAncestor, GetWindow, GetWindowLongPtrW, IsWindowVisible,
				WS_TABSTOP,
			},
		};
		fn collect(parent: HWND, me: HWND, stops: &mut Vec<HWND>) {
			let mut child = unsafe { GetWindow(parent, GW_CHILD) }.ok();
			while let Some(hwnd) = child {
				if unsafe { IsWindowVisible(hwnd) }.as_bool() {
					let before = stops.len();
					collect(hwnd, me, stops);
					let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
					let tab_stop = style & WS_TABSTOP.0 != 0 && unsafe { IsWindowEnabled(hwnd) }.as_bool();
					if hwnd == me || (stops.len() == before && tab_stop) {
						stops.push(hwnd);
					}
				}
				child = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }.ok();
			}
		}
		let me = HWND(self.panel.get_handle().cast());
		let mut stops = Vec::new();
		collect(unsafe { GetAncestor(me, GA_ROOT) }, me, &mut stops);
		let Some(at) = stops.iter().position(|&h| h == me) else {
			crate::backend::events::ui_timing_log("Tab from the message list: the list isn't visible");
			return;
		};
		let n = stops.len();
		let next = stops[if backwards { (at + n - 1) % n } else { (at + 1) % n }];
		let moved = next != me && unsafe { SetFocus(Some(next)) }.is_ok();
		crate::backend::events::ui_timing_log(&format!(
			"Tab from the message list: {} stops, list at {}, moved to {}: {}",
			n,
			at,
			if backwards { (at + n - 1) % n } else { (at + 1) % n },
			moved
		));
	}

	fn handle_char(&self, key: &wxdragon::event::KeyboardEvent) -> bool {
		let Some(code) = key.get_key_code() else { return false };
		if code == WXK_TAB {
			self.tab_away(key.shift_down());
			return true;
		}
		if key.control_down() || key.alt_down() {
			return false;
		}
		let (count, current, page) = {
			let shared = self.shared();
			let state = shared.state.borrow();
			let page =
				if state.page_step > 0 { state.page_step } else { self.visible_rows(&state).saturating_sub(1).max(1) };
			(state.rows.len(), state.selected, page)
		};
		if count == 0 {
			return false;
		}
		let target = match code {
			WXK_UP | WXK_NUMPAD_UP => Some(current.map_or(0, |c| c.saturating_sub(1))),
			WXK_DOWN | WXK_NUMPAD_DOWN => Some(current.map_or(0, |c| (c + 1).min(count - 1))),
			WXK_PAGEUP | WXK_NUMPAD_PAGEUP => Some(current.map_or(0, |c| c.saturating_sub(page))),
			WXK_PAGEDOWN | WXK_NUMPAD_PAGEDOWN => Some(current.map_or(0, |c| (c + page).min(count - 1))),
			WXK_HOME | WXK_NUMPAD_HOME => Some(0),
			WXK_END | WXK_NUMPAD_END => Some(count - 1),
			_ => None,
		};
		if let Some(target) = target {
			self.select_by_user(target);
			return true;
		}
		let checkable = self.shared().state.borrow().checkable;
		if checkable && code == WXK_SPACE {
			if let Some(current) = current {
				self.toggle_by_user(current);
			}
			return true;
		}
		match key.get_unicode_key().and_then(|c| char::from_u32(c as u32)) {
			Some(ch) if !ch.is_control() => {
				self.type_ahead(ch);
				true
			}
			_ => false,
		}
	}

	fn type_ahead(&self, ch: char) {
		let found = {
			let shared = self.shared();
			let mut state = shared.state.borrow_mut();
			let now = Instant::now();
			if state.last_search.is_none_or(|t| now.duration_since(t).as_millis() > TYPE_AHEAD_RESET_MS) {
				state.search.clear();
			}
			state.last_search = Some(now);
			let ch: String = ch.to_lowercase().collect();
			let repeat = state.search == ch;
			if !repeat {
				state.search.push_str(&ch);
			}
			let prefix = state.search.clone();
			let count = state.rows.len();
			let start = match state.selected {
				Some(s) if repeat || prefix.chars().count() == 1 => s + 1,
				Some(s) => s,
				None => 0,
			};
			(0..count).map(|offset| (start + offset) % count).find(|&i| {
				let text = &state.rows[i].text;
				text.chars().take(prefix.chars().count()).collect::<String>().to_lowercase() == prefix
			})
		};
		if let Some(index) = found {
			self.select_by_user(index);
		}
	}

	fn paint(&self) {
		let dc = AutoBufferedPaintDC::new(&self.panel);
		let shared = self.shared();
		let Ok(mut state) = shared.state.try_borrow_mut() else { return };
		let top = self.view_top(&state);
		state.top = top;
		let view = self.panel.get_view_start().1;
		if shared.view_painted.replace(view) != view && shared.view_placed.get() != view && !state.rows.is_empty() {
			let bottom = (top + self.visible_rows(&state) - 1) as u32;
			let list = *self;
			wxdragon::call_after(Box::new(move || {
				let callback = list.shared().on_scrolled.borrow().clone();
				if let Some(callback) = callback {
					callback(top as u32, bottom);
				}
			}));
		}
		let (width, height) = {
			let size = self.panel.get_client_size();
			(size.width, size.height)
		};
		let mut background = self.panel.get_background_color();
		if super::theme::use_custom_colours()
			&& let Some(wallpaper) = super::theme::chat_wallpaper()
		{
			background = wallpaper;
		}
		let foreground = self.panel.get_foreground_color();
		dc.set_brush(background, BrushStyle::Solid);
		dc.set_pen(background, 1, PenStyle::Solid);
		dc.draw_rectangle(0, 0, width, height);
		if super::theme::use_custom_colours() {
			super::message_art::paint_wallpaper(&dc, background, width, height);
		}
		let Some(font) = self.panel.get_font() else { return };
		dc.set_font(&font);
		dc.set_background_mode(BackgroundMode::Transparent);
		let row_height = (dc.get_text_extent("Ag").1 + ROW_PADDING).max(1);
		if state.row_height != row_height {
			state.row_height = row_height;
			let list = *self;
			wxdragon::call_after(Box::new(move || {
				let shared = list.shared();
				list.apply_view(&shared);
				list.panel.refresh(false, None);
				list.remeasure_all();
			}));
		}
		let focused = self.panel.has_focus();
		let layout_width = self.layout_width();
		let looks = shared.looks.borrow().clone();
		let mut y = state.start_of(state.top) as i32 * row_height - self.panel.get_view_start().1.max(0);
		let mut index = state.top;
		while y < height && index < state.rows.len() {
			let row = &state.rows[index];
			let look = looks.as_ref().and_then(|source| source(index, &row.key));
			let row_px = row_height * row.units as i32;
			dc.set_clipping_region(0, y, width, row_px);
			super::message_art::paint_row(
				&dc,
				&font,
				background,
				foreground,
				super::message_art::RowPaint {
					y,
					width: layout_width,
					unit: row_height,
					units: row.units,
					look: look.as_ref(),
					text: &row.text,
					selected: state.selected == Some(index),
					focused,
					hovered: state.hovered == Some(index),
					check: state.checkable.then_some(row.checked),
				},
			);
			dc.destroy_clipping_region();
			y += row_px;
			index += 1;
		}
		let newest_in_view = index >= state.rows.len() && y <= height && state.after == 0;
		drop(state);
		self.paint_overlays(&dc, &font, width, height, newest_in_view);
	}

	/// The floating date pill and the jump-to-latest button, drawn over the
	/// rows like WA Web's. Neither is a control: keyboard and screen reader
	/// use are unchanged.
	fn paint_overlays(&self, dc: &AutoBufferedPaintDC, font: &Font, width: i32, height: i32, newest_in_view: bool) {
		use super::theme::Palette;
		let shared = self.shared();
		let (top, unseen) = {
			let mut state = shared.state.borrow_mut();
			if newest_in_view {
				state.unseen = 0;
			}
			(state.top, state.unseen)
		};
		let custom = super::theme::use_custom_colours();
		let (pill_bg, pill_fg) = if custom {
			(Palette::CONTENT_BG(), Palette::TEXT_MUTED())
		} else {
			(SystemSettings::get_colour(SystemColour::Window), SystemSettings::get_colour(SystemColour::WindowText))
		};
		let edge = SystemSettings::get_colour(SystemColour::GrayText);
		let source = shared.date_source.borrow().clone();
		if let Some(day) = source.and_then(|source| source(top)) {
			dc.set_font(font);
			let (tw, th) = dc.get_text_extent(&day);
			let (w, h) = (tw + 24, th + 10);
			let x = (width - w) / 2;
			dc.set_brush(pill_bg, BrushStyle::Solid);
			dc.set_pen(if custom { pill_bg } else { edge }, 1, PenStyle::Solid);
			dc.draw_rounded_rectangle(x, 6, w, h, h as f64 / 2.0);
			dc.set_text_foreground(pill_fg);
			dc.draw_text(&day, x + 12, 6 + 5);
		}
		let jump = if newest_in_view || height < 120 || shared.on_jump.borrow().is_none() {
			None
		} else {
			let r = (self.panel.get_char_height() + 4).max(14);
			Some((width - r - 16, height - r - 16, r))
		};
		shared.state.borrow_mut().jump_button = jump;
		let Some((cx, cy, r)) = jump else { return };
		dc.set_brush(pill_bg, BrushStyle::Solid);
		dc.set_pen(if custom { pill_bg } else { edge }, 1, PenStyle::Solid);
		dc.draw_circle(cx, cy, r);
		// A down chevron.
		dc.set_pen(pill_fg, 2, PenStyle::Solid);
		let s = r / 3;
		dc.draw_line(cx - s, cy - s / 2, cx, cy + s / 2);
		dc.draw_line(cx, cy + s / 2, cx + s, cy - s / 2);
		if unseen > 0 {
			let accent = if custom { Palette::ACCENT() } else { SystemSettings::get_colour(SystemColour::Highlight) };
			let text_on =
				if custom { Palette::ACCENT_TEXT() } else { SystemSettings::get_colour(SystemColour::HighlightText) };
			let count = if unseen > 99 { "99+".to_string() } else { unseen.to_string() };
			let (tw, th) = dc.get_text_extent(&count);
			let bw = (tw + 10).max(th + 4);
			let (bx, by) = (cx - bw / 2, cy - r - th / 2 - 4);
			dc.set_brush(accent, BrushStyle::Solid);
			dc.set_pen(accent, 1, PenStyle::Solid);
			dc.draw_rounded_rectangle(bx, by, bw, th + 4, (th + 4) as f64 / 2.0);
			dc.set_text_foreground(text_on);
			dc.draw_text(&count, bx + (bw - tw) / 2, by + 2);
		}
	}
}

pub trait CursorList {
	fn count(&self) -> u32;
	fn selection(&self) -> Option<u32>;
	fn select_and_show(&self, index: u32);
	fn focus(&self);
	fn hwnd(&self) -> usize;
}

impl CursorList for ListBox {
	fn count(&self) -> u32 {
		self.get_count()
	}

	fn selection(&self) -> Option<u32> {
		self.get_selection()
	}

	fn select_and_show(&self, index: u32) {
		self.set_selection(index, true);
		self.ensure_visible(index as i32);
	}

	fn focus(&self) {
		self.set_focus();
	}

	fn hwnd(&self) -> usize {
		self.get_handle() as usize
	}
}

impl CursorList for MessageList {
	fn count(&self) -> u32 {
		self.get_count()
	}

	fn selection(&self) -> Option<u32> {
		self.get_selection()
	}

	fn select_and_show(&self, index: u32) {
		self.set_selection(index, true);
	}

	fn focus(&self) {
		self.set_focus();
	}

	fn hwnd(&self) -> usize {
		self.get_handle() as usize
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	fn st(keys: &[&str]) -> State {
		let mut s = State { next_id: FIRST_ROW_ID, ..Default::default() };
		s.replace_keyed(keys, keys, false);
		s
	}
	#[test]
	fn thumbnail_reflow_preserves_the_message_and_pixel_offset_being_viewed() {
		let mut s = st(&["a", "photo", "c"]);
		s.row_height = 24;
		s.rows[1].units = 8;
		s.reflow();
		s.top = 1;
		s.top_offset = 57;
		s.selected = Some(2);
		assert_eq!(s.view_position(), 81);
		// A preview above the viewport becomes taller after it loads.
		s.rows[0].units = 5;
		s.reflow();
		assert_eq!(s.view_position(), 177);
		assert_eq!(s.rows[s.top].key, "photo");
		s.replace_keyed(&["older", "a", "photo", "c"], &["older", "a", "photo", "c"], false);
		assert_eq!(s.rows[s.top].key, "photo");
		assert_eq!(s.top_offset, 57);
		assert_eq!(s.view_position(), 201);
	}

	#[test]
	fn keyed_rebuild_keeps_cursor_ids_and_frozen_text() {
		let mut s = st(&["a", "b", "c"]);
		s.selected = Some(1);
		s.top = 2;
		let id_b = s.rows[1].id;
		s.replace_keyed(&["x", "y", "a", "b", "c"], &["x", "y", "a", "b2", "c"], true);
		assert_eq!(s.selected, Some(3));
		assert_eq!(s.rows[3].id, id_b);
		assert_eq!(s.top, 4);
		assert_eq!(s.frozen, Some((id_b, "b".to_string())));
		s.replace_keyed(&["x", "b"], &["x", "b3"], true);
		assert_eq!(s.selected, Some(1));
		assert_eq!(s.frozen, Some((id_b, "b".to_string())));
		assert_eq!(s.top, 0);
		s.replace_keyed(&["x"], &["x"], true);
		assert_eq!(s.selected, None);
		assert_eq!(s.frozen, None);
		let mut s = st(&["", "", "a"]);
		s.selected = Some(0);
		s.replace_keyed(&["", "a"], &["", "a"], false);
		assert_eq!(s.selected, None);
		assert_ne!(s.rows[0].id, 0);
		assert!(s.rows[0].id >= FIRST_ROW_ID);
	}
}
