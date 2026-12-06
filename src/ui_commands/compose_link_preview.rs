//! The link preview shown above the message box while a message with a link
//! is being typed, as in WA Web: fetched by the backend once typing pauses,
//! removable before sending. Screen readers meet it as one button just before
//! the message box: "Link preview: <title>. <description>. Remove".

use std::{cell::RefCell, rc::Rc};

use wxdragon::prelude::*;

use crate::{
	AppState,
	ui::{conversations::ConversationsPanelParts, theme},
};

#[derive(Default)]
struct Preview {
	/// The link the shown preview is for.
	shown: Option<String>,
	/// The link whose preview the user removed; it stays away while that
	/// link is in the box.
	removed: Option<String>,
	title: String,
	description: String,
}

thread_local! {
	static PREVIEW: RefCell<Preview> = RefCell::new(Preview::default());
	static FETCH_TIMER: RefCell<Option<Timer<Panel>>> = const { RefCell::new(None) };
}

/// Typing pauses this long before the backend is asked for a preview.
const FETCH_DELAY_MS: i32 = 700;

fn has_link(text: &str) -> bool {
	let lower = text.to_ascii_lowercase();
	lower.contains("http://") || lower.contains("https://") || lower.contains("www.")
}

/// Wires the remove button and the fetch timer. Called once, at startup.
pub(crate) fn install(state: &Rc<RefCell<AppState>>, cp: ConversationsPanelParts) {
	let timer = Timer::new(&cp.conversation_panel);
	let state_tick = state.clone();
	timer.on_tick(move |_| {
		let text = cp.message_field.get_value();
		if !has_link(&text) {
			return;
		}
		if let Ok(s) = state_tick.try_borrow() {
			let ask = serde_json::json!({ "action": "get_link_preview", "data": { "text": text } });
			let _ = s.ws_tx.send(ask.to_string());
		}
	});
	FETCH_TIMER.with(|t| *t.borrow_mut() = Some(timer));

	cp.link_preview_btn.on_click(move |_| {
		PREVIEW.with_borrow_mut(|p| {
			p.removed = p.shown.take();
		});
		hide(&cp);
		cp.message_field.set_focus();
	});
}

/// Follows what is in the message box: hides the preview once its link is
/// gone, and asks again for one when typing pauses on a link.
pub(crate) fn text_changed(cp: &ConversationsPanelParts) {
	let text = cp.message_field.get_value();
	let keep = PREVIEW.with_borrow_mut(|p| {
		if p.removed.as_ref().is_some_and(|l| !text.contains(l.as_str())) {
			p.removed = None;
		}
		match &p.shown {
			Some(link) if text.contains(link.as_str()) => true,
			Some(_) => {
				p.shown = None;
				false
			}
			None => true,
		}
	});
	if !keep {
		hide(cp);
	}
	FETCH_TIMER.with_borrow(|t| {
		let Some(timer) = t.as_ref() else { return };
		if has_link(&text) {
			timer.start(FETCH_DELAY_MS, true);
		} else {
			timer.stop();
		}
	});
}

/// The backend's preview for `link`, shown unless the box moved on from that
/// link or the user removed its preview.
pub(crate) fn preview_arrived(cp: &ConversationsPanelParts, link: &str, title: &str, description: &str) {
	if link.is_empty() || !cp.message_field.is_shown() || !cp.message_field.get_value().contains(link) {
		return;
	}
	let show = PREVIEW.with_borrow_mut(|p| {
		if p.removed.as_deref() == Some(link) {
			return false;
		}
		p.shown = Some(link.to_string());
		p.title = title.to_string();
		p.description = description.to_string();
		true
	});
	if !show {
		return;
	}
	let mut text = String::new();
	for part in [title.trim(), description.trim()] {
		if part.is_empty() || text.contains(part) {
			continue;
		}
		text.push_str(part);
		if !part.ends_with(['.', '!', '?', '…']) {
			text.push('.');
		}
		text.push(' ');
	}
	let label = crate::i18n::tr_fmt("Link preview: {}Remove", &[&text]);
	if cp.link_preview_btn.get_label() != label {
		cp.link_preview_btn.set_label(&label);
		cp.link_preview_btn.set_tooltip(&label);
	}
	cp.link_preview_panel.refresh(true, None);
	if !cp.link_preview_panel.is_shown() {
		cp.link_preview_panel.show(true);
		cp.conversation_panel.layout();
	}
}

/// Whether the message about to be sent goes without its preview.
pub(crate) fn removed_for(text: &str) -> bool {
	PREVIEW.with_borrow(|p| p.removed.as_ref().is_some_and(|l| text.contains(l.as_str())))
}

fn hide(cp: &ConversationsPanelParts) {
	if cp.link_preview_panel.is_shown() {
		cp.link_preview_panel.show(false);
		cp.conversation_panel.layout();
	}
}

/// Paints the preview card like WA Web's: an accent bar, the title in bold
/// and the description under it. Drawing only; the button carries the text
/// for screen readers.
pub(crate) fn paint_card(panel: &Panel) {
	let panel_c = *panel;
	panel_c.set_min_size(Size::new(-1, panel_c.get_char_height() * 3 + 8));
	panel_c.set_background_style(BackgroundStyle::Paint);
	panel_c.on_paint(move |_| {
		let dc = AutoBufferedPaintDC::new(&panel_c);
		let size = panel_c.get_client_size();
		let bg = if theme::use_custom_colours() { theme::Palette::PANEL_BG() } else { panel_c.get_background_color() };
		dc.set_brush(bg, BrushStyle::Solid);
		dc.set_pen(bg, 1, PenStyle::Solid);
		dc.draw_rectangle(0, 0, size.width, size.height);
		let bar = theme::Palette::ACCENT();
		dc.set_brush(bar, BrushStyle::Solid);
		dc.set_pen(bar, 1, PenStyle::Solid);
		dc.draw_rounded_rectangle(8, 4, 4, (size.height - 8).max(4), 2.0);
		let (title, description) = PREVIEW.with_borrow(|p| (p.title.clone(), p.description.clone()));
		let right = size.width - size.height - 8;
		dc.set_clipping_region(20, 0, (right - 20).max(0), size.height);
		dc.set_background_mode(BackgroundMode::Transparent);
		dc.set_font(&theme::Fonts::body_strong());
		dc.set_text_foreground(theme::Palette::TEXT_PRIMARY());
		let (_, th) = dc.get_text_extent("Ag");
		dc.draw_text(&title, 20, 6);
		dc.set_font(&theme::Fonts::label());
		dc.set_text_foreground(theme::Palette::TEXT_MUTED());
		dc.draw_text(&description, 20, 8 + th);
		dc.destroy_clipping_region();
	});
}
