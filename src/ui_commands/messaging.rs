use std::{cell::RefCell, rc::Rc};

use wxdragon::prelude::*;

use crate::{
	AppState,
	ui::{
		chat_ui::{clear_pending_reply, clear_unread_divider_for_open_chat},
		window::WindowParts,
	},
};

/// Alt+Shift+1 to Alt+Shift+0: says the `n`th newest message of the open chat
/// (1 is the newest) without moving the cursor. The same key again within a
/// moment opens that message in the View Message Text window.
pub(crate) fn read_recent_message(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, n: usize) {
	const AGAIN_WITHIN: std::time::Duration = std::time::Duration::from_millis(600);
	let announcer = parts.conversations_parts.messages_announcer;
	let mut s = state.borrow_mut();
	if s.selected_chat.is_none() || !parts.conversations_parts.conversation_panel.is_shown() {
		crate::platform::announce::announce(announcer, crate::i18n::tr("No chat is open."));
		return;
	}
	if s.newer_unloaded > 0 {
		crate::platform::announce::announce(
			announcer,
			crate::i18n::tr("The newest messages aren't loaded. Press End in the message list first."),
		);
		return;
	}
	let row = s
		.display_items
		.iter()
		.enumerate()
		.rev()
		.filter(|(_, item)| match item {
			whatsnap::DisplayItem::Single(m) => !m.is_date_divider && !m.is_unread_divider,
			whatsnap::DisplayItem::Album { .. } => true,
		})
		.nth(n - 1)
		.map(|(i, _)| i as u32);
	let Some(row) = row else {
		crate::platform::announce::announce(announcer, crate::i18n::tr("No message there."));
		return;
	};
	let again = s.last_recent_read.is_some_and(|(last, at)| last == n && at.elapsed() < AGAIN_WITHIN);
	if again {
		s.last_recent_read = None;
		drop(s);
		crate::ui::window::show_message_text_at(&parts.frame, row, state);
		return;
	}
	s.last_recent_read = Some((n, std::time::Instant::now()));
	drop(s);
	if let Some(text) = parts.conversations_parts.messages_list.get_string(row) {
		crate::platform::announce::announce(announcer, &text);
	}
}

pub(crate) fn send_message(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, text: String) {
	if crate::ui_commands::blocking::stop_if_cant_send(state, parts) {
		return;
	}
	let _slow = crate::backend::events::SlowUiLog::new("sending a message");
	let mut s = state.borrow_mut();
	if let Some(ref jid) = s.selected_chat.clone() {
		clear_unread_divider_for_open_chat(&mut s, parts, jid);

		if !s.messages_at_latest && !s.settings.keep_list_position {
			let reload = serde_json::json!({
				"action": "get_messages",
				"data": { "jid": jid, "limit": crate::MESSAGE_PAGE_SIZE, "offset": 0 }
			});
			let _ = s.ws_tx.send(reload.to_string());
		}

		let reply_id = s.pending_reply_id.take().unwrap_or_default();
		let reply_sender = s.pending_reply_sender.take().unwrap_or_default();
		s.pending_reply_preview = None;

		let mentions = crate::ui_commands::mentions::mentions_payload(&s, &text);
		let payload = serde_json::json!({
			"action": "send",
			"data": {
				"to": jid,
				"text": text,
				"reply_to_id": reply_id,
				"reply_to_sender": reply_sender,
				"mentions": mentions,
				"no_link_preview": crate::ui_commands::compose_link_preview::removed_for(&text)
			}
		});
		let _ = s.ws_tx.send(payload.to_string());
		s.draft_messages.remove(jid);
		s.draft_mentions.remove(jid);
		s.composer_mentions.clear();
		crate::ui_commands::mentions::close(&mut s, &parts.conversations_parts);
		parts.conversations_parts.message_field.set_value("");
		crate::ui::chat_ui::update_composer_buttons(&s, &parts.conversations_parts);
	}
	// Like WA Web's typing placeholder: a bot (Meta AI, Muse) is shown typing
	// from the moment it's asked until its reply is finished.
	let bot = s.selected_chat.clone().filter(|jid| jid.ends_with("@bot"));
	drop(s);
	if let Some(jid) = bot {
		crate::backend::events::show_bot_typing(&jid, state, parts);
	}
}

pub(crate) fn cancel_edit(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	let mut s = state.borrow_mut();
	let was_editing = s.editing_message_id.take().is_some();
	s.editing_message_original_text = None;
	s.composer_mentions.clear();
	crate::ui::chat_ui::update_composer_buttons(&s, &parts.conversations_parts);
	drop(s);
	end_edit_mode(parts);
	if was_editing {
		crate::platform::announce::announce(
			parts.conversations_parts.messages_announcer,
			crate::i18n::tr("Editing cancelled."),
		);
	}
}

pub(crate) fn begin_edit_message(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	message_id: String,
	text: String,
) {
	if stop_edit_if_cant_send(state, parts) {
		return;
	}
	let mut s = state.borrow_mut();
	s.editing_message_id = Some(message_id);
	s.editing_message_original_text = Some(text.clone());
	s.composer_mentions.clear();
	let field = &parts.conversations_parts.message_field;
	field.set_value(&text);
	let end = text.chars().count() as i64;
	field.set_selection(end, end);
	crate::ui::chat_ui::update_composer_buttons(&s, &parts.conversations_parts);
	drop(s);
	field.set_focus();
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		crate::i18n::tr("Editing message. Press Enter to save, Escape to cancel."),
	);
}

fn end_edit_mode(parts: &Rc<WindowParts>) {
	parts.conversations_parts.message_field.set_value("");
	parts.conversations_parts.message_field.set_focus();
}

fn stop_edit_if_cant_send(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) -> bool {
	let reason = {
		let s = state.borrow();
		s.selected_chat.as_deref().and_then(|jid| crate::ui::chat_ui::group_send_block_reason(&s, jid))
	};
	if let Some(reason) = reason {
		crate::platform::announce::announce(parts.conversations_parts.messages_announcer, reason);
		return true;
	}
	false
}

pub(crate) fn remove_quote(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	clear_pending_reply(&mut state.borrow_mut(), parts);
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		crate::i18n::tr("Quoted message removed."),
	);
	parts.conversations_parts.message_field.set_focus();
}

pub(crate) fn send_typing(
	state: &Rc<RefCell<AppState>>,
	_parts: &Rc<WindowParts>,
	jid: String,
	typing_state: String,
	media: String,
) {
	let mut s = state.borrow_mut();
	let Some(target) = (if jid.is_empty() { s.selected_chat.clone() } else { Some(jid) }) else {
		return;
	};
	if typing_state == "composing" {
		mark_composing(&mut s, &target, &media);
	} else {
		mark_paused(&mut s, &target);
	}
}

/// WA Web never sends chatstates to newsletters, bots or broadcast lists.
fn chatstate_allowed(jid: &str) -> bool {
	!(jid.ends_with("@newsletter")
		|| jid.ends_with("@broadcast")
		|| jid.ends_with("@bot")
		|| jid == crate::types::META_AI_JID)
}

pub(crate) fn mark_composing(s: &mut AppState, jid: &str, media: &str) {
	if !chatstate_allowed(jid) {
		return;
	}
	let now = std::time::Instant::now();
	match s.composing.as_mut() {
		Some(c) if c.jid == jid && c.media == media => c.last_key = now,
		_ => {
			if let Some(old) = s.composing.as_ref().map(|c| c.jid.clone())
				&& old != jid
			{
				send_chatstate(s, &old, "paused", "");
			}
			send_chatstate(s, jid, "composing", media);
			s.composing = Some(crate::ComposingState {
				jid: jid.to_string(),
				media: media.to_string(),
				last_sent: now,
				last_key: now,
			});
		}
	}
}

pub(crate) fn mark_paused(s: &mut AppState, jid: &str) {
	if s.composing.as_ref().is_some_and(|c| c.jid == jid) {
		send_chatstate(s, jid, "paused", "");
	}
}

pub(crate) fn send_chatstate(s: &mut AppState, jid: &str, typing_state: &str, media: &str) {
	if typing_state == "paused" {
		s.composing = None;
	}
	let payload = serde_json::json!({
		"action": "send_typing",
		"data": { "jid": jid, "state": typing_state, "media": media }
	});
	let _ = s.ws_tx.send(payload.to_string());
}

pub(crate) fn chatstate_tick(s: &mut AppState) {
	let Some((jid, media, last_sent, last_key)) =
		s.composing.as_ref().map(|c| (c.jid.clone(), c.media.clone(), c.last_sent, c.last_key))
	else {
		return;
	};
	if media.is_empty() && last_key.elapsed() >= crate::CHATSTATE_PAUSE_AFTER {
		send_chatstate(s, &jid, "paused", "");
		return;
	}
	if last_sent.elapsed() >= crate::CHATSTATE_RESEND_EVERY && s.contact_online.get(&jid) != Some(&false) {
		send_chatstate(s, &jid, "composing", &media);
		if let Some(c) = s.composing.as_mut() {
			c.last_sent = std::time::Instant::now();
		}
	}
}

pub(crate) fn contact_came_online(s: &mut AppState, jid: &str) {
	let resend = s.composing.as_ref().filter(|c| c.jid == jid).map(|c| c.media.clone());
	if let Some(media) = resend {
		send_chatstate(s, jid, "composing", &media);
		if let Some(c) = s.composing.as_mut() {
			c.last_sent = std::time::Instant::now();
		}
	}
}

pub(crate) fn forward_message(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	message_id: String,
	to_jids: Vec<String>,
) {
	if to_jids.is_empty() {
		return;
	}
	if state.borrow().is_any_locked(&to_jids) && !state.borrow().chats_unlocked {
		state.borrow_mut().pending_forward = Some((vec![message_id], to_jids));
		crate::ui_commands::chat_list::prompt_locked_chats(state, parts);
		return;
	}
	execute_forward(state, parts, vec![message_id], to_jids);
}

pub(crate) fn execute_forward(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	message_ids: Vec<String>,
	to_jids: Vec<String>,
) {
	if message_ids.is_empty() || to_jids.is_empty() {
		return;
	}
	let payload = serde_json::json!({
		"action": "forward_message",
		"data": {
			"message_ids": message_ids,
			"to_jids": to_jids
		}
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
	let names: Vec<String> = {
		let s = state.borrow();
		to_jids.iter().map(|jid| s.contacts.get(jid).cloned().unwrap_or_else(|| jid.clone())).collect()
	};
	let names_joined = names.join(", ");
	let count = message_ids.len();
	let spoken = if count == 1 {
		crate::i18n::tr_fmt("Message forwarded to {}.", &[&names_joined])
	} else {
		let messages = format!("{count} {}", crate::i18n::tr_str("messages"));
		crate::i18n::tr_fmt("{} forwarded to {}.", &[&messages, &names_joined])
	};
	crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &spoken);
	open_forward_destination(state, parts, &to_jids);
}

pub(crate) fn open_forward_destination(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, to_jids: &[String]) {
	// Like WhatsApp Web: once the forward is sent, open the first chat picked.
	// A locked chat goes through the normal chat lock prompt.
	let Some(jid) = to_jids.first() else { return };
	if state.borrow().selected_chat.as_deref() == Some(jid.as_str()) {
		return;
	}
	crate::ui::chat_ui::open_chat_for_jid(jid, state, parts);
}

pub(crate) fn edit_message(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	message_id: String,
	new_text: String,
) {
	let new_text = new_text.trim().to_string();
	let mut s = state.borrow_mut();
	let original = s.editing_message_original_text.take();
	s.editing_message_id = None;
	let jid = s.selected_chat.clone();
	let mentions = crate::ui_commands::mentions::mentions_payload(&s, &new_text);
	s.composer_mentions.clear();
	drop(s);

	let announcement = if new_text.is_empty() {
		crate::i18n::tr("Editing cancelled - message can't be empty.")
	} else if original.as_deref() == Some(new_text.as_str()) {
		crate::i18n::tr("Editing cancelled - no changes made.")
	} else {
		if let Some(jid) = jid {
			let payload = serde_json::json!({
				"action": "edit_message",
				"data": {
					"jid": jid,
					"message_id": message_id,
					"new_text": new_text,
					"mentions": mentions
				}
			});
			let _ = state.borrow().ws_tx.send(payload.to_string());
		}
		crate::i18n::tr("Message edited.")
	};
	end_edit_mode(parts);
	crate::platform::announce::announce(parts.conversations_parts.messages_announcer, announcement);
}

pub(crate) fn delete_message(
	state: &Rc<RefCell<AppState>>,
	_parts: &Rc<WindowParts>,
	message_id: String,
	sender_jid: String,
	for_everyone: bool,
) {
	let jid = state.borrow().selected_chat.clone();
	if let Some(jid) = jid {
		let payload = serde_json::json!({
			"action": "delete_message",
			"data": {
				"jid": jid,
				"message_id": message_id,
				"sender_jid": sender_jid,
				"for_everyone": for_everyone
			}
		});
		let _ = state.borrow().ws_tx.send(payload.to_string());
	}
}

pub(crate) fn star_message(
	state: &Rc<RefCell<AppState>>,
	_parts: &Rc<WindowParts>,
	message_id: String,
	sender_jid: String,
	from_me: bool,
	starred: bool,
) {
	let jid = state.borrow().selected_chat.clone();
	if let Some(jid) = jid {
		let payload = serde_json::json!({
			"action": "star_message",
			"data": {
				"jid": jid,
				"message_id": message_id,
				"sender_jid": sender_jid,
				"from_me": from_me,
				"starred": starred
			}
		});
		let _ = state.borrow().ws_tx.send(payload.to_string());
	}
}

pub(crate) fn export_chat(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, jid: String, dest_path: String) {
	let payload = serde_json::json!({
		"action": "export_chat",
		"data": { "jid": jid, "dest_path": dest_path }
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		crate::i18n::tr("Exporting chat, this may take a while for chats with a lot of media..."),
	);
}

pub(crate) fn export_chat_text(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, jid: String, dest_path: String) {
	let payload = serde_json::json!({
		"action": "export_chat_text",
		"data": { "jid": jid, "dest_path": dest_path }
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		crate::i18n::tr("Exporting chat text..."),
	);
}

pub(crate) fn post_status(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, text: String) {
	let payload = serde_json::json!({
		"action": "post_status",
		"data": { "text": text }
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		crate::i18n::tr("Posting status update..."),
	);
}

pub(crate) fn post_custom_status(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	text: String,
	background: u32,
	text_color: u32,
	font: i32,
) {
	let payload = serde_json::json!({
		"action": "post_status",
		"data": {
			"text": text,
			"background_argb": background,
			"text_argb": text_color,
			"font": font,
		}
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		crate::i18n::tr("Posting status update..."),
	);
}

pub(crate) fn open_status_composer(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	crate::ui::dialogs::status_composer::show_status_composer_choice(&parts.frame, state, parts);
}

pub(crate) fn post_media_status(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	crate::ui::dialogs::status_composer::show_media_status_composer(&parts.frame, state, parts);
}

pub(crate) fn get_message_info(state: &Rc<RefCell<AppState>>, _parts: &Rc<WindowParts>, message_id: String) {
	let payload = serde_json::json!({
		"action": "get_message_info",
		"data": { "id": message_id }
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
}

pub(crate) fn retry_message(state: &Rc<RefCell<AppState>>, _parts: &Rc<WindowParts>, message_id: String) {
	let payload = serde_json::json!({
		"action": "retry_message",
		"data": { "message_id": message_id }
	});
	let _ = state.borrow().ws_tx.send(payload.to_string());
}

pub(crate) fn retry_selected_message(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	let s = state.borrow();
	let failed: Vec<String> = parts
		.conversations_parts
		.messages_list
		.get_selection()
		.and_then(|idx| s.display_items.get(idx as usize))
		.map(|item| match item {
			whatsnap::DisplayItem::Single(m) => std::slice::from_ref(m),
			whatsnap::DisplayItem::Album { messages, .. } => messages.as_slice(),
		})
		.unwrap_or_default()
		.iter()
		.filter(|m| m.from_me && !m.is_date_divider && m.status == "failed")
		.map(|m| m.id.clone())
		.collect();
	for message_id in &failed {
		let payload = serde_json::json!({
			"action": "retry_message",
			"data": { "message_id": message_id }
		});
		let _ = s.ws_tx.send(payload.to_string());
	}
	if !failed.is_empty() {
		crate::platform::announce::announce(
			parts.conversations_parts.messages_announcer,
			crate::i18n::tr("Retrying send..."),
		);
	}
}

pub(crate) fn cancel_selected_upload(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	// The borrow must end before the modal dialog: its event loop can run
	// handlers that borrow the state themselves.
	let (jid, uploading): (String, Vec<String>) = {
		let s = state.borrow();
		let Some(jid) = s.selected_chat.clone() else { return };
		let uploading = parts
			.conversations_parts
			.messages_list
			.get_selection()
			.and_then(|idx| s.display_items.get(idx as usize))
			.map(|item| match item {
				whatsnap::DisplayItem::Single(m) => std::slice::from_ref(m),
				whatsnap::DisplayItem::Album { messages, .. } => messages.as_slice(),
			})
			.unwrap_or_default()
			.iter()
			.filter(|m| m.from_me && !m.is_date_divider && m.status == "uploading")
			.map(|m| m.id.clone())
			.collect();
		(jid, uploading)
	};
	if uploading.is_empty() {
		return;
	}
	let confirm = MessageDialog::builder(
		&parts.frame,
		crate::i18n::tr("Cancel this upload? The message will be removed from the chat."),
		crate::i18n::tr("Cancel upload"),
	)
	.with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
	.build();
	if confirm.show_modal() != ID_YES {
		return;
	}
	let s = state.borrow();
	for message_id in &uploading {
		let payload = serde_json::json!({
			"action": "cancel_upload",
			"data": { "jid": jid, "message_id": message_id }
		});
		let _ = s.ws_tx.send(payload.to_string());
	}
}

pub(crate) fn request_message_resend(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, message_id: String) {
	let s = state.borrow();
	if let Some(jid) = s.selected_chat.clone() {
		let payload = serde_json::json!({
			"action": "request_message_resend",
			"data": { "jid": jid, "message_id": message_id }
		});
		let _ = s.ws_tx.send(payload.to_string());
		crate::platform::announce::announce(
			parts.conversations_parts.messages_announcer,
			crate::i18n::tr("Requested this message from your phone"),
		);
	}
}

pub(crate) fn react_to_message(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	message_id: String,
	sender_jid: String,
	emoji: String,
) {
	let mut s = state.borrow_mut();
	let Some(jid) = s.selected_chat.clone() else { return };
	if !emoji.is_empty() {
		s.settings.record_recent_reaction(&emoji);
		s.settings.save();
	}
	let said = if emoji.is_empty() {
		crate::i18n::tr("Reaction removed.").to_string()
	} else {
		crate::i18n::tr_fmt("Reacted with {}.", &[&emoji])
	};
	crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &said);
	let payload = serde_json::json!({
		"action": "react_message",
		"data": {
			"jid": jid,
			"message_id": message_id,
			"sender_jid": sender_jid,
			"emoji": emoji
		}
	});
	let _ = s.ws_tx.send(payload.to_string());
}

pub(crate) fn open_reactions_panel(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	filter_emoji: Option<String>,
	open_viewer: bool,
) {
	let Some(idx) = parts.conversations_parts.messages_list.get_selection() else { return };
	let (is_channel, target, reactions, presets, recents) = {
		let s = state.borrow();
		let is_channel = s.selected_chat.as_ref().is_some_and(|j| j.ends_with("@newsletter"));
		let item = s.display_items.get(idx as usize);
		let target = item.and_then(|it| it.react_target());
		let reactions = if is_channel { Vec::new() } else { item.map(|it| it.all_reactions()).unwrap_or_default() };
		(is_channel, target, reactions, s.settings.reaction_presets_10(), s.settings.recent_reaction_emojis.clone())
	};
	if target.is_none() && reactions.is_empty() {
		return;
	}
	let (message_id, sender_jid, current_mine, can_react) = match target {
		Some((id, sender, mine)) => (id, sender, mine, true),
		None => (String::new(), String::new(), None, false),
	};
	let state_apply = state.clone();
	let parts_apply = parts.clone();
	crate::ui::dialogs::reactions::show_reaction_panel(
		&parts.frame,
		&presets,
		&recents,
		reactions,
		filter_emoji.as_deref(),
		open_viewer,
		can_react,
		is_channel,
		current_mine.as_deref(),
		move |emoji| {
			if can_react {
				react_to_message(&state_apply, &parts_apply, message_id.clone(), sender_jid.clone(), emoji);
			}
		},
	);
	if crate::ui::window::enter_key_held() {
		crate::platform::tray::enter_release_guard().set(true);
	}
}

/// WA Web's canPrivateReply: someone else's message in a group, not deleted,
/// not a system line or one we couldn't decrypt. In a community's
/// announcement group it also hides the sender's number from non-contacts
/// (shouldMaskPhoneNumberForChat), unless we're a community admin.
pub(crate) fn can_reply_privately(s: &AppState, chat_jid: &str, m: &whatsnap::ChatMessage) -> bool {
	if !chat_jid.ends_with("@g.us")
		|| m.from_me
		|| m.is_date_divider
		|| m.is_deleted
		|| m.is_system()
		|| m.is_unreadable()
		|| m.sender_jid.is_empty()
		|| m.sender_jid == crate::types::META_AI_JID
	{
		return false;
	}
	if s.announcement_jids.contains(chat_jid) {
		let community_admin = s.chat_parents.get(chat_jid).is_some_and(|parent| s.admin_group_jids.contains(parent));
		let saved = s.all_contacts.iter().any(|c| c.jid == m.sender_jid && !c.name.is_empty());
		if !community_admin && !saved {
			return false;
		}
	}
	true
}

/// "Reply privately", like WA Web's privateReplyToMsg: opens a chat with the
/// group message's sender and starts a reply quoting it there. The backend
/// marks the quote as coming from the group (ContextInfo.remoteJid).
pub(crate) fn reply_privately(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, message_id: String) {
	let (sender_jid, sender, preview) = {
		let s = state.borrow();
		let Some(chat) = s.selected_chat.clone() else { return };
		let msg = s.display_items.iter().find_map(|item| match item {
			whatsnap::DisplayItem::Single(m) if m.id == message_id => Some(m.clone()),
			whatsnap::DisplayItem::Album { messages, .. } => messages.iter().find(|m| m.id == message_id).cloned(),
			_ => None,
		});
		let Some(msg) = msg.filter(|m| can_reply_privately(&s, &chat, m)) else { return };
		let sender = if !msg.sender_name.is_empty() && msg.sender_name != msg.sender_jid {
			msg.sender_name.clone()
		} else {
			s.contacts
				.get(&msg.sender_jid)
				.cloned()
				.unwrap_or_else(|| crate::ui::contact_picker::display_name_for_jid(&msg.sender_jid))
		};
		let preview = if msg.is_audio || msg.text.starts_with("[Voice Message]") {
			crate::i18n::tr("Voice message").to_string()
		} else if msg.text.is_empty() {
			crate::i18n::tr("Media").to_string()
		} else {
			crate::ui::chat_ui::reply_snippet(&msg.text)
		};
		(msg.sender_jid.clone(), sender, preview)
	};
	crate::ui::chat_ui::open_chat_for_jid(&sender_jid, state, parts);
	let mut s = state.borrow_mut();
	// A locked chat asks for its code first and opens nothing yet.
	if s.selected_chat.as_deref() != Some(sender_jid.as_str()) {
		return;
	}
	s.pending_reply_id = Some(message_id);
	s.pending_reply_sender = Some(sender_jid);
	s.pending_reply_preview = Some(crate::i18n::tr_fmt("Replying to {}: {}", &[&sender, &preview]));
	crate::ui::chat_ui::update_composer_buttons(&s, &parts.conversations_parts);
	drop(s);
	crate::platform::announce::announce(
		parts.conversations_parts.messages_announcer,
		&crate::i18n::tr_fmt("Replying privately to {}: {}. Type your reply and press Enter.", &[&sender, &preview]),
	);
	if parts.conversations_parts.message_field.is_shown() {
		parts.conversations_parts.message_field.set_focus();
	}
}

/// Asks the backend which chat a reply's quoted message is in (see
/// `apply_quoted_location`).
pub(crate) fn go_to_quoted_message(state: &Rc<RefCell<AppState>>, reply_id: String, quoted_id: String) {
	let s = state.borrow();
	let Some(chat) = s.selected_chat.clone() else { return };
	let payload = serde_json::json!({
		"action": "locate_quoted",
		"data": { "replyId": reply_id, "quotedId": quoted_id, "jid": chat }
	});
	let _ = s.ws_tx.send(payload.to_string());
}

/// Like WA Web's quote click: a quote from this chat is found further back
/// in it; one from another chat (a private reply to a group message) opens
/// that chat at the quoted message.
pub(crate) fn apply_quoted_location(
	state: &Rc<RefCell<AppState>>,
	parts: &Rc<WindowParts>,
	from: &str,
	chat: &str,
	quoted_id: String,
) {
	{
		let s = state.borrow();
		// The user moved on before the answer came.
		if s.selected_chat.as_deref() != Some(from) {
			return;
		}
	}
	if chat.is_empty() || chat == from || chat == "status@broadcast" {
		crate::ui_commands::chat_list::jump_to_search_result(state, parts, quoted_id, String::new());
		return;
	}
	if !state.borrow().chats.iter().any(|j| j == chat) {
		crate::platform::announce::announce(
			parts.conversations_parts.messages_announcer,
			crate::i18n::tr("Couldn't find message"),
		);
		return;
	}
	state.borrow_mut().search_target_id = Some(quoted_id);
	crate::ui::chat_ui::open_chat_for_jid(chat, state, parts);
}

pub(crate) fn quick_react_slot(state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>, slot: usize) {
	let Some(idx) = parts.conversations_parts.messages_list.get_selection() else { return };
	let (has_chat, target, slot_emoji) = {
		let s = state.borrow();
		let target = s.display_items.get(idx as usize).and_then(|item| item.react_target());
		(s.selected_chat.is_some(), target, s.settings.reaction_slot(slot))
	};
	if !has_chat {
		return;
	}
	let Some((message_id, sender_jid, current_mine)) = target else {
		crate::platform::announce::announce(
			parts.conversations_parts.messages_announcer,
			crate::i18n::tr("Can't react to this message."),
		);
		return;
	};
	let Some(emoji) = slot_emoji else {
		let key = if slot == 9 { "0".to_string() } else { (slot + 1).to_string() };
		crate::platform::announce::announce(
			parts.conversations_parts.messages_announcer,
			&crate::i18n::tr_fmt("Ctrl+{} has no quick reaction.", &[&key]),
		);
		return;
	};
	let next = if current_mine.as_deref() == Some(emoji.as_str()) { String::new() } else { emoji };
	react_to_message(state, parts, message_id, sender_jid, next);
}
