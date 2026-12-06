use std::{cell::RefCell, rc::Rc};

use wxdragon::prelude::*;

use crate::{
	AppState,
	types::UiCommand,
	ui::{message_display::update_loaded_message, window::WindowParts},
};

const PIN: i32 = 3401;
const UNPIN: i32 = 3402;
const KEEP: i32 = 3403;
const UNKEEP: i32 = 3404;
const STICKER_FAVORITE: i32 = 3405;
const VIEW_CONTACT: i32 = 3406;
const MESSAGE_CONTACT: i32 = 3407;
const DOWNLOAD_CONTACT: i32 = 3408;
const EDIT_POLL: i32 = 3409;
const PLAY_SOUND: i32 = 3410;

/// WA Web's pin lengths; 0 is "Never" (pinned_messages_infinite_sender_enabled).
const PIN_CHOICES: &[(&str, u32)] =
	&[("24 hours", 86_400), ("7 days", 604_800), ("30 days", 2_592_000), ("Never expires", 0)];

/// The pin lengths WA Web offers this account: Never only with the infinite
/// pins flag, and no 30 days once pinned_messages_remove_30_day_pins is on.
fn pin_durations(early: &crate::types::EarlyFlags) -> Vec<(&'static str, u32)> {
	PIN_CHOICES
		.iter()
		.copied()
		.filter(|&(_, seconds)| match seconds {
			0 => early.pin_forever,
			2_592_000 => !early.pin_no30_days,
			_ => true,
		})
		.collect()
}

fn send(state: &Rc<RefCell<AppState>>, action: &str, data: serde_json::Value) {
	let payload = serde_json::json!({ "action": action, "data": data });
	let _ = state.borrow().ws_tx.send(payload.to_string());
}

fn announce(parts: &WindowParts, message: &str) {
	crate::platform::announce::announce(parts.conversations_parts.messages_announcer, message);
}

pub(crate) fn append_message_actions(
	menu: &Menu,
	state: &Rc<RefCell<AppState>>,
	item: Option<&whatsnap::DisplayItem>,
) -> Option<whatsnap::ChatMessage> {
	let Some(whatsnap::DisplayItem::Single(m)) = item else { return None };
	if m.is_date_divider || m.is_unread_divider || m.is_system() || m.is_deleted || m.id.is_empty() {
		return None;
	}
	if m.from_me && (m.status == "pending" || m.status == "failed") {
		return None;
	}
	let is_contact = m.text.starts_with("[Contact]");
	if is_contact {
		// The buttons WA Web puts under a contact card.
		menu.append(
			MESSAGE_CONTACT,
			crate::i18n::tr("&Message Contact"),
			crate::i18n::tr("Open a chat with the person in this contact card"),
			ItemKind::Normal,
		);
		menu.append(
			VIEW_CONTACT,
			crate::i18n::tr("&View Contact..."),
			crate::i18n::tr("See the contact card's numbers and details, and save it"),
			ItemKind::Normal,
		);
		menu.append(
			DOWNLOAD_CONTACT,
			crate::i18n::tr("Do&wnload Contact..."),
			crate::i18n::tr("Save the contact card as a .vcf file"),
			ItemKind::Normal,
		);
	}
	let s = state.borrow();
	let jid = s.selected_chat.as_ref()?;
	if jid.ends_with("@newsletter") || jid.ends_with("@broadcast") {
		return is_contact.then(|| (**m).clone());
	}
	let can_pin = !s.admins_only_jids.contains(jid) || s.admin_group_jids.contains(jid);
	if m.pinned {
		menu.append(
			UNPIN,
			crate::i18n::tr("Unpi&n"),
			crate::i18n::tr("Unpin this message for everyone in the chat"),
			ItemKind::Normal,
		);
	} else if can_pin {
		menu.append(
			PIN,
			crate::i18n::tr("Pi&n..."),
			crate::i18n::tr("Pin this message at the top of the chat for everyone"),
			ItemKind::Normal,
		);
	}
	if m.kept {
		menu.append(
			UNKEEP,
			crate::i18n::tr("Un&keep"),
			crate::i18n::tr("Let this message disappear like the others"),
			ItemKind::Normal,
		);
	} else if m.expiring {
		menu.append(
			KEEP,
			crate::i18n::tr("&Keep in chat"),
			crate::i18n::tr("Keep this message from disappearing, for everyone"),
			ItemKind::Normal,
		);
	}
	if s.early.poll_edit && m.from_me && m.text.starts_with("[Poll]") {
		let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
		if now - m.timestamp < whatsnap::ChatMessage::EDIT_WINDOW_SECS {
			menu.append(
				EDIT_POLL,
				crate::i18n::tr("Edit poll &question..."),
				crate::i18n::tr("Change this poll's question for everyone"),
				ItemKind::Normal,
			);
		}
	}
	if s.early.sound_stickers
		&& m.text.strip_prefix("[Sticker]").is_some_and(|r| r.trim_start().starts_with(whatsnap::SOUND_STICKER_MARK))
	{
		menu.append(
			PLAY_SOUND,
			crate::i18n::tr("Play &sound"),
			crate::i18n::tr("Play this sound sticker's sound"),
			ItemKind::Normal,
		);
	}
	if m.media_type == "sticker" {
		if m.sticker_favorite {
			menu.append(
				STICKER_FAVORITE,
				crate::i18n::tr("Remove from &favorite stickers"),
				crate::i18n::tr("Take this sticker off your favorites"),
				ItemKind::Normal,
			);
		} else {
			menu.append(
				STICKER_FAVORITE,
				crate::i18n::tr("Add to &favorite stickers"),
				crate::i18n::tr("Keep this sticker in your favorites to send it again"),
				ItemKind::Normal,
			);
		}
	}
	Some((**m).clone())
}

pub(crate) fn handle_message_action(
	id: i32,
	state: &Rc<RefCell<AppState>>,
	frame: &Frame,
	msg: &whatsnap::ChatMessage,
) -> bool {
	let Some(jid) = state.borrow().selected_chat.clone() else { return false };
	let target = serde_json::json!({ "jid": jid, "message_id": msg.id });
	match id {
		PIN => {
			let durations = pin_durations(&state.borrow().early);
			let labels: Vec<&str> = durations.iter().map(|(label, _)| crate::i18n::tr(label)).collect();
			let dialog = SingleChoiceDialog::builder(
				frame,
				crate::i18n::tr("Keep this message pinned for:"),
				crate::i18n::tr("Pin Message"),
				&labels,
			)
			.build();
			dialog.set_selection(1);
			if dialog.show_modal() != wxdragon::id::ID_OK {
				return true;
			}
			let Some(choice) = dialog.get_string_selection() else { return true };
			let Some(&(_, seconds)) = durations.iter().find(|(label, _)| crate::i18n::tr(label) == choice.as_str())
			else {
				return true;
			};
			let mut data = target;
			data["pin"] = true.into();
			data["duration"] = seconds.into();
			data["forever"] = (seconds == 0).into();
			send(state, "pin_message", data);
		}
		UNPIN => {
			let mut data = target;
			data["pin"] = false.into();
			send(state, "pin_message", data);
		}
		KEEP | UNKEEP => {
			let mut data = target;
			data["keep"] = (id == KEEP).into();
			send(state, "keep_message", data);
		}
		PLAY_SOUND => send(state, "play_sound_sticker", serde_json::json!({ "message_id": msg.id })),
		EDIT_POLL => {
			let current = poll_question(&msg.text);
			let dialog = TextEntryDialog::builder(
				frame,
				crate::i18n::tr("New question:"),
				crate::i18n::tr("Edit poll question"),
			)
			.with_default_value(current)
			.build();
			if dialog.show_modal() != wxdragon::id::ID_OK {
				return true;
			}
			let Some(question) = dialog.get_value() else { return true };
			let question = question.trim();
			if question.is_empty() || question == current {
				return true;
			}
			let mut data = target;
			data["question"] = question.into();
			send(state, "edit_poll", data);
		}
		STICKER_FAVORITE => crate::ui_commands::stickers::set_favorite(state, &msg.id, !msg.sticker_favorite),
		VIEW_CONTACT | MESSAGE_CONTACT | DOWNLOAD_CONTACT => {
			let intent = match id {
				VIEW_CONTACT => "view",
				MESSAGE_CONTACT => "message",
				_ => "download",
			};
			crate::ui_commands::contact_cards::request_contact_card(state, msg.id.clone(), intent);
		}
		_ => return false,
	}
	true
}

/// The question of a "[Poll] question" line, without the results that follow it.
fn poll_question(text: &str) -> &str {
	text.strip_prefix("[Poll]").unwrap_or(text).lines().next().unwrap_or("").trim()
}

fn same_chat(a: &str, b: &str) -> bool {
	let base = |jid: &str| match jid.split_once('@') {
		Some((user, server)) => format!("{}@{}", user.split([':', '.']).next().unwrap_or(user), server),
		None => jid.to_string(),
	};
	base(a) == base(b)
}

fn update_open_message(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	data: &serde_json::Value,
	spoken: &str,
	change: impl FnOnce(&mut whatsnap::ChatMessage),
) {
	let text = |key: &str| data.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
	let (jid, message_id) = (text("jid"), text("message_id"));
	let mut s = state.borrow_mut();
	let quiet = s.bulk_quiet_pending.remove(&message_id);
	if !s.selected_chat.as_deref().is_some_and(|sel| same_chat(sel, &jid)) {
		return;
	}
	let is_group = jid.ends_with("@g.us");
	if let Some(row) = update_loaded_message(&mut s, &message_id, change)
		&& let Some(item) = s.display_items.get(row)
	{
		parts.conversations_parts.messages_list.set_string(row as u32, &item.format_display(is_group));
		drop(s);
		if !quiet {
			announce(parts, spoken);
		}
	}
}

pub(crate) fn message_pinned(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, data: &serde_json::Value) {
	let pinned = data.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
	let spoken = if pinned { crate::i18n::tr("Message pinned.") } else { crate::i18n::tr("Message unpinned.") };
	update_open_message(state, parts, data, spoken, |m| m.pinned = pinned);
}

pub(crate) fn message_kept(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, data: &serde_json::Value) {
	let kept = data.get("kept").and_then(|v| v.as_bool()).unwrap_or(false);
	let spoken = if kept { crate::i18n::tr("Message kept.") } else { crate::i18n::tr("Message unkept.") };
	update_open_message(state, parts, data, spoken, |m| m.kept = kept);
}

pub(crate) fn show_pinned_messages(state: &Rc<RefCell<AppState>>) {
	let Some(jid) = state.borrow().selected_chat.clone() else { return };
	send(state, "get_pinned_messages", serde_json::json!({ "jid": jid }));
}

pub(crate) fn pinned_messages(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, data: &serde_json::Value) {
	let jid = data.get("jid").and_then(|v| v.as_str()).unwrap_or("");
	if !state.borrow().selected_chat.as_deref().is_some_and(|sel| same_chat(sel, jid)) {
		return;
	}
	let pins: Vec<(String, String)> = data
		.get("messages")
		.and_then(|m| m.as_array())
		.map(|list| {
			list.iter()
				.map(|p| {
					let field = |key: &str| p.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
					let text = whatsnap::friendly_preview_text(&field("text"));
					(field("id"), format!("{}: {}", field("sender"), text))
				})
				.collect()
		})
		.unwrap_or_default();
	if pins.is_empty() {
		MessageDialog::builder(
			&parts.frame,
			crate::i18n::tr("No messages are pinned in this chat."),
			crate::i18n::tr("Pinned Messages"),
		)
		.with_style(MessageDialogStyle::OK | MessageDialogStyle::IconInformation)
		.build()
		.show_modal();
		return;
	}
	let labels: Vec<&str> = pins.iter().map(|(_, label)| label.as_str()).collect();
	let dialog = SingleChoiceDialog::builder(
		&parts.frame,
		crate::i18n::tr("Go to a pinned message:"),
		crate::i18n::tr("Pinned Messages"),
		&labels,
	)
	.build();
	if dialog.show_modal() != wxdragon::id::ID_OK {
		return;
	}
	let Some((id, _)) = usize::try_from(dialog.get_selection()).ok().and_then(|i| pins.get(i)) else { return };
	let _ = state
		.borrow()
		.ui_tx
		.send(UiCommand::JumpToSearchResult { message_id: id.clone(), message_text: String::new() });
}

pub(crate) fn show_chat_privacy(state: &Rc<RefCell<AppState>>) {
	let Some(jid) = ({
		let s = state.borrow();
		s.info_chat.clone().or_else(|| s.selected_chat.clone())
	}) else {
		return;
	};
	if jid.ends_with("@newsletter") || jid.ends_with("@broadcast") {
		return;
	}
	send(state, "get_chat_privacy", serde_json::json!({ "jid": jid }));
}

pub(crate) fn chat_privacy(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, data: &serde_json::Value) {
	let jid = data.get("jid").and_then(|v| v.as_str()).unwrap_or("").to_string();
	let asked = {
		let s = state.borrow();
		[&s.info_chat, &s.selected_chat].into_iter().flatten().any(|chat| same_chat(chat, &jid))
	};
	if !asked {
		return;
	}
	if crate::ui::chat_overview::privacy_answer(
		state,
		parts,
		data.get("restricted").and_then(|v| v.as_bool()).unwrap_or(false),
	) {
		return;
	}
	let info = &parts.conversation_data_dialog.dialog;
	let parent: &dyn WxWidget = if info.is_shown() { info } else { &parts.frame };
	if data.get("restricted").and_then(|v| v.as_bool()).unwrap_or(false) {
		MessageDialog::builder(
			parent,
			crate::i18n::tr(
				"Restricted chat is on in this chat. It keeps the chat on the phone that turned it on: new messages \
				 don't come to linked devices like this one, nobody in the chat can export it or save its media \
				 automatically, and its messages can't be used with AI features. It can only be turned off from a phone.",
			),
			crate::i18n::tr("Restricted Chat"),
		)
		.with_style(MessageDialogStyle::OK | MessageDialogStyle::IconInformation)
		.build()
		.show_modal();
		return;
	}
	let enabled = data.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
	let (question, action) = if enabled {
		(
			crate::i18n::tr(
				"Advanced chat privacy is on in this chat. When it's on, people in this chat can't export it, media isn't saved to their devices automatically, and messages can't be used with AI features. Turn it off?",
			),
			crate::i18n::tr("Turn off"),
		)
	} else {
		(
			crate::i18n::tr(
				"Advanced chat privacy is off in this chat. When it's on, people in this chat can't export it, media isn't saved to their devices automatically, and messages can't be used with AI features. Turn it on?",
			),
			crate::i18n::tr("Turn on"),
		)
	};
	let dialog = MessageDialog::builder(parent, question, crate::i18n::tr("Advanced Chat Privacy"))
		.with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
		.build();
	dialog.set_yes_no_labels(action, crate::i18n::tr("Cancel"));
	if dialog.show_modal() == ID_YES {
		send(state, "set_chat_privacy", serde_json::json!({ "jid": jid, "enabled": !enabled }));
	}
}
