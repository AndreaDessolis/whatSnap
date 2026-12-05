use std::{cell::RefCell, rc::Rc};

use wxdragon::prelude::*;

use crate::ui::{
	contact_picker::format_phone_digits,
	dialog_look::{self, Field},
	theme,
};

#[derive(Clone)]
pub struct BlockedEntry {
	pub jid: String,
	pub name: String,
	pub phone: String,
}

impl BlockedEntry {
	fn formatted_phone(&self) -> Option<String> {
		let digits = self.phone.trim().trim_start_matches('+');
		if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
			return None;
		}
		Some(format_phone_digits(digits))
	}

	fn display_name_and_phone(&self) -> (String, Option<String>) {
		let trimmed = self.name.trim();
		let phone = self.formatted_phone();
		let Some(formatted) = phone else {
			return (if trimmed.is_empty() { self.jid.clone() } else { trimmed.to_string() }, None);
		};
		if trimmed.is_empty() {
			return (formatted, None);
		}
		let phone_digits = self.phone.trim().trim_start_matches('+');
		let name_only_phone_chars =
			trimmed.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')'));
		let name_digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
		if name_only_phone_chars && !phone_digits.is_empty() && name_digits == phone_digits {
			return (formatted, None);
		}
		(trimmed.to_string(), Some(formatted))
	}

	fn label(&self) -> String {
		match self.display_name_and_phone() {
			(name, Some(phone)) => format!("{name}, {phone}"),
			(name, None) => name,
		}
	}

	fn row_label(&self) -> String {
		match self.display_name_and_phone() {
			(name, Some(phone)) => format!("{name} {phone}"),
			(name, None) => name,
		}
	}

	fn matches_query(&self, query: &whatsnap::search::Query) -> bool {
		let raw_digits = self.phone.trim().trim_start_matches('+');
		let name = self.name.trim();
		query.matches(&whatsnap::search::Searchable {
			names: &[name, self.jid.as_str()],
			phone: (!raw_digits.is_empty()).then_some(raw_digits),
		})
	}
}

pub struct BlockedContacts {
	pub dialog: Dialog,
	search_field: TextCtrl,
	list: ListBox,
	list_label: StaticText,
	unblock_btn: Button,
	announcer: StaticText,
	all_entries: RefCell<Vec<BlockedEntry>>,
	shown_entries: RefCell<Vec<BlockedEntry>>,
}

impl BlockedContacts {
	pub fn apply(&self, entries: &[BlockedEntry]) {
		*self.all_entries.borrow_mut() = entries.to_vec();
		let query = self.search_field.get_value();
		self.refresh_filter(&query);
	}

	fn refresh_filter(&self, raw_query: &str) {
		let query_text = raw_query.trim();
		let search = whatsnap::search::Query::new(query_text, None);
		let (all, total) = {
			let borrowed = self.all_entries.borrow();
			let filtered: Vec<BlockedEntry> = if search.is_empty() {
				borrowed.clone()
			} else {
				borrowed.iter().filter(|e| e.matches_query(&search)).cloned().collect()
			};
			(filtered, borrowed.len())
		};
		let previous_jid = self.selected().map(|e| e.jid);
		let previous_idx = self.list.get_selection().unwrap_or(0) as usize;
		let labels: Vec<String> = all.iter().map(BlockedEntry::row_label).collect();
		let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
		self.list.freeze();
		self.list.set_items(&label_refs);
		if !all.is_empty() {
			let target_idx = previous_jid
				.and_then(|jid| all.iter().position(|e| e.jid == jid))
				.unwrap_or_else(|| previous_idx.min(all.len() - 1));
			self.list.set_selection(target_idx as u32, true);
		} else if self.unblock_btn.has_focus() {
			self.search_field.set_focus();
		}
		self.list.thaw();
		self.list_label.set_label(&match (total, all.len(), search.is_empty()) {
			(0, _, _) => crate::i18n::tr("Blocked contacts: none").to_string(),
			(n, _, true) => crate::i18n::tr_fmt("Blocked contacts ({})", &[&n]),
			(n, shown, false) => crate::i18n::tr_fmt("Blocked contacts ({} of {})", &[&shown, &n]),
		});
		self.unblock_btn.enable(!all.is_empty());
		*self.shown_entries.borrow_mut() = all;
	}

	pub fn announce(&self, message: &str) {
		crate::platform::announce::announce(self.announcer, message);
	}

	fn selected(&self) -> Option<BlockedEntry> {
		let idx = self.list.get_selection()? as usize;
		self.shown_entries.borrow().get(idx).cloned()
	}
}

pub fn show_blocked_contacts(
	parent: &impl WxWidget,
	entries: &[BlockedEntry],
	ws_tx: std::sync::mpsc::Sender<String>,
	add: impl Fn() + 'static,
	store: impl Fn(Option<Rc<BlockedContacts>>),
) {
	let dialog = Dialog::builder(parent, crate::i18n::tr("Blocked Contacts"))
		.with_size(460, 560)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);
	let panel = Panel::builder(&dialog).build();
	theme::style_content(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let info_label = StaticText::builder(&panel)
		.with_label(crate::i18n::tr("Blocked contacts will no longer be able to call you or send you messages."))
		.build();
	theme::style_muted_label(&info_label);
	info_label.wrap(420);
	sizer.add(&info_label, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 12);

	let search_label = StaticText::builder(&panel).with_label(crate::i18n::tr("Search blocked contacts")).build();
	theme::style_muted_label(&search_label);
	sizer.add(&search_label, 0, SizerFlag::Left | SizerFlag::Top, 10);
	let search_field = TextCtrl::builder(&panel).with_style(dialog_look::field_style(TextCtrlStyle::Default)).build();
	dialog_look::add_field(&sizer, &search_field, Field::Search, 0);

	let list_label = StaticText::builder(&panel).with_label(crate::i18n::tr("Blocked contacts")).build();
	list_label.set_font(&theme::Fonts::body_strong());
	sizer.add(&list_label, 0, SizerFlag::Left | SizerFlag::Top, 12);
	let list =
		ListBox::builder(&panel).with_style(ListBoxStyle::from_bits_retain(crate::ui::chat_rows::OWNER_DRAW)).build();
	list.set_font(&theme::Fonts::body());
	sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);

	let announcer = StaticText::builder(&panel).with_label("").build();
	live_region::set_live_region(&announcer);
	theme::style_muted_label(&announcer);
	sizer.add(&announcer, 0, SizerFlag::Left | SizerFlag::Top, 8);

	let buttons = BoxSizer::builder(Orientation::Horizontal).build();
	let unblock_btn = Button::builder(&panel).with_label(crate::i18n::tr("Unblock")).build();
	dialog_look::pill_button(&unblock_btn, false, theme::Palette::CONTENT_BG());
	let add_btn = Button::builder(&panel).with_label(crate::i18n::tr("Block a contact...")).build();
	dialog_look::pill_button(&add_btn, false, theme::Palette::CONTENT_BG());
	let close_btn = Button::builder(&panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Close")).build();
	dialog_look::pill_button(&close_btn, false, theme::Palette::CONTENT_BG());
	buttons.add(&unblock_btn, 0, SizerFlag::Right, 8);
	buttons.add(&add_btn, 0, SizerFlag::Right, 8);
	buttons.add_stretch_spacer(1);
	buttons.add(&close_btn, 0, SizerFlag::empty(), 0);
	sizer.add_sizer(&buttons, 0, SizerFlag::Expand | SizerFlag::All, 12);
	panel.set_sizer(sizer, true);
	dialog_look::paint_fields(&panel, &[(search_field, Field::Search)]);
	let outer = BoxSizer::builder(Orientation::Vertical).build();
	outer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(outer, true);
	dialog.center();

	let blocked = Rc::new(BlockedContacts {
		dialog,
		search_field,
		list,
		list_label,
		unblock_btn,
		announcer,
		all_entries: RefCell::new(Vec::new()),
		shown_entries: RefCell::new(Vec::new()),
	});
	let blocked_rows = blocked.clone();
	dialog_look::contact_rows(&list, move |index| {
		blocked_rows.shown_entries.try_borrow().ok().and_then(|entries| entries.get(index).map(|e| e.jid.clone()))
	});
	blocked.apply(entries);
	store(Some(blocked.clone()));

	let search_timer = Rc::new(Timer::new(&dialog));
	let blocked_search = blocked.clone();
	search_timer.on_tick(move |_| {
		let query = blocked_search.search_field.get_value();
		blocked_search.refresh_filter(&query);
		let shown = blocked_search.shown_entries.borrow().len();
		let total = blocked_search.all_entries.borrow().len();
		if !query.trim().is_empty() {
			let msg = crate::i18n::tr_fmt("{} of {} blocked contacts shown.", &[&shown, &total]);
			blocked_search.announce(&msg);
		}
	});
	let timer_for_typing = search_timer.clone();
	search_field.on_text_changed(move |_| {
		timer_for_typing.stop();
		timer_for_typing.start(250, true);
	});

	let blocked_unblock = blocked.clone();
	unblock_btn.on_click(move |_| {
		if let Some(entry) = blocked_unblock.selected() {
			let payload = serde_json::json!({ "action": "unblock_contact", "data": { "jid": entry.jid } });
			let _ = ws_tx.send(payload.to_string());
			let msg = crate::i18n::tr_fmt("Unblocking {}...", &[&entry.label()]);
			blocked_unblock.announce(&msg);
		}
	});
	add_btn.on_click(move |_| add());
	close_btn.on_click(move |_| dialog.end_modal(ID_CANCEL));

	crate::ui::keys::escape_cancels_anywhere(dialog);

	if entries.is_empty() {
		add_btn.set_focus();
	} else {
		list.set_focus();
	}
	dialog.show_modal();
	store(None);
	dialog.destroy();
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn blocked_entry_hides_duplicate_phone_but_keeps_real_names_starting_with_plus() {
		let unnamed_phone = BlockedEntry {
			jid: "919876543210@s.whatsapp.net".to_string(),
			name: "+91 98765 43210".to_string(),
			phone: "+919876543210".to_string(),
		};
		assert_eq!(unnamed_phone.display_name_and_phone().1, None);
		assert!(!unnamed_phone.row_label().contains(','));

		let plus_named = BlockedEntry {
			jid: "919876543210@s.whatsapp.net".to_string(),
			name: "+Office".to_string(),
			phone: "+919876543210".to_string(),
		};
		let (name, phone) = plus_named.display_name_and_phone();
		assert_eq!(name, "+Office");
		assert!(phone.is_some());
	}
}
