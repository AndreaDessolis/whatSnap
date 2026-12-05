//! Creating or changing your username and its key, like WA Web's
//! WAWebSetUsernameDrawer and WAWebCreateUsernameKeyDrawer.

use std::{
	cell::{Cell, RefCell},
	rc::Rc,
};

use wxdragon::prelude::*;

use crate::ui::{
	dialog_look::{self, Field},
	theme,
};

/// What the username dialog ended with.
#[derive(Clone, Debug, Default)]
pub struct UsernameSaved {
	pub username: String,
	pub previous: String,
	pub offer_key: bool,
}

pub struct UsernameDialog {
	pub dialog: Dialog,
	field: TextCtrl,
	status: StaticText,
	save_btn: Button,
	original: String,
	available: Cell<bool>,
	saving: Cell<bool>,
	saved: RefCell<Option<UsernameSaved>>,
}

impl UsernameDialog {
	fn typed(&self) -> String {
		self.field.get_value().trim().trim_start_matches('@').to_string()
	}

	fn set_status(&self, text: &str) {
		crate::platform::announce::announce(self.status, text);
		self.status.wrap(400);
		self.dialog.layout();
	}

	fn update_save(&self) {
		self.save_btn.enable(self.available.get() && !self.saving.get() && self.typed() != self.original);
	}

	/// The server's answer about whether a name is free.
	pub fn on_check(&self, username: &str, available: bool, error: &str) {
		if username.trim_start_matches('@') != self.typed() {
			return;
		}
		self.available.set(available);
		if available {
			self.set_status(crate::i18n::tr("This username is available."));
		} else {
			let text = if error.is_empty() { "This username is not available." } else { error };
			self.set_status(&crate::i18n::translate_backend_message(text));
		}
		self.update_save();
	}

	/// The server's answer to Save.
	pub fn on_saved(&self, data: &serde_json::Value) {
		let s = |k: &str| data.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
		if s("username") != self.typed() || !self.saving.get() {
			return;
		}
		self.saving.set(false);
		if data.get("ok").and_then(|v| v.as_bool()) == Some(true) {
			*self.saved.borrow_mut() = Some(UsernameSaved {
				username: s("username"),
				previous: s("previous"),
				offer_key: data.get("offerKey").and_then(|v| v.as_bool()).unwrap_or(false),
			});
			self.dialog.end_modal(ID_OK);
			return;
		}
		let error = s("error");
		let text = if error.is_empty() { "We couldn't complete your request." } else { error.as_str() };
		self.set_status(&crate::i18n::translate_backend_message(text));
		self.update_save();
	}
}

/// Opens the username dialog over `parent`; `current` is the username you
/// have now, or "" to create one. Returns what was saved.
pub fn show_username_dialog(
	parent: &impl WxWidget,
	current: &str,
	max_length: usize,
	ws_tx: std::sync::mpsc::Sender<String>,
	store: impl Fn(Option<Rc<UsernameDialog>>),
) -> Option<UsernameSaved> {
	let creating = current.is_empty();
	let title = if creating { crate::i18n::tr("Create Username") } else { crate::i18n::tr("Change Username") };
	let dialog = Dialog::builder(parent, title)
		.with_size(460, 320)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);
	let panel = Panel::builder(&dialog).build();
	theme::style_content(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let field_label = StaticText::builder(&panel).with_label(crate::i18n::tr("Username")).build();
	theme::style_muted_label(&field_label);
	sizer.add(&field_label, 0, SizerFlag::Left | SizerFlag::Top, 12);
	let field = TextCtrl::builder(&panel).with_style(dialog_look::field_style(TextCtrlStyle::Default)).build();
	field.set_name(crate::i18n::tr("Username"));
	if max_length > 0 {
		field.set_max_length(max_length);
	}
	field.set_value(current);
	dialog_look::add_field(&sizer, &field, Field::Line, 0);

	let status = StaticText::builder(&panel).with_label("").build();
	live_region::set_live_region(&status);
	theme::style_muted_label(&status);
	sizer.add(&status, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 8);

	let note = StaticText::builder(&panel)
		.with_label(if creating {
			crate::i18n::tr("People will be able to find you with this username.")
		} else {
			crate::i18n::tr("People in your conversations will see your new username after you change it.")
		})
		.build();
	theme::style_muted_label(&note);
	note.wrap(420);
	sizer.add(&note, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);
	let rules = StaticText::builder(&panel)
		.with_label(crate::i18n::tr("Usernames can only have a-z, 0-9, periods and underscores."))
		.build();
	theme::style_muted_label(&rules);
	rules.wrap(420);
	sizer.add(&rules, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 6);

	let save_btn = Button::builder(&panel).with_id(ID_OK).with_label(crate::i18n::tr("Save")).build();
	dialog_look::pill_button(&save_btn, true, theme::Palette::CONTENT_BG());
	let cancel_btn = Button::builder(&panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Cancel")).build();
	dialog_look::pill_button(&cancel_btn, false, theme::Palette::CONTENT_BG());
	dialog_look::button_row(&sizer, &[&save_btn, &cancel_btn]);
	panel.set_sizer(sizer, true);
	dialog_look::paint_fields(&panel, &[(field, Field::Line)]);
	let outer = BoxSizer::builder(Orientation::Vertical).build();
	outer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(outer, true);
	dialog.center();
	save_btn.enable(false);

	let this = Rc::new(UsernameDialog {
		dialog,
		field,
		status,
		save_btn,
		original: current.to_string(),
		available: Cell::new(false),
		saving: Cell::new(false),
		saved: RefCell::new(None),
	});
	store(Some(this.clone()));

	// WA Web checks a name 750 ms after typing stops.
	let check_timer = Rc::new(Timer::new(&dialog));
	let this_tick = this.clone();
	let tx_check = ws_tx.clone();
	check_timer.on_tick(move |_| {
		let name = this_tick.typed();
		if name.is_empty() || name == this_tick.original {
			return;
		}
		let payload = serde_json::json!({ "action": "check_username", "data": { "username": name } });
		let _ = tx_check.send(payload.to_string());
	});
	let this_typing = this.clone();
	let timer_typing = check_timer.clone();
	field.on_text_changed(move |_| {
		this_typing.available.set(false);
		this_typing.update_save();
		timer_typing.stop();
		if this_typing.typed().is_empty() || this_typing.typed() == this_typing.original {
			this_typing.status.set_label("");
			return;
		}
		timer_typing.start(750, true);
	});

	let this_save = this.clone();
	let tx_save = ws_tx;
	save_btn.on_click(move |_| {
		if !this_save.available.get() || this_save.saving.get() {
			return;
		}
		this_save.saving.set(true);
		this_save.update_save();
		this_save.set_status(crate::i18n::tr("Saving..."));
		let payload = serde_json::json!({ "action": "set_username", "data": { "username": this_save.typed() } });
		let _ = tx_save.send(payload.to_string());
	});
	cancel_btn.on_click(move |_| dialog.end_modal(ID_CANCEL));
	crate::ui::keys::escape_cancels_anywhere(dialog);

	field.set_focus();
	field.select_all();
	let result = dialog.show_modal();
	check_timer.stop();
	store(None);
	let saved = this.saved.borrow().clone();
	dialog.destroy();
	if result == ID_OK { saved } else { None }
}

/// A new key suggestion: four random digits, like WA Web's
/// generateUsernameKeySuggestion.
pub fn suggest_key() -> String {
	let hex = crate::util::random_hex();
	hex.as_bytes()
		.chunks(2)
		.take(4)
		.map(|pair| {
			let byte = u8::from_str_radix(std::str::from_utf8(pair).unwrap_or("0"), 16).unwrap_or(0);
			char::from(b'0' + byte % 10)
		})
		.collect()
}

/// What the key dialog ended with.
pub enum KeyChoice {
	Save(String),
	Remove,
}

/// WA Web's key screen: a suggested key you can reroll, saved as is.
/// `current` is the key you have now, or "".
pub fn show_key_dialog(parent: &impl WxWidget, username: &str, current: &str) -> Option<KeyChoice> {
	let dialog = Dialog::builder(parent, crate::i18n::tr("Username Key"))
		.with_size(440, 320)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);
	let panel = Panel::builder(&dialog).build();
	theme::style_content(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let key_label = StaticText::builder(&panel).with_label(crate::i18n::tr("Username key")).build();
	theme::style_muted_label(&key_label);
	sizer.add(&key_label, 0, SizerFlag::Left | SizerFlag::Top, 12);
	// Multi-line read-only keeps the field in the Tab order for screen readers.
	let key_field = TextCtrl::builder(&panel)
		.with_style(dialog_look::field_style(
			TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::NoVScroll | TextCtrlStyle::DontWrap,
		))
		.build();
	key_field.set_name(crate::i18n::tr("Username key"));
	key_field.set_min_size(Size::new(-1, 30));
	let suggested = Rc::new(RefCell::new(if current.is_empty() { suggest_key() } else { current.to_string() }));
	key_field.set_value(&spaced(&suggested.borrow()));
	dialog_look::add_field(&sizer, &key_field, Field::Line, 0);

	let suggest_btn = Button::builder(&panel).with_label(crate::i18n::tr("Suggest a Different Key")).build();
	dialog_look::pill_button(&suggest_btn, false, theme::Palette::CONTENT_BG());
	sizer.add(&suggest_btn, 0, SizerFlag::Left | SizerFlag::Top, 10);

	let note_text = if username.is_empty() {
		crate::i18n::tr("This key is meant to be shared along with your username.").to_string()
	} else {
		format!(
			"{} {}",
			crate::i18n::tr("This key is meant to be shared along with your username."),
			crate::i18n::tr_fmt("People can find you with @{}:<key>.", &[&username])
		)
	};
	let note = StaticText::builder(&panel).with_label(&note_text).build();
	theme::style_muted_label(&note);
	note.wrap(400);
	sizer.add(&note, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);

	let save_btn = Button::builder(&panel).with_id(ID_OK).with_label(crate::i18n::tr("Save Key")).build();
	dialog_look::pill_button(&save_btn, true, theme::Palette::CONTENT_BG());
	let remove_btn = Button::builder(&panel).with_label(crate::i18n::tr("Remove Key")).build();
	dialog_look::pill_button(&remove_btn, false, theme::Palette::CONTENT_BG());
	let cancel_btn = Button::builder(&panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Cancel")).build();
	dialog_look::pill_button(&cancel_btn, false, theme::Palette::CONTENT_BG());
	dialog_look::button_row(&sizer, &[&save_btn, &remove_btn, &cancel_btn]);
	remove_btn.show(!current.is_empty());
	panel.set_sizer(sizer, true);
	dialog_look::paint_fields(&panel, &[(key_field, Field::Line)]);
	let outer = BoxSizer::builder(Orientation::Vertical).build();
	outer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(outer, true);
	dialog.center();

	let current_key = current.to_string();
	let save_enabled = move |key: &str| key != current_key;
	save_btn.enable(save_enabled(&suggested.borrow()));

	let suggested_reroll = suggested.clone();
	let save_reroll = save_btn;
	let save_enabled_reroll = save_enabled.clone();
	suggest_btn.on_click(move |_| {
		let key = suggest_key();
		key_field.set_value(&spaced(&key));
		save_reroll.enable(save_enabled_reroll(&key));
		*suggested_reroll.borrow_mut() = key;
		key_field.set_focus();
	});
	let removing = Rc::new(Cell::new(false));
	let removing_click = removing.clone();
	remove_btn.on_click(move |_| {
		removing_click.set(true);
		dialog.end_modal(ID_OK);
	});
	save_btn.on_click(move |_| dialog.end_modal(ID_OK));
	cancel_btn.on_click(move |_| dialog.end_modal(ID_CANCEL));
	crate::ui::keys::escape_cancels_anywhere(dialog);

	key_field.set_focus();
	let result = dialog.show_modal();
	let key = suggested.borrow().clone();
	dialog.destroy();
	if result != ID_OK {
		return None;
	}
	if removing.get() { Some(KeyChoice::Remove) } else { Some(KeyChoice::Save(key)) }
}

/// A key spelled out a character at a time, as WA Web shows it, so a screen
/// reader reads each digit.
fn spaced(key: &str) -> String {
	key.chars().map(String::from).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn suggested_keys_are_four_digits() {
		for _ in 0..20 {
			let key = suggest_key();
			assert_eq!(key.len(), 4);
			assert!(key.chars().all(|c| c.is_ascii_digit()));
		}
	}

	#[test]
	fn keys_are_spelled_out() {
		assert_eq!(spaced("1234"), "1 2 3 4");
	}
}
