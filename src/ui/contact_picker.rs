use std::{cell::RefCell, rc::Rc};

use wxdragon::prelude::*;

use crate::{AppState, Contact, ui::window::WindowParts};

pub(crate) fn display_name_for_jid(jid: &str) -> String {
	if jid == crate::types::META_AI_JID {
		return "Meta AI".to_string();
	}
	if jid == crate::types::WHATSAPP_SERVICE_JID {
		return "WhatsApp".to_string();
	}
	let raw_phone = jid.split('@').next().unwrap_or(jid);
	if !raw_phone.is_empty() && raw_phone.chars().all(|c| c.is_ascii_digit()) {
		if let Some(formatted) = whatsnap::phone::format_international(raw_phone) {
			return formatted;
		}
		return format!("+{}", raw_phone);
	}
	jid.to_string()
}

/// Whether `jid` is the signed-in account's own chat - WA Web's "Message
/// yourself" - under its phone number or, through its twin, its LID.
pub(crate) fn is_own_chat(s: &AppState, jid: &str) -> bool {
	let own = crate::ui::owner_draw::own_jid();
	!own.is_empty() && (jid == own || s.jid_twins.get(jid).is_some_and(|twin| *twin == own))
}

/// The name WA Web gives your own chat: "<your name> (You)", with your
/// number when no WhatsApp name is set.
pub(crate) fn own_chat_title(s: &AppState) -> String {
	let name = s.own_push_name.trim();
	let name = if name.is_empty() { display_name_for_jid(&crate::ui::owner_draw::own_jid()) } else { name.to_string() };
	crate::i18n::tr_fmt("{} (You)", &[&name])
}

pub(crate) fn format_phone_digits(raw_phone: &str) -> String {
	if let Some(formatted) = whatsnap::phone::format_international(raw_phone) {
		return formatted;
	}
	format!("+{}", raw_phone)
}

/// WA Web lists saved contacts first, named before unnamed, each by name
/// ignoring case; anything not in the address book follows.
pub(crate) fn contact_sort_key(contact: &Contact) -> (bool, bool, String) {
	let name = contact.name.trim();
	let key = if name.is_empty() { contact.phone.as_str() } else { name };
	(!contact.saved, name.is_empty(), key.to_lowercase())
}

pub(crate) fn contact_picker_label(contact: &Contact) -> String {
	if contact.jid == crate::types::WHATSAPP_SERVICE_JID && contact.name.trim().is_empty() {
		return "WhatsApp".to_string();
	}
	let is_lid = contact.jid.ends_with("@lid");
	let raw_phone = if !contact.phone.is_empty() {
		Some(contact.phone.as_str())
	} else if !is_lid {
		Some(contact.jid.split('@').next().unwrap_or(&contact.jid))
	} else {
		None
	};
	let formatted_phone =
		raw_phone.filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).map(format_phone_digits);
	match (contact.name.trim().is_empty(), formatted_phone) {
		(false, Some(phone)) => format!("{} {}", contact.name.trim(), phone),
		(false, None) => contact.name.trim().to_string(),
		(true, Some(phone)) => phone,
		(true, None) => contact.jid.clone(),
	}
}

/// Rebuilds `messages_select_list` from the current `display_items` while
/// selection mode is active - a no-op otherwise. Called everywhere
/// `messages_list` itself gets a structural rebuild (new message, delete,
/// history load) so the selection list never shows a stale row set while the
/// user is mid-selection. Previously-checked message IDs that no longer
/// exist in the rebuilt rows (e.g. deleted from another device) are dropped
/// rather than left dangling in `selected_message_ids`.
pub(crate) fn refresh_selection_list(s: &mut AppState, parts: &WindowParts) {
	if !s.selection_mode {
		return;
	}
	let list = &parts.conversations_parts.messages_select_list;
	let cursor_id = list
		.get_selection()
		.and_then(|i| s.selection_rows.get(i as usize))
		.or_else(|| {
			let main = parts.conversations_parts.messages_list.get_selection()?;
			s.display_items.get(main as usize)
		})
		.map(|item| item.id().to_string());
	let is_group = s.selected_chat.as_deref().map(|j| j.ends_with("@g.us")).unwrap_or(false);
	s.selection_rows = s
		.display_items
		.iter()
		.filter(|item| match item {
			whatsnap::DisplayItem::Single(m) => !m.is_date_divider && !m.is_unread_divider,
			_ => true,
		})
		.cloned()
		.collect();
	let valid_ids: std::collections::HashSet<String> = s.selection_rows.iter().map(|i| i.id().to_string()).collect();
	s.selected_message_ids.retain(|id| valid_ids.contains(id));

	let rows: Vec<String> = s.selection_rows.iter().map(|item| item.format_display(is_group)).collect();
	list.set_items(&rows.iter().map(String::as_str).collect::<Vec<_>>());
	for (idx, item) in s.selection_rows.iter().enumerate() {
		if s.selected_message_ids.contains(item.id()) {
			list.check(idx as u32, true);
		}
	}
	let cursor = cursor_id.and_then(|id| s.selection_rows.iter().position(|item| item.id() == id));
	if let Some(pos) = cursor.or_else(|| rows.len().checked_sub(1)) {
		list.set_selection(pos as u32, true);
	}
	crate::ui_commands::selection::update_bar(s, &parts.conversations_parts);
}

/// Re-filters `s.all_contacts` by `query` and repaints the New Group dialog's
/// `contacts_listbox` (a wxCheckListBox) with the matches, preserving which
/// jids are already checked. Shared by opening the dialog and by a fresh
/// `contacts` response landing while it's already open - without the latter,
/// the box stays empty for the entire first `get_contacts` round trip, and
/// tabbing focus into an empty wxCheckListBox is what trips the "bad
/// wxCheckListBox index" debug assert in NVDA's accessibility queries.
pub(crate) fn refresh_new_group_contacts_list(query: &str, state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	let q = query.trim().to_lowercase();
	let mut s = state.borrow_mut();
	let mut all_labels = Vec::new();
	let mut all_jids = Vec::new();
	for contact in &s.all_contacts {
		all_labels.push(contact_picker_label(contact));
		all_jids.push(contact.jid.clone());
	}
	let mut filtered_labels = Vec::new();
	let mut filtered_jids = Vec::new();
	for (lbl, jid) in all_labels.iter().zip(all_jids.iter()) {
		if q.is_empty() || lbl.to_lowercase().contains(&q) {
			filtered_labels.push(lbl.clone());
			filtered_jids.push(jid.clone());
		}
	}
	let listbox = &parts.new_group_dialog.contacts_listbox;
	listbox.freeze();
	listbox.clear();
	for lbl in &filtered_labels {
		listbox.append(lbl);
	}
	let gs = &mut s.group_state;
	gs.all_contact_labels = all_labels;
	gs.all_contact_jids = all_jids;
	gs.current_jids = filtered_jids;
	for (idx, jid) in gs.current_jids.iter().enumerate() {
		if gs.checked_jids.contains(jid) {
			listbox.check(idx as u32, true);
		}
	}
	// See the comment on the equivalent reset in window.rs's search handler:
	// clear()+append() leaves the native listbox caret wherever it was
	// before the rebuild, which NVDA can query past the end of a shorter
	// list and trip wx's "bad wxCheckListBox index" assert.
	// wxListBox::SetSelection asserts/crashes if given index 0 on an empty
	// list (only wxNOT_FOUND, which wxdragon's u32 API can't express, is
	// valid there) - so there's nothing to reset when the filter has no
	// matches, only when it has at least one.
	if !gs.current_jids.is_empty() {
		listbox.set_selection(0, true);
	}
	listbox.thaw();
}

pub(crate) fn sync_new_group_contact_labels(state: &Rc<RefCell<AppState>>) {
	let mut s = state.borrow_mut();
	let mut all_labels = Vec::new();
	let mut all_jids = Vec::new();
	for contact in &s.all_contacts {
		all_labels.push(contact_picker_label(contact));
		all_jids.push(contact.jid.clone());
	}
	let gs = &mut s.group_state;
	gs.all_contact_labels = all_labels;
	gs.all_contact_jids = all_jids;
}

pub(crate) fn refresh_add_members_contacts_list(query: &str, state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	let q = query.trim().to_lowercase();
	let mut s = state.borrow_mut();
	let existing_members: std::collections::HashSet<String> = s.group_data_member_jids.iter().cloned().collect();
	let mut all_labels = Vec::new();
	let mut all_jids = Vec::new();
	for contact in &s.all_contacts {
		// WA Web's member picker leaves out bots, Meta AI included.
		if existing_members.contains(&contact.jid) || contact.jid.ends_with("@bot") {
			continue;
		}
		all_labels.push(contact_picker_label(contact));
		all_jids.push(contact.jid.clone());
	}
	let mut filtered_labels = Vec::new();
	let mut filtered_jids = Vec::new();
	for (lbl, jid) in all_labels.iter().zip(all_jids.iter()) {
		if q.is_empty() || lbl.to_lowercase().contains(&q) {
			filtered_labels.push(lbl.clone());
			filtered_jids.push(jid.clone());
		}
	}
	let listbox = &parts.add_members_dialog.contacts_listbox;
	listbox.freeze();
	listbox.clear();
	for lbl in &filtered_labels {
		listbox.append(lbl);
	}
	let ams = &mut s.add_members_state;
	ams.all_contact_labels = all_labels;
	ams.all_contact_jids = all_jids;
	ams.current_jids = filtered_jids;
	for (idx, jid) in ams.current_jids.iter().enumerate() {
		if ams.checked_jids.contains(jid) {
			listbox.check(idx as u32, true);
		}
	}
	// See the equivalent reset in refresh_new_group_contacts_list/window.rs:
	// clear()+append() leaves the native listbox caret wherever it was
	// before the rebuild, which NVDA can query past the end of a shorter
	// list and trip wx's "bad wxCheckListBox index" assert. SetSelection
	// itself asserts/crashes given index 0 on an empty list (only
	// wxNOT_FOUND, which wxdragon's u32 API can't express, is valid there).
	if !ams.current_jids.is_empty() {
		listbox.set_selection(0, true);
	}
	listbox.thaw();
}

pub(crate) fn sync_add_members_contact_labels(state: &Rc<RefCell<AppState>>) {
	let mut s = state.borrow_mut();
	let existing_members: std::collections::HashSet<String> = s.group_data_member_jids.iter().cloned().collect();
	let mut all_labels = Vec::new();
	let mut all_jids = Vec::new();
	for contact in &s.all_contacts {
		if existing_members.contains(&contact.jid) {
			continue;
		}
		all_labels.push(contact_picker_label(contact));
		all_jids.push(contact.jid.clone());
	}
	let ams = &mut s.add_members_state;
	ams.all_contact_labels = all_labels;
	ams.all_contact_jids = all_jids;
}

pub(crate) fn refresh_attach_contact_list(query: &str, state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	let q = query.trim().to_lowercase();
	let mut s = state.borrow_mut();
	let mut all_labels = Vec::new();
	let mut all_jids = Vec::new();
	for contact in &s.all_contacts {
		all_labels.push(contact_picker_label(contact));
		all_jids.push(contact.jid.clone());
	}
	let mut filtered_labels = Vec::new();
	let mut filtered_jids = Vec::new();
	for (lbl, jid) in all_labels.iter().zip(all_jids.iter()) {
		if q.is_empty() || lbl.to_lowercase().contains(&q) {
			filtered_labels.push(lbl.clone());
			filtered_jids.push(jid.clone());
		}
	}
	let listbox = &parts.attach_contact_dialog.contacts_listbox;
	listbox.freeze();
	listbox.clear();
	for lbl in &filtered_labels {
		listbox.append(lbl);
	}
	let acs = &mut s.attach_contact_state;
	acs.all_contact_labels = all_labels;
	acs.all_contact_jids = all_jids;
	acs.current_jids = filtered_jids;
	for (idx, jid) in acs.current_jids.iter().enumerate() {
		if acs.checked_jids.contains(jid) {
			listbox.check(idx as u32, true);
		}
	}
	if !acs.current_jids.is_empty() {
		listbox.set_selection(0, true);
	}
	listbox.thaw();
}

pub(crate) fn sync_attach_contact_labels(state: &Rc<RefCell<AppState>>) {
	let mut s = state.borrow_mut();
	let mut all_labels = Vec::new();
	let mut all_jids = Vec::new();
	for contact in &s.all_contacts {
		all_labels.push(contact_picker_label(contact));
		all_jids.push(contact.jid.clone());
	}
	let acs = &mut s.attach_contact_state;
	acs.all_contact_labels = all_labels;
	acs.all_contact_jids = all_jids;
}

/// The phone digits a contact is found by: its number, or the one in its
/// phone-number JID.
fn contact_phone(contact: &Contact) -> Option<&str> {
	Some(contact.phone.trim()).filter(|p| !p.is_empty()).or_else(|| contact.jid.strip_suffix("@s.whatsapp.net"))
}

/// The New Chat list's row for a contact: name over About (or number), the
/// two parts tab-separated for `dialog_look`'s two-line rows.
fn new_chat_row_label(settings: &crate::settings::Settings, contact: &Contact) -> String {
	let name = contact.name.trim();
	if !contact.saved || name.is_empty() {
		return contact_picker_label(contact);
	}
	let base = if settings.new_chat_hide_saved_numbers { name.to_string() } else { contact_picker_label(contact) };
	let about = contact.about.trim();
	if settings.new_chat_show_status && !about.is_empty() { format!("{base}\t{about}") } else { base }
}

pub(crate) fn apply_contact_picker_filter(query: &str, state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) {
	let raw_q = query.trim();
	let mut s = state.borrow_mut();
	let mode = s.contact_picker_mode;
	let open_chat = mode == crate::types::ContactPickerMode::OpenChat;
	let block_mode = mode == crate::types::ContactPickerMode::BlockContact;
	let own_jid = crate::ui::owner_draw::own_jid();
	let own_phone = own_jid.strip_suffix("@s.whatsapp.net");
	let search = whatsnap::search::Query::new(raw_q, own_phone);

	let link_phone = match whatsnap::parse_whatsapp_link(raw_q) {
		Some(whatsnap::WhatsAppLink::Send { phone: Some(p), .. }) => {
			Some(p.chars().filter(|c| c.is_ascii_digit()).collect::<String>()).filter(|d| d.len() >= 7)
		}
		_ => None,
	};
	let query_digits: String = raw_q.chars().filter(|c| c.is_ascii_digit()).collect();
	let is_numeric_query = query_digits.len() >= 7
		&& raw_q.chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '+' | '-' | '(' | ')'));

	let mut labels = Vec::new();
	let mut jids = Vec::new();

	// WA Web's New Chat pins you at the top as "Message yourself" (so Enter in
	// the empty search box opens your own chat); a search lists you like any
	// other match, without that second line.
	if open_chat && !own_jid.is_empty() {
		let title = own_chat_title(&s);
		let you = crate::i18n::tr("You");
		let names = [title.as_str(), s.own_push_name.as_str(), you];
		if search.is_empty() {
			labels.push(format!("{title}\t{}", crate::i18n::tr("Message yourself")));
			jids.push(own_jid.clone());
		} else if search.matches(&whatsnap::search::Searchable { names: &names, phone: own_phone }) {
			labels.push(title.clone());
			jids.push(own_jid.clone());
		}
	}

	// A pasted wa.me link, or an unsaved number looked up on WhatsApp: rows
	// that aren't contacts, left out of the spoken count.
	let rows_before_lookup = labels.len();
	let allow_lookup = open_chat || block_mode;
	if !allow_lookup {
		// Adding to a call picks from your contacts only.
	} else if open_chat && let Some(lp) = &link_phone {
		labels.push(format!(
			"{}\t{}",
			crate::i18n::tr_fmt("Chat with {}", &[&format_phone_digits(lp)]),
			crate::i18n::tr("From WhatsApp link")
		));
		jids.push(format!("{lp}@s.whatsapp.net"));
	} else if is_numeric_query && (block_mode || s.settings.new_chat_auto_lookup) {
		let formatted = format_phone_digits(&query_digits);
		let checking = || {
			format!(
				"{}\t{}",
				crate::i18n::tr_fmt("Checking {} on WhatsApp...", &[&formatted]),
				crate::i18n::tr("Please wait")
			)
		};
		let lookup = &s.contact_picker_number_lookup;
		if lookup.digits != query_digits {
			s.contact_picker_number_lookup =
				crate::NumberLookup { digits: query_digits.clone(), pending: true, ..Default::default() };
			let payload = serde_json::json!({
				"action": "lookup_number",
				"data": { "phone": raw_q, "digits": query_digits }
			});
			let _ = s.ws_tx.send(payload.to_string());
			labels.push(checking());
			jids.push(String::new());
		} else if lookup.pending {
			labels.push(checking());
			jids.push(String::new());
		} else if !lookup.jid.is_empty() {
			if block_mode && crate::ui_commands::blocking::is_blocked(&s, &lookup.jid) {
				labels.push(format!("{}\t{}", formatted, crate::i18n::tr("Already blocked")));
				jids.push(String::new());
			} else {
				let title = if block_mode {
					crate::i18n::tr_fmt("Block {}", &[&formatted])
				} else {
					crate::i18n::tr_fmt("Chat with {}", &[&formatted])
				};
				labels.push(format!("{title}\t{}", crate::i18n::tr("Not in your contacts")));
				jids.push(lookup.jid.clone());
			}
		} else {
			labels.push(crate::i18n::tr_fmt("{} is not on WhatsApp", &[&formatted]));
			jids.push(String::new());
		}
	}

	// "@username" or "@username:key": WA Web's contactless chat by username.
	if open_chat && link_phone.is_none() && !is_numeric_query {
		push_username_lookup_rows(&mut s, raw_q, &mut labels, &mut jids);
	}

	let lookup_row = labels.get(rows_before_lookup).map(|l| l.split('\t').next().unwrap_or(l).to_string());
	let lookup_rows = labels.len() - rows_before_lookup;

	// Contacts, matched by name and number the way WA Web's contact search
	// does (never by their About), in address-book order.
	let mut matched: Vec<&Contact> = s
		.all_contacts
		.iter()
		.filter(|c| own_jid.is_empty() || (!is_own_chat(&s, &c.jid) && c.jid != own_jid))
		.filter(|c| {
			!block_mode
				|| (c.jid != crate::types::META_AI_JID
					&& c.jid != crate::types::WHATSAPP_SERVICE_JID
					&& !crate::ui_commands::blocking::is_blocked(&s, &c.jid))
		})
		.filter(|c| {
			let name = c.name.trim();
			search.matches(&whatsnap::search::Searchable { names: &[name], phone: contact_phone(c) })
		})
		.collect();
	if search.is_empty() && s.settings.new_chat_frequently_contacted {
		let chat_rank: std::collections::HashMap<&str, usize> =
			s.chats.iter().enumerate().map(|(idx, jid)| (jid.as_str(), idx)).collect();
		matched.sort_by_cached_key(|c| {
			(chat_rank.get(c.jid.as_str()).copied().unwrap_or(usize::MAX), contact_sort_key(c))
		});
	}
	let mut listed_jids = std::collections::HashSet::with_capacity(matched.len());
	for contact in matched {
		listed_jids.insert(contact.jid.clone());
		labels.push(new_chat_row_label(&s.settings, contact));
		jids.push(contact.jid.clone());
	}
	if block_mode {
		let known_contacts: std::collections::HashSet<&str> = s.all_contacts.iter().map(|c| c.jid.as_str()).collect();
		for chat_jid in &s.chats {
			if (!chat_jid.ends_with("@s.whatsapp.net") && !chat_jid.ends_with("@lid"))
				|| chat_jid == crate::types::META_AI_JID
				|| chat_jid == crate::types::WHATSAPP_SERVICE_JID
				|| (!own_jid.is_empty() && (is_own_chat(&s, chat_jid) || chat_jid == &own_jid))
				|| known_contacts.contains(chat_jid.as_str())
				|| listed_jids.contains(chat_jid)
				|| crate::ui_commands::blocking::is_blocked(&s, chat_jid)
			{
				continue;
			}
			let name = s.contacts.get(chat_jid).map(String::as_str).unwrap_or("");
			let phone = chat_jid.strip_suffix("@s.whatsapp.net");
			if !search.matches(&whatsnap::search::Searchable { names: &[name], phone }) {
				continue;
			}
			let contact = Contact {
				jid: chat_jid.clone(),
				name: name.to_string(),
				phone: phone.unwrap_or("").to_string(),
				saved: false,
				about: String::new(),
				is_business: s.business_jids.contains(chat_jid),
			};
			labels.push(contact_picker_label(&contact));
			jids.push(chat_jid.clone());
		}
	}

	let list = &parts.new_conv_dialog.results_list;
	let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
	list.freeze();
	list.set_items(&label_refs);
	if !labels.is_empty() {
		list.set_selection(0, true);
	}
	list.thaw();
	s.contact_picker_current_jids = jids;
	drop(s);

	// Only a search's result count is spoken: on opening, NVDA is reading the
	// dialog and its search box, and the full list's size would cut in.
	let text = if raw_q.is_empty() {
		String::new()
	} else {
		match labels.len() - lookup_rows {
			0 if lookup_row.is_some() => lookup_row.unwrap_or_default(),
			0 => crate::i18n::tr("No contacts found.").to_string(),
			1 => crate::i18n::tr("1 contact found.").to_string(),
			n => crate::i18n::tr_fmt("{} contacts found.", &[&n]),
		}
	};
	if text.is_empty() {
		parts.new_conv_dialog.announcer.set_label("");
	} else {
		crate::platform::announce::announce(parts.new_conv_dialog.announcer, &text);
	}
}

/// The prefix of a picker row that asks for a person's username key.
pub(crate) const USERNAME_KEY_ROW: &str = "username-key:";

/// The rows WA Web's New Chat shows for a typed username: being checked,
/// found ("Chat with @name"), needing the person's key, or not on WhatsApp.
fn push_username_lookup_rows(s: &mut AppState, raw_q: &str, labels: &mut Vec<String>, jids: &mut Vec<String>) {
	let Some(query) = s.own_username.lookup_query(raw_q) else {
		s.contact_picker_username_lookup = crate::UsernameLookup::default();
		return;
	};
	let shown = format!("@{}", query.trim_start_matches('@').split(':').next().unwrap_or_default());
	if s.contact_picker_username_lookup.query != query {
		s.contact_picker_username_lookup = crate::UsernameLookup::asking(&query);
		let payload = serde_json::json!({ "action": "lookup_username", "data": { "query": query } });
		let _ = s.ws_tx.send(payload.to_string());
	}
	let lookup = &s.contact_picker_username_lookup;
	let name = if lookup.username.is_empty() { shown } else { format!("@{}", lookup.username) };
	if lookup.pending {
		labels.push(format!(
			"{}\t{}",
			crate::i18n::tr_fmt("Checking {} on WhatsApp...", &[&name]),
			crate::i18n::tr("Please wait")
		));
		jids.push(String::new());
		return;
	}
	match lookup.status.as_str() {
		"found" => {
			let second = if lookup.name.is_empty() {
				crate::i18n::tr("Not in your contacts").to_string()
			} else {
				lookup.name.clone()
			};
			labels.push(format!("{}\t{second}", crate::i18n::tr_fmt("Chat with {}", &[&name])));
			jids.push(lookup.jid.clone());
		}
		"key_required" => {
			let second = if lookup.error.is_empty() {
				crate::i18n::tr("Press Enter to type their username key").to_string()
			} else {
				crate::i18n::translate_backend_message(&lookup.error)
			};
			labels.push(format!("{}\t{second}", crate::i18n::tr_fmt("{} needs a username key", &[&name])));
			jids.push(format!("{USERNAME_KEY_ROW}{query}"));
		}
		"not_found" => {
			labels.push(crate::i18n::tr("This username is not on WhatsApp.").to_string());
			jids.push(String::new());
		}
		"error" => {
			let text = if lookup.error.is_empty() {
				"Couldn't check this username. Try again."
			} else {
				lookup.error.as_str()
			};
			labels.push(crate::i18n::translate_backend_message(text));
			jids.push(String::new());
		}
		_ => {}
	}
}

/// Asks for the username key of the person a username lookup needs one
/// for, then looks them up again with it (WA Web's key verification).
pub(crate) fn ask_username_key(
	parent: &impl WxWidget,
	lookup: &mut crate::UsernameLookup,
	ws_tx: &std::sync::mpsc::Sender<String>,
) {
	let shown = if lookup.username.is_empty() {
		lookup.query.trim_start_matches('@').split(':').next().unwrap_or_default().to_string()
	} else {
		lookup.username.clone()
	};
	let dialog = TextEntryDialog::builder(
		parent,
		&crate::i18n::tr_fmt("Enter @{}'s username key:", &[&shown]),
		crate::i18n::tr("Username Key"),
	)
	.build();
	if dialog.show_modal() != wxdragon::id::ID_OK {
		return;
	}
	let Some(key) = dialog.get_value().map(|k| k.trim().to_uppercase()).filter(|k| !k.is_empty()) else { return };
	let query = lookup.query.clone();
	*lookup = crate::UsernameLookup::asking(&query);
	let payload = serde_json::json!({ "action": "lookup_username", "data": { "query": query, "key": key } });
	let _ = ws_tx.send(payload.to_string());
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_whatsapp_news_account_is_named_not_shown_as_a_number() {
		assert_eq!(display_name_for_jid(crate::types::WHATSAPP_SERVICE_JID), "WhatsApp");
		let unnamed = Contact {
			jid: crate::types::WHATSAPP_SERVICE_JID.to_string(),
			name: String::new(),
			phone: "0".to_string(),
			saved: false,
			about: String::new(),
			is_business: false,
		};
		assert_eq!(contact_picker_label(&unnamed), "WhatsApp");
	}

	#[test]
	fn saved_contact_status_shows_with_or_without_hidden_numbers() {
		let contact = Contact {
			jid: "919876543210@s.whatsapp.net".to_string(),
			name: "Asha".to_string(),
			phone: "919876543210".to_string(),
			saved: true,
			about: "Available".to_string(),
			is_business: false,
		};
		let mut settings = crate::settings::Settings::default();
		settings.new_chat_hide_saved_numbers = false;
		settings.new_chat_show_status = true;
		let with_num = new_chat_row_label(&settings, &contact);
		assert!(with_num.starts_with("Asha ") && with_num.ends_with("\tAvailable"));

		settings.new_chat_hide_saved_numbers = true;
		assert_eq!(new_chat_row_label(&settings, &contact), "Asha\tAvailable");
	}
}
