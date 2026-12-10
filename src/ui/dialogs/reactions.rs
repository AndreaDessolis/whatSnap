use std::{
	cell::{Cell, RefCell},
	rc::Rc,
};

use wxdragon::prelude::*;

use crate::ui::{
	dialog_look::{self, Field},
	emoji_panel, keys, theme,
};

#[derive(Clone, Debug)]
struct EmojiRow {
	emoji: String,
	label: String,
}

#[derive(Clone, Debug)]
struct ShownPersonRow {
	is_own: bool,
}

fn same_emoji(a: &str, b: &str) -> bool {
	a == b || emoji_panel::strip_variation(a) == emoji_panel::strip_variation(b)
}

fn guard_enter_release() {
	if crate::ui::window::enter_key_held() {
		crate::platform::tray::enter_release_guard().set(true);
	}
}

fn slot_key_label(slot: usize) -> &'static str {
	match slot {
		0 => "1",
		1 => "2",
		2 => "3",
		3 => "4",
		4 => "5",
		5 => "6",
		6 => "7",
		7 => "8",
		8 => "9",
		9 => "0",
		_ => "",
	}
}

pub fn digit_slot_from_key(code: Option<i32>) -> Option<usize> {
	let c = code?;
	if ('1' as i32..='9' as i32).contains(&c) {
		Some((c - '1' as i32) as usize)
	} else if c == '0' as i32 {
		Some(9)
	} else if (WXK_NUMPAD1..=WXK_NUMPAD9).contains(&c) {
		Some((c - WXK_NUMPAD1) as usize)
	} else if c == WXK_NUMPAD0 {
		Some(9)
	} else {
		None
	}
}

fn decorate_emoji_label(
	emoji: &str,
	base: String,
	prefix: Option<&str>,
	suffix: Option<&str>,
	mine: Option<&str>,
) -> String {
	let mut out = match prefix {
		Some(p) if !p.is_empty() => format!("{p}: {base}"),
		_ => base,
	};
	let is_mine = mine.is_some_and(|m| same_emoji(m, emoji));
	match (is_mine, suffix) {
		(true, _) => out.push_str(&format!(" ({})", crate::i18n::tr("your reaction"))),
		(false, Some(s)) if !s.is_empty() => out.push_str(&format!(" ({s})")),
		_ => {}
	}
	out
}

fn build_default_rows(presets: &[String], recents: &[String], mine: Option<&str>) -> Vec<EmojiRow> {
	let mut picked: Vec<(&str, Option<usize>)> = Vec::new();
	for (slot, emoji) in presets.iter().enumerate().take(10) {
		let emoji = emoji.trim();
		if !emoji.is_empty() {
			picked.push((emoji, Some(slot)));
		}
	}
	for emoji in recents {
		let emoji = emoji.trim();
		if !emoji.is_empty() && !picked.iter().any(|(seen, _)| same_emoji(seen, emoji)) {
			picked.push((emoji, None));
		}
	}
	let names: Vec<&str> = picked.iter().map(|(emoji, _)| *emoji).collect();
	let labels = emoji_panel::emoji_labels(&names);
	let recent_tag = crate::i18n::tr("recent");
	picked
		.into_iter()
		.zip(labels)
		.map(|((emoji, slot), base)| {
			let label = match slot {
				Some(slot) => decorate_emoji_label(emoji, base, Some(slot_key_label(slot)), None, mine),
				None => decorate_emoji_label(emoji, base, None, Some(recent_tag), mine),
			};
			EmojiRow { emoji: emoji.to_string(), label }
		})
		.collect()
}

fn build_search_rows(query: &str, mine: Option<&str>) -> Vec<EmojiRow> {
	emoji_panel::suggest(query, 80)
		.into_iter()
		.map(|(emoji, name)| EmojiRow {
			emoji: emoji.to_string(),
			label: decorate_emoji_label(emoji, format!("{emoji} {name}"), None, None, mine),
		})
		.collect()
}

fn populate_emoji_list(
	list: &ListBox,
	rows_cell: &Rc<RefCell<Vec<EmojiRow>>>,
	new_rows: Vec<EmojiRow>,
	preferred_emoji: Option<&str>,
	action_btn: &Button,
) -> usize {
	let count = new_rows.len();
	let labels: Vec<&str> = new_rows.iter().map(|r| r.label.as_str()).collect();
	list.set_items(&labels);
	if count > 0 {
		let sel =
			preferred_emoji.and_then(|target| new_rows.iter().position(|r| same_emoji(&r.emoji, target))).unwrap_or(0);
		list.set_selection(sel as u32, true);
	}
	action_btn.enable(count > 0);
	*rows_cell.borrow_mut() = new_rows;
	count
}

fn announcement_for_search(query: &str, count: usize) -> String {
	if query.is_empty() {
		String::new()
	} else if count == 0 {
		crate::i18n::tr_fmt("No emojis matching \"{}\".", &[&query])
	} else if count == 1 {
		crate::i18n::tr("1 matching emoji.").to_string()
	} else {
		crate::i18n::tr_fmt("{} matching emojis.", &[&count])
	}
}

fn update_search_status(
	announcer: StaticText,
	last_query: &Rc<RefCell<String>>,
	trimmed: &str,
	count: usize,
	announce_results: bool,
) {
	let msg = announcement_for_search(trimmed, count);
	let query_changed = *last_query.borrow() != trimmed;
	*last_query.borrow_mut() = trimmed.to_string();
	if announce_results && query_changed {
		if msg.is_empty() {
			announcer.set_label("");
		} else {
			crate::platform::announce::announce(announcer, &msg);
		}
	} else {
		announcer.set_label(&msg);
	}
}
fn create_search_widgets(panel: &Panel, sizer: &BoxSizer, label_top: i32) -> (TextCtrl, StaticText) {
	let search_label = StaticText::builder(panel).with_label(crate::i18n::tr("&Search emoji:")).build();
	search_label.set_font(&theme::Fonts::label());
	sizer.add(&search_label, 0, SizerFlag::Left | SizerFlag::Top, label_top);

	let search_field =
		TextCtrl::builder(panel).with_style(dialog_look::field_style(TextCtrlStyle::ProcessEnter)).build();
	search_field.set_font(&theme::Fonts::body());
	dialog_look::add_field(sizer, &search_field, Field::Search, 0);

	// Top spacing of 12 keeps clear of Field::Search's 8px lower pill border.
	let announcer = StaticText::builder(panel).with_label("").build();
	live_region::set_live_region(&announcer);
	theme::style_muted_label(&announcer);
	sizer.add(&announcer, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 12);
	(search_field, announcer)
}

fn wire_debounced_search<F1: Fn(bool) + 'static, F2: Fn() + 'static>(
	dialog: &Dialog,
	search_field: &TextCtrl,
	emoji_list: &ListBox,
	rows: &Rc<RefCell<Vec<EmojiRow>>>,
	apply_filter: &Rc<F1>,
	on_enter_activate: &Rc<F2>,
) -> Rc<Timer<Dialog>> {
	let search_timer = Rc::new(Timer::new(dialog));
	let apply_tick = apply_filter.clone();
	search_timer.on_tick(move |_| apply_tick(true));

	let timer_for_typing = search_timer.clone();
	search_field.on_text_changed(move |_| {
		timer_for_typing.stop();
		timer_for_typing.start(200, true);
	});

	let timer_for_keys = search_timer.clone();
	let apply_now = apply_filter.clone();
	let activate_search = on_enter_activate.clone();
	let rows_key = rows.clone();
	let sf = *search_field;
	let el = *emoji_list;
	search_field.on_key_down(move |event| {
		if let WindowEventData::Keyboard(ref key) = event {
			let code = key.get_key_code();
			if keys::is_down(code) && !key.control_down() && !key.alt_down() {
				timer_for_keys.stop();
				apply_now(false);
				if !rows_key.borrow().is_empty() {
					if el.get_selection().is_none() {
						el.set_selection(0, true);
					}
					el.set_focus();
				}
				event.skip(false);
				return;
			}
			if keys::is_enter(code) && !key.control_down() && !key.alt_down() && !key.shift_down() {
				timer_for_keys.stop();
				apply_now(false);
				activate_search();
				event.skip(false);
				return;
			}
			if key.control_down() && keys::is_letter(code, 'F') {
				sf.select_all();
				event.skip(false);
				return;
			}
		}
		event.skip(true);
	});
	search_timer
}

fn reactions_summary_text(groups: &[whatsnap::ReactionGroup], total: usize) -> String {
	if total == 0 {
		crate::i18n::tr("No reactions yet.").to_string()
	} else if groups.len() == 1 {
		let emoji = emoji_panel::emoji_label(&groups[0].emoji);
		if total == 1 {
			crate::i18n::tr_fmt("1 person reacted with {}", &[&emoji])
		} else {
			crate::i18n::tr_fmt("{} people reacted with {}", &[&total, &emoji])
		}
	} else {
		crate::i18n::tr_fmt("{} reactions across {} emojis", &[&total, &groups.len()])
	}
}

fn sync_viewer_filter_combo(
	combo: &ComboBox,
	filter_keys: &Rc<RefCell<Vec<Option<String>>>>,
	active_filter: &Rc<RefCell<Option<String>>>,
	groups: &[whatsnap::ReactionGroup],
	total: usize,
) {
	combo.clear();
	let mut keys = Vec::with_capacity(groups.len() + 1);
	combo.append(&crate::i18n::tr_fmt("All ({})", &[&total]));
	keys.push(None);
	for group in groups {
		let label = format!("{} ({})", emoji_panel::emoji_label(&group.emoji), group.count);
		combo.append(&label);
		keys.push(Some(group.emoji.clone()));
	}
	let desired_idx = active_filter
		.borrow()
		.as_deref()
		.and_then(|target| keys.iter().position(|k| k.as_deref().is_some_and(|e| same_emoji(e, target))))
		.unwrap_or(0);
	if desired_idx == 0 {
		*active_filter.borrow_mut() = None;
	}
	*filter_keys.borrow_mut() = keys;
	combo.set_selection(desired_idx as u32);
}

#[derive(Clone, Copy)]
struct ReactPage {
	search_field: TextCtrl,
	announcer: StaticText,
	emoji_list: ListBox,
	react_btn: Button,
	remove_btn: Button,
}

fn build_react_page(panel: &Panel) -> ReactPage {
	theme::style_content(panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let (search_field, announcer) = create_search_widgets(panel, &sizer, 10);

	let list_label = StaticText::builder(panel).with_label(crate::i18n::tr("&Reactions:")).build();
	list_label.set_font(&theme::Fonts::label());
	sizer.add(&list_label, 0, SizerFlag::Left | SizerFlag::Top, 6);

	let emoji_list = ListBox::builder(panel).build();
	emoji_list.set_font(&theme::Fonts::body());
	sizer.add(&emoji_list, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 4);

	let btn_row = BoxSizer::builder(Orientation::Horizontal).build();
	let react_btn = Button::builder(panel).with_label(crate::i18n::tr("R&eact")).build();
	dialog_look::pill_button(&react_btn, true, theme::Palette::CONTENT_BG());
	let remove_btn = Button::builder(panel).with_label(crate::i18n::tr("&Remove reaction")).build();
	dialog_look::pill_button(&remove_btn, false, theme::Palette::CONTENT_BG());
	btn_row.add(&react_btn, 0, SizerFlag::Right, 8);
	btn_row.add(&remove_btn, 0, SizerFlag::empty(), 0);
	sizer.add_sizer(&btn_row, 0, SizerFlag::Left | SizerFlag::All, 10);

	panel.set_sizer(sizer, true);
	dialog_look::paint_fields(panel, &[(search_field, Field::Search)]);

	ReactPage { search_field, announcer, emoji_list, react_btn, remove_btn }
}

#[derive(Clone, Copy)]
struct ViewerPage {
	summary_label: StaticText,
	filter_label: StaticText,
	filter_combo: ComboBox,
	people_label: StaticText,
	people_list: ListBox,
	announcer: StaticText,
	remove_btn: Button,
}

fn build_viewer_page(panel: &Panel, dlg_w: i32) -> ViewerPage {
	theme::style_content(panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let summary_label = StaticText::builder(panel).with_label("").build();
	theme::style_muted_label(&summary_label);
	summary_label.wrap(dlg_w - 48);
	sizer.add(&summary_label, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);

	let filter_label = StaticText::builder(panel).with_label(crate::i18n::tr("&Filter by reaction:")).build();
	filter_label.set_font(&theme::Fonts::label());
	sizer.add(&filter_label, 0, SizerFlag::Left | SizerFlag::Top, 8);

	let filter_combo = ComboBox::builder(panel).with_style(ComboBoxStyle::ReadOnly).build();
	filter_combo.set_font(&theme::Fonts::body());
	sizer.add(&filter_combo, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 4);

	let people_label = StaticText::builder(panel).with_label(crate::i18n::tr("&People:")).build();
	people_label.set_font(&theme::Fonts::label());
	sizer.add(&people_label, 0, SizerFlag::Left | SizerFlag::Top, 8);

	let people_list = ListBox::builder(panel).build();
	people_list.set_font(&theme::Fonts::body());
	sizer.add(&people_list, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 4);

	let announcer = StaticText::builder(panel).with_label("").build();
	live_region::set_live_region(&announcer);
	theme::style_muted_label(&announcer);
	sizer.add(&announcer, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 6);

	let remove_btn = Button::builder(panel).with_label(crate::i18n::tr("&Remove my reaction")).build();
	dialog_look::pill_button(&remove_btn, false, theme::Palette::CONTENT_BG());
	sizer.add(&remove_btn, 0, SizerFlag::Left | SizerFlag::All, 10);

	panel.set_sizer(sizer, true);

	ViewerPage { summary_label, filter_label, filter_combo, people_label, people_list, announcer, remove_btn }
}

/// Compact, WhatsApp-Web-style Reactions dialog:
/// - Single compact panel when no reactions exist yet (or in channels / read-only)
/// - Native 2-tab Notebook (`React` + `Who reacted (N)`) when reactions exist,
///   opening directly on the relevant tab without bloated stacked lists or duplicate buttons.
#[allow(clippy::too_many_arguments)]
pub fn show_reaction_panel(
	parent: &impl WxWidget,
	presets: &[String],
	recents: &[String],
	reactions: Vec<whatsnap::ChatReaction>,
	initial_filter: Option<&str>,
	open_viewer: bool,
	can_react: bool,
	is_channel: bool,
	current_my_reaction: Option<&str>,
	on_apply_reaction: impl Fn(String) + 'static,
) {
	let opened_with_enter = crate::ui::window::enter_key_held();
	let mut reactions = reactions;
	reactions.retain(|r| !r.emoji.is_empty());
	let has_reactions_initially = !is_channel && !reactions.is_empty();
	let show_tabs = can_react && has_reactions_initially;
	let show_viewer_initially = has_reactions_initially && (!can_react || open_viewer || initial_filter.is_some());
	let (dlg_w, dlg_h) = (440, 470);
	let title = if show_tabs {
		crate::i18n::tr("Reactions")
	} else if can_react {
		crate::i18n::tr("React to message")
	} else {
		crate::i18n::tr("Who reacted")
	};

	let dialog = Dialog::builder(parent, title)
		.with_size(dlg_w, dlg_h)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);

	let outer = BoxSizer::builder(Orientation::Vertical).build();
	let footer_panel = Panel::builder(&dialog).build();
	theme::style_content(&footer_panel);
	let footer_sizer = BoxSizer::builder(Orientation::Horizontal).build();
	let close_btn = Button::builder(&footer_panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Close")).build();
	dialog_look::pill_button(&close_btn, false, theme::Palette::CONTENT_BG());
	footer_sizer.add_stretch_spacer(1);
	footer_sizer.add(&close_btn, 0, SizerFlag::empty(), 0);
	footer_panel.set_sizer(footer_sizer, true);

	let (notebook_opt, react_panel, react_ui, viewer_panel, viewer_ui) = if show_tabs {
		let notebook = Notebook::builder(&dialog).build();
		if theme::use_custom_colours() {
			notebook.set_background_color(theme::Palette::CONTENT_BG());
		}
		let rp = Panel::builder(&notebook).build();
		let r_ui = build_react_page(&rp);
		let vp = Panel::builder(&notebook).build();
		let v_ui = build_viewer_page(&vp, dlg_w);
		let tab_title = crate::i18n::tr_fmt("Who reacted ({})", &[&reactions.len()]);
		notebook.add_page(&rp, crate::i18n::tr("React"), !show_viewer_initially, None);
		notebook.add_page(&vp, &tab_title, show_viewer_initially, None);
		outer.add(&notebook, 1, SizerFlag::Expand | SizerFlag::All, 6);
		(Some(notebook), Some(rp), Some(r_ui), Some(vp), Some(v_ui))
	} else if can_react {
		let rp = Panel::builder(&dialog).build();
		let r_ui = build_react_page(&rp);
		outer.add(&rp, 1, SizerFlag::Expand | SizerFlag::All, 4);
		(None, Some(rp), Some(r_ui), None, None)
	} else {
		let vp = Panel::builder(&dialog).build();
		let v_ui = build_viewer_page(&vp, dlg_w);
		outer.add(&vp, 1, SizerFlag::Expand | SizerFlag::All, 4);
		(None, None, None, Some(vp), Some(v_ui))
	};

	outer.add(&footer_panel, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, 10);
	dialog.set_sizer(outer, true);
	dialog.set_escape_id(ID_CANCEL);
	dialog.center();

	let presets_vec: Vec<String> = presets.to_vec();
	let recents_vec: Vec<String> = recents.to_vec();
	let mine_cell = Rc::new(RefCell::new(current_my_reaction.map(str::to_string)));
	let emoji_rows = Rc::new(RefCell::new(Vec::<EmojiRow>::new()));
	let last_query = Rc::new(RefCell::new(String::new()));

	let state_reactions = Rc::new(RefCell::new(reactions));
	let active_filter = Rc::new(RefCell::new(initial_filter.map(str::to_string)));
	let filter_keys = Rc::new(RefCell::new(Vec::<Option<String>>::new()));
	let shown_people = Rc::new(RefCell::new(Vec::<ShownPersonRow>::new()));
	let apply_rc = Rc::new(on_apply_reaction);

	let sync_react_page = {
		let mine_cell = mine_cell.clone();
		let emoji_rows = emoji_rows.clone();
		Rc::new(move || {
			let (Some(rp), Some(r_ui)) = (react_panel.as_ref(), react_ui.as_ref()) else {
				return;
			};
			let mine_opt = mine_cell.borrow().clone();
			if mine_opt.is_none() && r_ui.remove_btn.has_focus() {
				r_ui.emoji_list.set_focus();
			}
			r_ui.remove_btn.show(mine_opt.is_some());

			let rows_guard = emoji_rows.borrow();
			let sel_emoji =
				r_ui.emoji_list.get_selection().and_then(|i| rows_guard.get(i as usize)).map(|r| r.emoji.as_str());
			let selecting_mine = sel_emoji.is_some_and(|e| mine_opt.as_deref().is_some_and(|m| same_emoji(m, e)));
			let next_btn_label =
				if mine_opt.is_some() { crate::i18n::tr("C&hange reaction") } else { crate::i18n::tr("R&eact") };
			r_ui.react_btn.set_label(next_btn_label);
			dialog_look::size_pill_button(&r_ui.react_btn);
			r_ui.react_btn.enable(!rows_guard.is_empty() && !selecting_mine);
			rp.layout();
			rp.refresh(false, None);
		})
	};

	let apply_emoji_filter = {
		let presets_vec = presets_vec.clone();
		let recents_vec = recents_vec.clone();
		let mine_cell = mine_cell.clone();
		let emoji_rows = emoji_rows.clone();
		let last_query = last_query.clone();
		let sync_react_page = sync_react_page.clone();
		Rc::new(move |announce_results: bool| {
			let Some(r_ui) = react_ui.as_ref() else { return };
			let query = r_ui.search_field.get_value();
			let trimmed = query.trim();
			let mine_ref = mine_cell.borrow();
			let new_rows = if trimmed.is_empty() {
				build_default_rows(&presets_vec, &recents_vec, mine_ref.as_deref())
			} else {
				build_search_rows(trimmed, mine_ref.as_deref())
			};
			let count = populate_emoji_list(
				&r_ui.emoji_list,
				&emoji_rows,
				new_rows,
				if trimmed.is_empty() { mine_ref.as_deref() } else { None },
				&r_ui.react_btn,
			);
			drop(mine_ref);
			sync_react_page();
			update_search_status(r_ui.announcer, &last_query, trimmed, count, announce_results);
		})
	};

	let populate_people = {
		let state_reactions = state_reactions.clone();
		let active_filter = active_filter.clone();
		let shown_people = shown_people.clone();
		let mine_cell = mine_cell.clone();
		Rc::new(move || {
			let (Some(vp), Some(v_ui)) = (viewer_panel.as_ref(), viewer_ui.as_ref()) else {
				return;
			};
			let guard = state_reactions.borrow();
			let groups = whatsnap::group_reactions(&guard);
			let total = guard.len();
			let has_own = mine_cell.borrow().is_some() || guard.iter().any(|r| r.is_own());
			let filter = active_filter.borrow().clone();

			let mut labels = Vec::<String>::new();
			let mut row_meta = Vec::<ShownPersonRow>::new();
			let remove_hint = crate::i18n::tr("Delete to remove");
			for g in &groups {
				if let Some(ref f) = filter
					&& !same_emoji(&g.emoji, f)
				{
					continue;
				}
				let emoji_lbl = emoji_panel::emoji_label(&g.emoji);
				for p in &g.reactors {
					let time_suffix =
						whatsnap::reaction_time_label(p.timestamp).map(|t| format!(" · {t}")).unwrap_or_default();
					let row_text = match (filter.is_some(), p.is_me) {
						(true, true) => format!("{}{} ({})", p.name, time_suffix, remove_hint),
						(true, false) => format!("{}{}", p.name, time_suffix),
						(false, true) => format!("{} — {}{} ({})", p.name, emoji_lbl, time_suffix, remove_hint),
						(false, false) => format!("{} — {}{}", p.name, emoji_lbl, time_suffix),
					};
					labels.push(row_text);
					row_meta.push(ShownPersonRow { is_own: p.is_me });
				}
			}

			if let Some(nb) = notebook_opt.as_ref() {
				nb.set_page_text(1, &crate::i18n::tr_fmt("Who reacted ({})", &[&total]));
			}
			v_ui.summary_label.set_label(&reactions_summary_text(&groups, total));
			let show_filter = groups.len() > 1;
			v_ui.filter_label.show(show_filter);
			v_ui.filter_combo.show(show_filter);

			let section_title = if total == 0 {
				crate::i18n::tr("People:").to_string()
			} else if let Some(emoji) = filter.as_deref() {
				crate::i18n::tr_fmt("{} ({}):", &[&emoji_panel::emoji_label(emoji), &labels.len()])
			} else {
				crate::i18n::tr_fmt("All reactions ({}):", &[&labels.len()])
			};
			v_ui.people_label.set_label(&section_title);

			let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
			v_ui.people_list.set_items(&refs);
			if !refs.is_empty() {
				v_ui.people_list.set_selection(0, true);
			}
			*shown_people.borrow_mut() = row_meta;

			let show_remove = can_react && has_own;
			if !show_remove && v_ui.remove_btn.has_focus() {
				v_ui.people_list.set_focus();
			}
			v_ui.remove_btn.show(show_remove);
			vp.layout();
			vp.refresh(false, None);
		})
	};

	let sync_viewer_data = {
		let state_reactions = state_reactions.clone();
		let filter_keys = filter_keys.clone();
		let active_filter = active_filter.clone();
		let populate_people = populate_people.clone();
		Rc::new(move || {
			if let Some(v_ui) = viewer_ui.as_ref() {
				let guard = state_reactions.borrow();
				let groups = whatsnap::group_reactions(&guard);
				let total = guard.len();
				drop(guard);
				sync_viewer_filter_combo(&v_ui.filter_combo, &filter_keys, &active_filter, &groups, total);
				populate_people();
			}
		})
	};

	apply_emoji_filter(false);
	sync_viewer_data();

	if let Some(v_ui) = viewer_ui.as_ref() {
		let active_for_combo = active_filter.clone();
		let keys_for_combo = filter_keys.clone();
		let populate_for_combo = populate_people.clone();
		let combo = v_ui.filter_combo;
		combo.on_selection_changed(move |_| {
			let idx = combo.get_selection().unwrap_or(0) as usize;
			let next = keys_for_combo.borrow().get(idx).cloned().flatten();
			*active_for_combo.borrow_mut() = next;
			populate_for_combo();
		});
	}

	let choose_emoji_and_close = {
		let mine_cell = mine_cell.clone();
		let apply_rc = apply_rc.clone();
		let dlg = dialog;
		Rc::new(move |emoji: String| {
			let next = if mine_cell.borrow().as_deref().is_some_and(|m| same_emoji(m, &emoji)) {
				String::new()
			} else {
				emoji
			};
			apply_rc(next);
			guard_enter_release();
			dlg.end_modal(ID_OK);
		})
	};

	let do_remove_live = {
		let mine_cell = mine_cell.clone();
		let state_reactions = state_reactions.clone();
		let apply_rc = apply_rc.clone();
		let apply_emoji_filter = apply_emoji_filter.clone();
		let sync_viewer_data = sync_viewer_data.clone();
		Rc::new(move |from_viewer: bool| {
			let has_own = mine_cell.borrow().is_some() || state_reactions.borrow().iter().any(|r| r.is_own());
			if !can_react || !has_own {
				return;
			}
			apply_rc(String::new());
			*mine_cell.borrow_mut() = None;
			state_reactions.borrow_mut().retain(|r| !r.is_own());
			let remaining = state_reactions.borrow().len();
			apply_emoji_filter(false);
			sync_viewer_data();
			if from_viewer
				&& remaining == 0
				&& let (Some(nb), Some(r_ui)) = (notebook_opt.as_ref(), react_ui.as_ref())
			{
				nb.set_selection(0);
				r_ui.emoji_list.set_focus();
				crate::platform::announce::announce(
					r_ui.announcer,
					crate::i18n::tr("Reaction removed. No reactions remaining."),
				);
				return;
			}
			let target_announcer = if from_viewer {
				viewer_ui.as_ref().map(|v| v.announcer).or_else(|| react_ui.as_ref().map(|r| r.announcer))
			} else {
				react_ui.as_ref().map(|r| r.announcer)
			};
			if let Some(ann) = target_announcer {
				let msg = if remaining == 0 {
					crate::i18n::tr("Reaction removed. No reactions remaining.")
				} else {
					crate::i18n::tr("Reaction removed.")
				};
				crate::platform::announce::announce(ann, msg);
			}
		})
	};

	let mut search_timer_opt = None;
	if let Some(r_ui) = react_ui.as_ref() {
		let sync_sel = sync_react_page.clone();
		r_ui.emoji_list.on_selection_changed(move |_| sync_sel());

		let emoji_rows_act = emoji_rows.clone();
		let choose_act = choose_emoji_and_close.clone();
		let el = r_ui.emoji_list;
		let activate_selected = Rc::new(move || {
			let sel = el.get_selection().unwrap_or(0) as usize;
			if let Some(emoji) = emoji_rows_act.borrow().get(sel).map(|r| r.emoji.clone()) {
				choose_act(emoji);
			}
		});

		search_timer_opt = Some(wire_debounced_search(
			&dialog,
			&r_ui.search_field,
			&r_ui.emoji_list,
			&emoji_rows,
			&apply_emoji_filter,
			&activate_selected,
		));

		let presets_keys = presets_vec.clone();
		let choose_slot = choose_emoji_and_close.clone();
		let activate_enter = activate_selected.clone();
		let rm_react_del = do_remove_live.clone();
		let sf = r_ui.search_field;
		r_ui.emoji_list.on_key_down(move |event| {
			if let WindowEventData::Keyboard(ref key) = event {
				let code = key.get_key_code();
				if key.control_down() && keys::is_letter(code, 'F') {
					sf.set_focus();
					sf.select_all();
					event.skip(false);
					return;
				}
				if !key.control_down()
					&& !key.alt_down()
					&& let Some(slot) = digit_slot_from_key(code)
					&& let Some(emoji) = presets_keys.get(slot).map(|s| s.trim()).filter(|s| !s.is_empty())
				{
					choose_slot(emoji.to_string());
					event.skip(false);
					return;
				}
				if keys::is_delete(code) && !key.control_down() && !key.alt_down() && !key.shift_down() {
					rm_react_del(false);
					event.skip(false);
					return;
				}
			}
			event.skip(true);
		});
		let emoji_enter_guard = Rc::new(Cell::new(opened_with_enter && !show_viewer_initially));
		keys::on_enter(&r_ui.emoji_list, emoji_enter_guard, move || activate_enter());

		let activate_dbl = activate_selected.clone();
		r_ui.emoji_list.on_item_double_clicked(move |_| activate_dbl());
		let activate_btn = activate_selected.clone();
		r_ui.react_btn.on_click(move |_| activate_btn());

		let rm_btn_react = do_remove_live.clone();
		r_ui.remove_btn.on_click(move |_| rm_btn_react(false));
	}

	if let Some(v_ui) = viewer_ui.as_ref() {
		let rm_btn_viewer = do_remove_live.clone();
		v_ui.remove_btn.on_click(move |_| rm_btn_viewer(true));

		let rm_people_key = do_remove_live.clone();
		let shown_people_keys = shown_people.clone();
		let people_list = v_ui.people_list;
		people_list.on_key_down(move |event| {
			if let WindowEventData::Keyboard(ref key) = event {
				let code = key.get_key_code();
				let no_mods = !key.control_down() && !key.alt_down() && !key.shift_down();
				if no_mods && keys::is_delete(code) {
					let sel_is_own = people_list
						.get_selection()
						.and_then(|i| shown_people_keys.borrow().get(i as usize).map(|r| r.is_own))
						.unwrap_or(false);
					if sel_is_own && can_react {
						rm_people_key(true);
						event.skip(false);
						return;
					}
				}
			}
			event.skip(true);
		});

		let rm_people_enter = do_remove_live.clone();
		let shown_people_enter = shown_people.clone();
		let people_enter_guard = Rc::new(Cell::new(opened_with_enter && show_viewer_initially));
		keys::on_enter(&people_list, people_enter_guard, move || {
			let sel_is_own = people_list
				.get_selection()
				.and_then(|i| shown_people_enter.borrow().get(i as usize).map(|r| r.is_own))
				.unwrap_or(false);
			if sel_is_own && can_react {
				rm_people_enter(true);
			}
		});

		let rm_people_dbl = do_remove_live.clone();
		let shown_people_dbl = shown_people.clone();
		let people_list_dbl = v_ui.people_list;
		people_list_dbl.on_item_double_clicked(move |_| {
			let sel_is_own = people_list_dbl
				.get_selection()
				.and_then(|i| shown_people_dbl.borrow().get(i as usize).map(|r| r.is_own))
				.unwrap_or(false);
			if sel_is_own && can_react {
				rm_people_dbl(true);
			}
		});
	}

	if let (Some(nb), Some(r_ui), Some(v_ui)) = (notebook_opt, react_ui, viewer_ui) {
		let switching = Rc::new(std::cell::Cell::new(None::<bool>));
		let switching_start = switching.clone();
		nb.on_page_changing(move |_| {
			if switching_start.get().is_none() {
				dialog.freeze();
				switching_start.set(Some(nb.has_focus()));
			}
		});
		nb.on_page_changed(move |event| {
			let Some(tabs_had_focus) = switching.take() else { return };
			let page = event.get_selection().unwrap_or(0);
			if page == 0 {
				if let Some(rp) = react_panel.as_ref() {
					rp.layout();
				}
			} else if let Some(vp) = viewer_panel.as_ref() {
				vp.layout();
			}
			dialog.thaw();
			if tabs_had_focus {
				return;
			}
			if page == 0 {
				r_ui.emoji_list.set_focus();
			} else {
				v_ui.people_list.set_focus();
			}
		});
	}

	close_btn.on_click(move |_| {
		guard_enter_release();
		dialog.end_modal(ID_CANCEL);
	});
	keys::escape_cancels_anywhere(dialog);

	if show_viewer_initially {
		if let Some(v_ui) = viewer_ui.as_ref() {
			v_ui.people_list.set_focus();
		}
	} else if let Some(r_ui) = react_ui.as_ref() {
		if !emoji_rows.borrow().is_empty() {
			r_ui.emoji_list.set_focus();
		} else {
			r_ui.search_field.set_focus();
		}
	}

	let owner = windows::Win32::Foundation::HWND(parent.get_handle().cast());
	crate::platform::focus::show_modal_and_refocus(owner, false, || dialog.show_modal());
	if let Some(timer) = search_timer_opt {
		timer.stop();
	}
	guard_enter_release();
	dialog.destroy();
}

/// Searchable single-emoji picker used by Settings -> Customize Quick Reaction Keys.
pub fn show_emoji_picker_dialog(parent: &impl WxWidget, title: &str, current: &str) -> Option<String> {
	let dialog = Dialog::builder(parent, title)
		.with_size(400, 460)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);
	let outer = BoxSizer::builder(Orientation::Vertical).build();
	let panel = Panel::builder(&dialog).build();
	theme::style_content(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let (search_field, announcer) = create_search_widgets(&panel, &sizer, 12);

	let list_label = StaticText::builder(&panel).with_label(crate::i18n::tr("&Emojis:")).build();
	list_label.set_font(&theme::Fonts::label());
	sizer.add(&list_label, 0, SizerFlag::Left | SizerFlag::Top, 8);

	let list = ListBox::builder(&panel).build();
	list.set_font(&theme::Fonts::body());
	sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, 10);

	let ok_btn = Button::builder(&panel).with_label(crate::i18n::tr("OK")).build();
	dialog_look::pill_button(&ok_btn, true, theme::Palette::CONTENT_BG());
	let cancel_btn = Button::builder(&panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Cancel")).build();
	dialog_look::pill_button(&cancel_btn, false, theme::Palette::CONTENT_BG());
	dialog_look::button_row(&sizer, &[&ok_btn, &cancel_btn]);

	panel.set_sizer(sizer, true);
	dialog_look::paint_fields(&panel, &[(search_field, Field::Search)]);
	outer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(outer, true);
	dialog.set_escape_id(ID_CANCEL);
	dialog.center();

	let current_owned = current.trim().to_string();
	let rows = Rc::new(RefCell::new(Vec::<EmojiRow>::new()));
	let chosen = Rc::new(RefCell::new(None::<String>));
	let last_query = Rc::new(RefCell::new(String::new()));

	let apply_filter = {
		let current_owned = current_owned.clone();
		let rows = rows.clone();
		let last_query = last_query.clone();
		Rc::new(move |announce_results: bool| {
			let query = search_field.get_value();
			let trimmed = query.trim();
			let defaults: Vec<String> =
				crate::settings::DEFAULT_REACTION_PRESETS.iter().map(|s| s.to_string()).collect();
			let mine = (!current_owned.is_empty()).then_some(current_owned.as_str());
			let new_rows = if trimmed.is_empty() {
				build_default_rows(&defaults, &[], mine)
			} else {
				build_search_rows(trimmed, mine)
			};
			let count =
				populate_emoji_list(&list, &rows, new_rows, if trimmed.is_empty() { mine } else { None }, &ok_btn);
			update_search_status(announcer, &last_query, trimmed, count, announce_results);
		})
	};

	apply_filter(false);

	let accept = {
		let rows = rows.clone();
		let chosen = chosen.clone();
		let dlg = dialog;
		Rc::new(move || {
			let sel = list.get_selection().unwrap_or(0) as usize;
			if let Some(emoji) = rows.borrow().get(sel).map(|r| r.emoji.clone()) {
				*chosen.borrow_mut() = Some(emoji);
				guard_enter_release();
				dlg.end_modal(ID_OK);
			}
		})
	};

	let search_timer = wire_debounced_search(&dialog, &search_field, &list, &rows, &apply_filter, &accept);

	let accept_dbl = accept.clone();
	list.on_item_double_clicked(move |_| accept_dbl());
	let accept_enter = accept.clone();
	keys::on_enter(&list, Rc::default(), move || accept_enter());
	let accept_ok = accept.clone();
	ok_btn.on_click(move |_| accept_ok());
	cancel_btn.on_click(move |_| {
		guard_enter_release();
		dialog.end_modal(ID_CANCEL);
	});
	keys::escape_cancels_anywhere(dialog);

	search_field.set_focus();
	let owner = windows::Win32::Foundation::HWND(parent.get_handle().cast());
	crate::platform::focus::show_modal_and_refocus(owner, false, || dialog.show_modal());
	search_timer.stop();
	guard_enter_release();
	let out = chosen.borrow_mut().take();
	dialog.destroy();
	out
}

/// Dialog for customizing the 10 quick-reaction number keys (1–9, 0) in Settings -> Chats.
pub fn show_quick_presets_dialog(parent: &impl WxWidget, presets: &[String]) -> Option<Vec<String>> {
	let dialog = Dialog::builder(parent, crate::i18n::tr("Customize Quick Reactions (Ctrl+1 to Ctrl+0)"))
		.with_size(460, 440)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);
	let outer = BoxSizer::builder(Orientation::Vertical).build();
	let panel = Panel::builder(&dialog).build();
	theme::style_content(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let hint = StaticText::builder(&panel)
		.with_label(crate::i18n::tr("Quick reactions, used with Ctrl+1 to Ctrl+0 on a message:"))
		.build();
	theme::style_muted_label(&hint);
	hint.wrap(420);
	sizer.add(&hint, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 12);

	let list = ListBox::builder(&panel).build();
	list.set_font(&theme::Fonts::body());
	sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::All, 10);

	let announcer = StaticText::builder(&panel).with_label("").build();
	live_region::set_live_region(&announcer);
	theme::style_muted_label(&announcer);
	sizer.add(&announcer, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, 8);

	let action_row = BoxSizer::builder(Orientation::Horizontal).build();
	let change_btn = Button::builder(&panel).with_label(crate::i18n::tr("&Change emoji...")).build();
	dialog_look::pill_button(&change_btn, false, theme::Palette::CONTENT_BG());
	let clear_btn = Button::builder(&panel).with_label(crate::i18n::tr("C&lear")).build();
	dialog_look::pill_button(&clear_btn, false, theme::Palette::CONTENT_BG());
	let reset_btn = Button::builder(&panel).with_label(crate::i18n::tr("&Reset to defaults")).build();
	dialog_look::pill_button(&reset_btn, false, theme::Palette::CONTENT_BG());
	let up_btn = Button::builder(&panel).with_label(crate::i18n::tr("Move &up")).build();
	dialog_look::pill_button(&up_btn, false, theme::Palette::CONTENT_BG());
	let down_btn = Button::builder(&panel).with_label(crate::i18n::tr("Move do&wn")).build();
	dialog_look::pill_button(&down_btn, false, theme::Palette::CONTENT_BG());
	action_row.add(&change_btn, 0, SizerFlag::Right, 8);
	action_row.add(&clear_btn, 0, SizerFlag::Right, 8);
	action_row.add(&up_btn, 0, SizerFlag::Right, 8);
	action_row.add(&down_btn, 0, SizerFlag::Right, 8);
	action_row.add(&reset_btn, 0, SizerFlag::empty(), 0);
	sizer.add_sizer(&action_row, 0, SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom, 10);

	let ok_btn = Button::builder(&panel).with_label(crate::i18n::tr("OK")).build();
	dialog_look::pill_button(&ok_btn, true, theme::Palette::CONTENT_BG());
	let cancel_btn = Button::builder(&panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Cancel")).build();
	dialog_look::pill_button(&cancel_btn, false, theme::Palette::CONTENT_BG());
	dialog_look::button_row(&sizer, &[&ok_btn, &cancel_btn]);

	panel.set_sizer(sizer, true);
	outer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(outer, true);
	dialog.set_escape_id(ID_CANCEL);
	dialog.center();

	let current = Rc::new(RefCell::new(crate::settings::normalized_reaction_presets(presets)));
	let saved = Rc::new(RefCell::new(None::<Vec<String>>));

	let sync_action_states = {
		let current = current.clone();
		Rc::new(move || {
			let cur = current.borrow();
			let sel_has_emoji =
				list.get_selection().and_then(|i| cur.get(i as usize)).is_some_and(|e| !e.trim().is_empty());
			let is_default = cur.iter().map(|s| s.trim()).eq(crate::settings::DEFAULT_REACTION_PRESETS.iter().copied());
			clear_btn.enable(sel_has_emoji);
			reset_btn.enable(!is_default);
			let sel = list.get_selection().map(|i| i as usize);
			up_btn.enable(sel.is_some_and(|i| i > 0));
			down_btn.enable(sel.is_some_and(|i| i + 1 < cur.len()));
		})
	};

	let refresh = {
		let current = current.clone();
		let sync_action_states = sync_action_states.clone();
		Rc::new(move |keep_sel: Option<u32>| {
			let items: Vec<String> = current
				.borrow()
				.iter()
				.enumerate()
				.map(|(i, emoji)| {
					let key = slot_key_label(i);
					let trimmed = emoji.trim();
					if trimmed.is_empty() {
						crate::i18n::tr_fmt("Ctrl+{}: (empty)", &[&key])
					} else {
						crate::i18n::tr_fmt("Ctrl+{}: {}", &[&key, &emoji_panel::emoji_label(trimmed)])
					}
				})
				.collect();
			let refs: Vec<&str> = items.iter().map(String::as_str).collect();
			list.set_items(&refs);
			if !items.is_empty() {
				let idx = keep_sel.unwrap_or(0).min(items.len() as u32 - 1);
				list.set_selection(idx, true);
			}
			sync_action_states();
		})
	};

	refresh(Some(0));

	let sync_sel = sync_action_states.clone();
	list.on_selection_changed(move |_| sync_sel());

	let edit_selected = {
		let current = current.clone();
		let refresh = refresh.clone();
		let dlg_ref = dialog;
		Rc::new(move || {
			let Some(sel) = list.get_selection() else { return };
			let idx = sel as usize;
			let cur_emoji = current.borrow().get(idx).cloned().unwrap_or_default();
			let key_lbl = slot_key_label(idx);
			let title = crate::i18n::tr_fmt("Choose emoji for Ctrl+{}", &[&key_lbl]);
			if let Some(picked) = show_emoji_picker_dialog(&dlg_ref, &title, &cur_emoji) {
				if let Some(slot) = current.borrow_mut().get_mut(idx) {
					*slot = picked.clone();
				}
				refresh(Some(sel));
				crate::platform::announce::announce(
					announcer,
					&crate::i18n::tr_fmt("Ctrl+{} set to {}.", &[&key_lbl, &emoji_panel::emoji_label(&picked)]),
				);
			}
		})
	};

	let clear_selected = {
		let current_clr = current.clone();
		let refresh_clr = refresh.clone();
		Rc::new(move || {
			if let Some(sel) = list.get_selection() {
				let idx = sel as usize;
				let had_value = current_clr.borrow().get(idx).is_some_and(|s| !s.trim().is_empty());
				if !had_value {
					return;
				}
				if let Some(slot) = current_clr.borrow_mut().get_mut(idx) {
					slot.clear();
				}
				refresh_clr(Some(sel));
				crate::platform::announce::announce(
					announcer,
					&crate::i18n::tr_fmt("Cleared Ctrl+{}.", &[&slot_key_label(idx)]),
				);
			}
		})
	};

	// Swaps the selected key's emoji with its neighbour's, so an emoji can be
	// moved to another key without clearing anything.
	let move_selected = {
		let current = current.clone();
		let refresh = refresh.clone();
		Rc::new(move |up: bool| {
			let Some(sel) = list.get_selection() else { return };
			let from = sel as usize;
			let len = current.borrow().len();
			let Some(to) = (if up { from.checked_sub(1) } else { Some(from + 1).filter(|&t| t < len) }) else {
				return;
			};
			current.borrow_mut().swap(from, to);
			refresh(Some(to as u32));
			let emoji = current.borrow().get(to).cloned().unwrap_or_default();
			let what = if emoji.trim().is_empty() {
				crate::i18n::tr("Empty").to_string()
			} else {
				emoji_panel::emoji_label(emoji.trim()).to_string()
			};
			crate::platform::announce::announce(
				announcer,
				&crate::i18n::tr_fmt("{} moved to Ctrl+{}.", &[&what, &slot_key_label(to)]),
			);
		})
	};
	let move_up = move_selected.clone();
	up_btn.on_click(move |_| move_up(true));
	let move_down = move_selected.clone();
	down_btn.on_click(move |_| move_down(false));

	let edit_btn = edit_selected.clone();
	change_btn.on_click(move |_| edit_btn());
	let edit_dbl = edit_selected.clone();
	list.on_item_double_clicked(move |_| edit_dbl());
	let edit_enter = edit_selected.clone();
	keys::on_enter(&list, Rc::default(), move || edit_enter());

	let clr_btn = clear_selected.clone();
	clear_btn.on_click(move |_| clr_btn());
	let clr_key = clear_selected.clone();
	let move_key = move_selected.clone();
	list.on_key_down(move |event| {
		if let WindowEventData::Keyboard(ref key) = event
			&& key.alt_down()
			&& !key.control_down()
			&& !key.shift_down()
			&& (keys::is_up(key.get_key_code()) || keys::is_down(key.get_key_code()))
		{
			move_key(keys::is_up(key.get_key_code()));
			event.skip(false);
			return;
		}
		if let WindowEventData::Keyboard(ref key) = event
			&& !key.control_down()
			&& !key.alt_down()
			&& !key.shift_down()
			&& keys::is_delete(key.get_key_code())
		{
			clr_key();
			event.skip(false);
			return;
		}
		event.skip(true);
	});

	let current_rst = current.clone();
	let refresh_rst = refresh.clone();
	reset_btn.on_click(move |_| {
		*current_rst.borrow_mut() = crate::settings::DEFAULT_REACTION_PRESETS.iter().map(|s| s.to_string()).collect();
		refresh_rst(list.get_selection());
		crate::platform::announce::announce(announcer, crate::i18n::tr("Reset quick reaction keys to defaults."));
	});

	let saved_ok = saved.clone();
	let current_ok = current.clone();
	let dlg_ok = dialog;
	ok_btn.on_click(move |_| {
		*saved_ok.borrow_mut() = Some(current_ok.borrow().clone());
		dlg_ok.end_modal(ID_OK);
	});
	cancel_btn.on_click(move |_| dialog.end_modal(ID_CANCEL));
	keys::escape_cancels_anywhere(dialog);

	list.set_focus();
	let owner = windows::Win32::Foundation::HWND(parent.get_handle().cast());
	crate::platform::focus::show_modal_and_refocus(owner, false, || dialog.show_modal());
	let out = saved.borrow_mut().take();
	dialog.destroy();
	out
}
