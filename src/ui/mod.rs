pub mod avatars;
pub mod call_window;
pub mod chat_overview;
pub mod chat_rows;
pub mod chat_ui;
pub mod contact_picker;
pub mod conversation_data;
pub mod conversations;
pub mod dialog_look;
pub mod dialogs;
pub mod emoji_panel;
pub mod emoji_replace;
pub mod gdi;
pub mod group_data;
pub mod keys;
pub mod media_player;
pub mod message_art;
pub mod message_display;
pub mod message_list;
pub mod owner_draw;
pub mod sound_picker;
pub mod spell_check;
pub mod status_viewer;
pub mod theme;
pub mod thumbnails;
pub mod user_manual;
pub mod video_player;
pub mod wake;

pub mod window;

struct WxStdCatalogLoader;

impl wxdragon::translations::TranslationsLoader for WxStdCatalogLoader {
	fn load_catalog(&self, domain: &str, lang: &str) -> Option<std::borrow::Cow<'_, [u8]>> {
		if domain == "wxstd" || domain.starts_with("wxstd-") {
			crate::i18n::wxstd_catalog(lang).map(std::borrow::Cow::Borrowed)
		} else {
			None
		}
	}

	fn available_translations(&self, domain: &str) -> Vec<String> {
		if domain == "wxstd" || domain.starts_with("wxstd-") {
			crate::i18n::STOCK_DIALOG_LANGUAGES.iter().map(|code| code.to_string()).collect()
		} else {
			Vec::new()
		}
	}
}

pub(crate) fn init_wx_translations() {
	let translations = wxdragon::translations::Translations::new();
	if let Some(code) = crate::i18n::stock_dialog_language() {
		translations.set_loader(WxStdCatalogLoader);
		translations.set_language_str(code);
		let _ = translations.add_std_catalog();
	}
	translations.set_global();
}

/// Shows, modally, one of the dialogs that are built once and reused.
///
/// wxWidgets 3.3 won't show a dialog whose return code isn't 0: it takes
/// that to mean EndModal was called while the dialog was being set up. The
/// code is left over from the last time it closed, so a dialog closed with
/// Escape, Cancel or OK (anything but 0) would never open again. Clearing it
/// first is what wx 3.2 effectively did.
pub(crate) fn show_modal_again(dialog: &wxdragon::prelude::Dialog) -> i32 {
	use wxdragon::prelude::WxWidget;
	dialog.set_return_code(0);
	let hwnd = windows::Win32::Foundation::HWND(dialog.get_handle());
	crate::platform::focus::show_modal_and_refocus(crate::platform::focus::owner_of(hwnd), false, || {
		dialog.show_modal()
	})
}

/// Read-only viewers must leave the call window usable. Unlike a modal
/// dialog, these stay alive after show() returns and are destroyed on close.
/// A read-only text window with an OK button, like Message Info: the text
/// is read line by line with the arrow keys, and Escape closes it.
pub(crate) fn show_text_viewer(parent: &wxdragon::prelude::Frame, title: &str, text: &str) {
	use wxdragon::prelude::*;

	let dlg = Dialog::builder(parent, title).with_style(DialogStyle::DefaultDialogStyle).build();
	let sizer = BoxSizer::builder(Orientation::Vertical).build();
	let txt = TextCtrl::builder(&dlg)
		.with_value(text)
		.with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly | TextCtrlStyle::DontWrap)
		.build();
	sizer.add(&txt, 1, SizerFlag::Expand | SizerFlag::All, 10);
	let ok_btn = Button::builder(&dlg).with_label(crate::i18n::tr("OK")).build();
	sizer.add(&ok_btn, 0, SizerFlag::AlignCentre | SizerFlag::Bottom | SizerFlag::All, 8);
	dlg.set_sizer_and_fit(sizer, true);
	show_modeless_viewer(dlg, ok_btn);
	txt.set_focus();
	txt.set_selection(0, 0);
}

pub(crate) fn show_modeless_viewer(dialog: wxdragon::prelude::Dialog, close_button: wxdragon::prelude::Button) {
	use wxdragon::prelude::*;

	close_button.on_click(move |_| {
		dialog.close(false);
	});
	// Catch Escape before a multiline text control or dialog navigation
	// consumes it. EndModal is only valid for modal dialogs.
	dialog.bind_internal(EventType::CHAR_HOOK, move |event| {
		let event = WindowEventData::new(event);
		if let WindowEventData::Keyboard(ref key) = event
			&& keys::is_escape(key.get_key_code())
		{
			event.skip(false);
			dialog.close(false);
		} else {
			event.skip(true);
		}
	});
	dialog.on_close(move |event| {
		event.skip(false);
		dialog.destroy();
	});
	dialog.show(true);
}
