use super::*;

pub(super) fn handle(t: &str, val: &serde_json::Value, state: &Rc<RefCell<AppState>>, parts: &Rc<WindowParts>) -> bool {
	match t {
		"new_contact_status" => {
			if let Some(data) = val.get("data")
				&& let Some(status) = data.get("status").and_then(|s| s.as_str())
			{
				if status == "success" {
					let payload = serde_json::json!({
						"action": "get_chats"
					});
					let _ = state.borrow().ws_tx.send(payload.to_string());
					refresh_open_contact_info(state, parts);
				} else if status == "error" {
					let err_msg = data
						.get("error")
						.and_then(|e| e.as_str())
						.map(crate::i18n::translate_backend_message)
						.unwrap_or_else(|| crate::i18n::tr("Unknown error").to_string());
					unsafe {
						let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(
							windows::Win32::UI::WindowsAndMessaging::MB_OK,
						);
					}
					let owner = windows::Win32::Foundation::HWND(parts.new_contact_dialog.dialog.get_handle());
					crate::platform::focus::show_modal_and_refocus(owner, false, || {
						MessageDialog::builder(&parts.new_contact_dialog.dialog, &err_msg, crate::i18n::tr("Error"))
							.with_style(MessageDialogStyle::OK | MessageDialogStyle::IconError)
							.build()
							.show_modal()
					});
				}
			}
		}
		"contacts" => {
			if let Ok(rows) = serde_json::from_value::<Vec<serde_json::Value>>(
				val.get("data").cloned().unwrap_or(serde_json::Value::Null),
			) {
				let mut contacts: Vec<Contact> = rows
					.iter()
					.filter_map(|row| {
						let jid = row.get("jid").and_then(|j| j.as_str())?.to_string();
						if jid.is_empty() {
							return None;
						}
						let name = row.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
						let phone = row.get("phone").and_then(|p| p.as_str()).unwrap_or("").to_string();
						let saved = row.get("saved").and_then(|v| v.as_bool()).unwrap_or(true);
						let about = row.get("about").and_then(|v| v.as_str()).unwrap_or("").to_string();
						let is_business = row.get("isBusiness").and_then(|v| v.as_bool()).unwrap_or(false);
						Some(Contact { jid, name, phone, saved, about, is_business })
					})
					.collect();
				contacts.sort_by_cached_key(crate::ui::contact_picker::contact_sort_key);
				let mut s = state.borrow_mut();
				s.all_contacts = contacts;
				// A search under way lists matching contacts too.
				if !s.search_query.trim().is_empty() {
					crate::ui::message_display::refresh_chat_rows(&mut s, parts);
				}
				let new_conv_shown = parts.new_conv_dialog.dialog.is_shown();
				let new_group_shown = parts.new_group_dialog.dialog.is_shown();
				let add_members_shown = parts.add_members_dialog.dialog.is_shown();
				let attach_contact_shown = parts.attach_contact_dialog.dialog.is_shown();
				drop(s);
				if new_conv_shown {
					parts.new_conv_contacts_timer.stop();
					parts.new_conv_contacts_timer.start(200, true);
				}
				// Route a fresh `contacts` response through the same debounce
				// timer as keystrokes (rather than rebuilding the checklist
				// widget here immediately) - back-to-back rebuilds (this one
				// landing right after the dialog-open rebuild) race NVDA's
				// async accessibility queries and trip wx's "bad
				// wxCheckListBox index" assert. See the timer's own comment
				// in window.rs's bind_input_handlers.
				if new_group_shown {
					sync_new_group_contact_labels(state);
					parts.new_group_contacts_timer.stop();
					parts.new_group_contacts_timer.start(250, true);
				}
				if add_members_shown {
					sync_add_members_contact_labels(state);
					parts.add_members_contacts_timer.stop();
					parts.add_members_contacts_timer.start(250, true);
				}
				if attach_contact_shown {
					sync_attach_contact_labels(state);
					parts.attach_contact_timer.stop();
					parts.attach_contact_timer.start(250, true);
				}
			}
		}
		"create_group_status" | "new_group_status" => {
			if let Some(data) = val.get("data")
				&& let Some(status) = data.get("status").and_then(|s| s.as_str())
			{
				if status == "success" {
					let payload = serde_json::json!({
						"action": "get_chats"
					});
					let _ = state.borrow().ws_tx.send(payload.to_string());
				} else if status == "error" {
					parts.new_group_dialog.ok_btn.enable(true);
					let err_msg = data
						.get("error")
						.and_then(|e| e.as_str())
						.map(crate::i18n::translate_backend_message)
						.unwrap_or_else(|| crate::i18n::tr("Unknown error").to_string());
					unsafe {
						let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(
							windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE(0x00000030),
						);
					}
					let owner = windows::Win32::Foundation::HWND(parts.new_group_dialog.dialog.get_handle());
					crate::platform::focus::show_modal_and_refocus(owner, false, || {
						MessageDialog::builder(&parts.new_group_dialog.dialog, &err_msg, crate::i18n::tr("Error"))
							.with_style(MessageDialogStyle::OK | MessageDialogStyle::IconError)
							.build()
							.show_modal()
					});
				}
			}
		}
		"join_requests"
		| "join_requests_answered"
		| "linkable_groups"
		| "community_groups_changed"
		| "community_created"
		| "community_deactivated" => {
			if let Some(data) = val.get("data") {
				crate::ui_commands::group_extras::on_event(state, parts, t, data);
			}
		}
		"group_info" => {
			if let Some(payload) = val.get("data") {
				let info = payload.get("Info").unwrap_or(payload);
				let viewer_is_admin = payload.get("ViewerIsAdmin").and_then(|v| v.as_bool()).unwrap_or(false);

				if let Some(full_jid) = json_jid(info.get("JID")) {
					let mut s = state.borrow_mut();
					if viewer_is_admin {
						s.admin_group_jids.insert(full_jid);
					} else {
						s.admin_group_jids.remove(&full_jid);
					}
				}

				// Opening a group asks for this too, for the header's member
				// names. A reply for any group but the open one (the user moved
				// on before it came) must not fill the Group Info window, which
				// shows the open group.
				let reply_jid = json_jid(info.get("JID"));
				let for_open_group = reply_jid.is_some() && state.borrow().selected_chat == reply_jid;
				if !for_open_group {
					if let Some(jid) = reply_jid {
						let names = header_member_names(&state.borrow(), payload);
						state.borrow_mut().group_header_members.insert(jid, names);
					}
					return true;
				}

				parts.group_data_dialog.add_member_btn.show(viewer_is_admin);
				parts.group_data_dialog.invite_link_btn.show(viewer_is_admin);
				parts.group_data_dialog.save_settings_btn.show(viewer_is_admin);
				parts.group_data_dialog.announce_chk.enable(viewer_is_admin);
				parts.group_data_dialog.locked_chk.enable(viewer_is_admin);
				parts.group_data_dialog.forwarded_chk.enable(viewer_is_admin);
				parts.group_data_dialog.admin_reports_chk.enable(viewer_is_admin);
				parts.group_data_dialog.history_chk.enable(viewer_is_admin);
				parts.group_data_dialog.reported_btn.show(viewer_is_admin);
				let flag = |k: &str| info.get(k).and_then(|t| t.as_bool()).unwrap_or(false);
				parts.group_data_dialog.forwarded_chk.set_value(flag("NoFrequentlyForwarded"));
				parts.group_data_dialog.admin_reports_chk.set_value(flag("AllowAdminReports"));
				parts.group_data_dialog.history_chk.set_value(flag("HasGroupHistory"));

				let my_tag = payload.get("MyLabel").and_then(|t| t.as_str()).unwrap_or("");
				if !parts.group_data_dialog.my_tag_field.has_focus() {
					parts.group_data_dialog.my_tag_field.set_value(my_tag);
				}

				if let Some(topic) = info.get("Topic").and_then(|t| t.as_str()) {
					parts.group_data_dialog.group_desc_field.set_value(topic);
				}
				let can_edit_info = viewer_is_admin || !info.get("IsLocked").and_then(|t| t.as_bool()).unwrap_or(false);
				if let Some(g) = parts.group_data_dialog.overview.group {
					g.name.set_editable(can_edit_info);
					g.desc.set_editable(can_edit_info);
					g.save_btn.show(can_edit_info);
					g.photo_btn.show(can_edit_info);
					g.remove_photo_btn.show(can_edit_info);
					parts.group_data_dialog.overview.panel.layout();
				}
				if let Some(is_announce) = info.get("IsAnnounce").and_then(|t| t.as_bool()) {
					parts.group_data_dialog.announce_chk.set_value(is_announce);
				}
				if let Some(is_locked) = info.get("IsLocked").and_then(|t| t.as_bool()) {
					parts.group_data_dialog.locked_chk.set_value(is_locked);
				}
				let is_community = info.get("IsParent").and_then(|t| t.as_bool()).unwrap_or(false);
				let in_community = info.get("LinkedParentJID").and_then(|t| t.as_str()).is_some_and(|p| !p.is_empty());
				let gd = &parts.group_data_dialog;
				gd.join_requests_btn.show(viewer_is_admin && !is_community);
				gd.link_group_btn.show(viewer_is_admin && is_community);
				gd.unlink_group_btn.show(viewer_is_admin && is_community);
				gd.deactivate_btn.show(viewer_is_admin && is_community);
				gd.admins_add_chk.enable(viewer_is_admin);
				gd.approve_members_chk.enable(viewer_is_admin);
				gd.admins_add_chk.set_value(info.get("MemberAddMode").and_then(|m| m.as_str()) == Some("admin_add"));
				gd.approve_members_chk.set_value(flag("IsJoinApprovalRequired"));
				gd.members_panel.layout();
				gd.groups_panel.layout();
				gd.settings_panel.layout();
				parts.group_data_dialog.groups_list.clear();
				if is_community || in_community {
					let s = state.borrow();
					if let Some(ref jid) = s.selected_chat {
						let payload = serde_json::json!({
							"action": "get_community_subgroups",
							"data": { "jid": jid }
						});
						let _ = s.ws_tx.send(payload.to_string());
					}
				}

				let is_announcements = info.get("IsDefaultSubGroup").and_then(|t| t.as_bool()).unwrap_or(false);
				let s = state.borrow();
				let mut member_strings = Vec::new();
				let mut member_jids = Vec::new();
				let mut member_info = Vec::new();
				if let Some(participants) = payload.get("Participants").and_then(|p| p.as_array()) {
					for p in participants {
						if let Some(jid) = p.get("JID").and_then(|j| j.as_str()) {
							// PhoneJID is the participant's phone-number JID
							// (backend-resolved from a @lid address when the
							// group hides phone numbers), or empty for someone
							// who hides their number from us - never format the
							// raw action JID as a number, a LID isn't one.
							let phone_jid = p.get("PhoneJID").and_then(|j| j.as_str()).unwrap_or("");
							let is_admin = p.get("IsAdmin").and_then(|a| a.as_bool()).unwrap_or(false);
							let is_super = p.get("IsSuperAdmin").and_then(|a| a.as_bool()).unwrap_or(false);

							let backend_name = p.get("Name").and_then(|n| n.as_str()).unwrap_or("");
							let tag = p.get("Label").and_then(|n| n.as_str()).unwrap_or("").trim();

							let phone = if phone_jid.is_empty() {
								String::new()
							} else {
								let raw_phone = phone_jid.split('@').next().unwrap_or(phone_jid);
								whatsnap::phone::format_international(raw_phone)
									.unwrap_or_else(|| raw_phone.to_string())
							};

							let local_name = if !backend_name.is_empty() {
								backend_name.to_string()
							} else if let Some(contact) = s.contacts.get(phone_jid).filter(|_| !phone_jid.is_empty()) {
								contact.clone()
							} else if !phone.is_empty() {
								phone.clone()
							} else {
								crate::i18n::tr("Unknown member").to_string()
							};

							// WA Web's row tags (WAWebChatParticipant): communities
							// name their owner and admins, an announcement group
							// its community admins, any other group every admin.
							let role = if is_community && is_super {
								crate::i18n::tr(" (Community owner)")
							} else if !(is_admin || is_super) {
								""
							} else if is_community || is_announcements {
								crate::i18n::tr(" (Community admin)")
							} else {
								crate::i18n::tr(" (Group admin)")
							};

							let tagged = if tag.is_empty() {
								local_name.clone()
							} else {
								crate::i18n::tr_fmt("{}, tag: {}", &[&local_name, &tag])
							};
							let username = p.get("Username").and_then(|u| u.as_str()).unwrap_or("");
							let tagged = if username.is_empty() || local_name == username {
								tagged
							} else {
								format!("{tagged}, {username}")
							};
							let display = if phone.is_empty() || local_name == phone {
								format!("{}{}", tagged, role)
							} else {
								format!("{}{} - {}", tagged, role, phone)
							};
							member_strings.push(display);
							member_jids.push(jid.to_string());
							member_info.push(crate::GroupMember {
								jid: jid.to_string(),
								phone_jid: phone_jid.to_string(),
								name: local_name.clone(),
								phone: phone.clone(),
								admin: is_admin || is_super,
								super_admin: is_super,
								me: p.get("IsMe").and_then(|v| v.as_bool()).unwrap_or(false),
								saved: p.get("Saved").and_then(|v| v.as_bool()).unwrap_or(false),
								history_count: p.get("HistoryCount").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
							});
						}
					}
				}
				drop(s);
				// The backend sends WA Web's name order. The header lists that
				// order with you last (WAWebParticipantListUtils); Group Info
				// lists you, then admins, then everyone else, each keeping it
				// (WAWebGroupInfoParticipantsSection).
				let header_names: Vec<String> = member_info
					.iter()
					.filter(|m| !m.me)
					.chain(member_info.iter().filter(|m| m.me))
					.map(|m| if m.me { crate::i18n::tr("You").to_string() } else { m.name.clone() })
					.collect();
				let mut order: Vec<usize> = (0..member_info.len()).collect();
				order.sort_by_key(|&i| match &member_info[i] {
					m if m.me => 0,
					m if m.admin => 1,
					_ => 2,
				});
				let member_strings: Vec<String> = order.iter().map(|&i| member_strings[i].clone()).collect();
				let member_jids: Vec<String> = order.iter().map(|&i| member_jids[i].clone()).collect();
				let member_info: Vec<crate::GroupMember> = order.iter().map(|&i| member_info[i].clone()).collect();
				let mut s_mut = state.borrow_mut();
				let focused_jid = parts
					.group_data_dialog
					.members_list
					.get_selection()
					.and_then(|i| s_mut.group_data_visible_member_jids.get(i as usize).cloned());
				s_mut.group_data_members = member_strings;
				s_mut.group_data_member_jids = member_jids;
				s_mut.group_data_member_info = member_info;

				let gd = &parts.group_data_dialog;
				let lists =
					InfoMediaLists { media: &gd.media_list, documents: &gd.documents_list, links: &gd.links_list };
				(s_mut.group_data_media, s_mut.group_data_documents, s_mut.group_data_links) =
					fill_info_media(&s_mut, lists, None);

				let query_members = parts.group_data_dialog.members_search.get_value().to_lowercase();
				parts.group_data_dialog.members_list.clear();
				let mut visible_jids = Vec::new();
				for (i, member) in s_mut.group_data_members.iter().enumerate() {
					if query_members.is_empty() || member.to_lowercase().contains(&query_members) {
						parts.group_data_dialog.members_list.append(member);
						visible_jids.push(s_mut.group_data_member_jids[i].clone());
					}
				}
				// A refresh (someone joined, left or became admin) keeps the
				// member the user was on selected.
				if let Some(at) = focused_jid.and_then(|j| visible_jids.iter().position(|v| *v == j)) {
					parts.group_data_dialog.members_list.set_selection(at as u32, true);
				}
				s_mut.group_data_visible_member_jids = visible_jids;
				let member_count = s_mut.group_data_members.len();
				parts
					.group_data_dialog
					.notebook
					.set_page_text(1, &format!("{} ({})", crate::i18n::tr("Members"), member_count));
				let search_label = crate::ui_commands::contacts_groups::members_search_label(
					!query_members.is_empty(),
					s_mut.group_data_visible_member_jids.len(),
					member_count,
				);
				parts.group_data_dialog.members_search_label.set_label(&search_label);

				let (m_len, d_len, l_len) =
					(s_mut.group_data_media.len(), s_mut.group_data_documents.len(), s_mut.group_data_links.len());
				if m_len > 0 {
					parts
						.group_data_dialog
						.notebook
						.set_page_text(2, &format!("{} ({})", crate::i18n::tr("Media"), m_len));
				}
				if d_len > 0 {
					parts
						.group_data_dialog
						.notebook
						.set_page_text(3, &format!("{} ({})", crate::i18n::tr("Documents"), d_len));
				}
				if l_len > 0 {
					parts
						.group_data_dialog
						.notebook
						.set_page_text(4, &format!("{} ({})", crate::i18n::tr("Links"), l_len));
				}

				// whatsmeow sends JIDs as "user@server" strings. The owner may be a
				// LID, whose digits aren't a phone number; OwnerPN has the number.
				let owner = json_jid(info.get("OwnerJID"));
				let owner_pn = json_jid(info.get("OwnerPN"));
				let created_iso = info.get("GroupCreated").and_then(|t| t.as_str()).unwrap_or("");
				let creator_name = [owner.as_deref(), owner_pn.as_deref()]
					.into_iter()
					.flatten()
					.find_map(|j| s_mut.contacts.get(j).cloned())
					.or_else(|| {
						let pn = owner.iter().chain(owner_pn.iter()).find(|j| j.ends_with("@s.whatsapp.net"))?;
						let user = pn.split('@').next().unwrap_or(pn);
						Some(whatsnap::phone::format_international(user).unwrap_or_else(|| user.to_string()))
					})
					.unwrap_or_default();
				let date_str =
					if created_iso.len() >= 10 && !created_iso.starts_with("0001") { &created_iso[..10] } else { "" };

				let full_jid_opt = json_jid(info.get("JID"));
				if let Some(jid) = &full_jid_opt {
					s_mut.group_header_members.insert(jid.clone(), header_names);
				}
				let local_name = full_jid_opt.as_ref().and_then(|j| s_mut.contacts.get(j).cloned()).unwrap_or_default();
				let locked = full_jid_opt.as_ref().is_some_and(|j| s_mut.is_chat_locked(j));
				let muted = full_jid_opt.as_ref().is_some_and(|j| s_mut.muted_jids.contains(j));

				let mut summary_lines = Vec::new();
				if !local_name.is_empty() {
					summary_lines.push(format!("{}: {}", crate::i18n::tr("Group"), local_name));
				}
				summary_lines.push(format!("{}: {}", crate::i18n::tr("Members"), member_count));
				if !creator_name.is_empty() && !date_str.is_empty() {
					summary_lines.push(crate::i18n::tr_fmt("Created by {} on {}", &[&creator_name, &date_str]));
				} else if !creator_name.is_empty() {
					summary_lines.push(crate::i18n::tr_fmt("Created by {}", &[&creator_name]));
				} else if !date_str.is_empty() {
					summary_lines.push(crate::i18n::tr_fmt("Created on {}", &[&date_str]));
				}
				summary_lines.push(format!(
					"{}: {}",
					crate::i18n::tr("Notifications"),
					if muted { crate::i18n::tr("muted") } else { crate::i18n::tr("on") }
				));
				summary_lines.push(format!(
					"{}: {}",
					crate::i18n::tr("Locked"),
					if locked { crate::i18n::tr("yes") } else { crate::i18n::tr("no") }
				));
				parts.group_data_dialog.overview.summary.set_value(&summary_lines.join("\n"));

				if let Some(full_jid) = full_jid_opt.as_deref()
					&& s_mut.selected_chat.as_deref() == Some(full_jid)
				{
					parts
						.conversations_parts
						.conv_data_btn
						.set_label(&crate::ui::chat_ui::chat_status_label(&s_mut, full_jid));
				}
				drop(s_mut);
			}
		}
		"community_subgroups" => {
			if let Some(data) = val.get("data") {
				let jid = data.get("jid").and_then(|j| j.as_str()).unwrap_or("");
				let s = state.borrow();
				let is_relevant = s.selected_chat.as_deref() == Some(jid) && parts.group_data_dialog.dialog.is_shown();
				drop(s);
				if is_relevant {
					let community = data.get("community").and_then(|c| c.as_str()).unwrap_or(jid).to_string();
					let community_name = data.get("communityName").and_then(|n| n.as_str()).unwrap_or("");
					parts.group_data_dialog.groups_label.set_label(&if community_name.is_empty() {
						crate::i18n::tr("Groups in this community").to_string()
					} else {
						crate::i18n::tr_fmt("Groups in {}", &[&community_name])
					});
					let mut subgroup_jids = Vec::new();
					let mut subgroup_joined = Vec::new();
					let mut labels = Vec::new();
					if let Some(groups) = data.get("groups").and_then(|g| g.as_array()) {
						for g in groups {
							let flag = |key: &str| g.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
							let joined = flag("Joined");
							let gname = g.get("Name").and_then(|n| n.as_str()).unwrap_or("");
							let members = g.get("ParticipantCount").and_then(|c| c.as_u64()).unwrap_or(0);
							let label = whatsnap::community_group_label(
								gname,
								flag("IsDefaultSubGroup"),
								flag("IsGeneralChat"),
								joined,
								members,
							);
							labels.push(label);
							subgroup_jids.push(g.get("JID").and_then(|j| j.as_str()).unwrap_or("").to_string());
							subgroup_joined.push(joined);
						}
					}
					let groups_list = &parts.group_data_dialog.groups_list;
					let previous_jid = groups_list
						.get_selection()
						.and_then(|i| state.borrow().group_data_subgroup_jids.get(i as usize).cloned());
					groups_list.set_items(&labels.iter().map(String::as_str).collect::<Vec<_>>());
					if let Some(idx) = previous_jid.and_then(|prev| subgroup_jids.iter().position(|j| *j == prev)) {
						groups_list.set_selection(idx as u32, true);
					}
					let mut s = state.borrow_mut();
					s.group_data_subgroup_jids = subgroup_jids;
					s.group_data_subgroup_joined = subgroup_joined;
					s.group_data_community = Some(community);
					parts.group_data_dialog.notebook.set_page_text(
						5,
						&format!("{} ({})", crate::i18n::tr("Groups"), s.group_data_subgroup_jids.len()),
					);
					drop(s);
					crate::ui_commands::contacts_groups::community_subgroup_selection_changed(state, parts);
				}
			}
		}
		"member_label" => {
			if let Some(data) = val.get("data") {
				let jid = data.get("jid").and_then(|j| j.as_str()).unwrap_or("");
				let s = state.borrow();
				if data.get("mine").and_then(|m| m.as_bool()).unwrap_or(false) {
					let label = data.get("label").and_then(|l| l.as_str()).unwrap_or("");
					let text = if label.is_empty() {
						crate::i18n::tr("Your tag was removed.").to_string()
					} else {
						crate::i18n::tr_fmt("Your tag is now {}.", &[&label])
					};
					crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &text);
				}
				if s.selected_chat.as_deref() == Some(jid) && parts.group_data_dialog.dialog.is_shown() {
					let payload = serde_json::json!({
						"action": "get_group_info",
						"data": { "jid": jid }
					});
					let _ = s.ws_tx.send(payload.to_string());
				}
			}
		}
		"group_updated" => {
			if let Some(jid) = val.get("data").and_then(|d| d.get("jid")).and_then(|j| j.as_str()) {
				let s = state.borrow();
				let is_relevant = s.selected_chat.as_deref() == Some(jid) && parts.group_data_dialog.dialog.is_shown();
				if is_relevant {
					let payload = serde_json::json!({
						"action": "get_group_info",
						"data": { "jid": jid }
					});
					let _ = s.ws_tx.send(payload.to_string());
				}
			}
		}
		"community_subgroup_joined" => {
			if let Some(jid) = val.get("data").and_then(|d| d.get("jid")).and_then(|j| j.as_str()) {
				{
					let s = state.borrow();
					if parts.group_data_dialog.dialog.is_shown()
						&& let Some(ref selected) = s.selected_chat
					{
						let payload = serde_json::json!({
							"action": "get_community_subgroups",
							"data": { "jid": selected }
						});
						let _ = s.ws_tx.send(payload.to_string());
					}
				}
				let name = state.borrow().contacts.get(jid).cloned().unwrap_or_else(|| jid.to_string());
				let msg = crate::i18n::tr_fmt("Joined {}.", &[&name]);
				crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &msg);
			}
		}
		"group_invite_info" => {
			if let Some(data) = val.get("data") {
				let message_id = data.get("messageId").and_then(|v| v.as_str()).unwrap_or("").to_string();
				let code = data.get("code").and_then(|v| v.as_str()).unwrap_or("").to_string();
				let name = data.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
				let topic = data.get("topic").and_then(|v| v.as_str()).unwrap_or("");
				let size = data.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
				let display_name = if name.is_empty() { crate::i18n::tr("This group").to_string() } else { name };
				let mut body = crate::i18n::tr_fmt("{}\n{} member(s)", &[&display_name, &size]);
				if !topic.is_empty() {
					body.push_str(&format!("\n\n{topic}"));
				}
				let dlg = MessageDialog::builder(&parts.frame, &body, crate::i18n::tr("Group Invite"))
					.with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
					.build();
				if dlg.show_modal() == wxdragon::id::ID_YES {
					let command = if code.is_empty() {
						UiCommand::JoinGroupInvite(message_id)
					} else {
						UiCommand::JoinGroupLink(code)
					};
					let _ = state.borrow().ui_tx.send(command);
				}
			}
		}
		"channel_directory" => {
			let directory = state.borrow().channel_directory.clone();
			if let (Some(directory), Some(data)) = (directory, val.get("data")) {
				directory.apply(data);
			}
		}
		"channel_info" => {
			if let Some(data) = val.get("data") {
				crate::ui_commands::links::show_channel_info(state, parts, data);
			}
		}
		"channel_admin_invite" => {
			if let Some(data) = val.get("data") {
				crate::ui_commands::channel_admin::channel_admin_invite(state, parts, data);
			}
		}
		"channel_notice" => {
			if let Some(data) = val.get("data") {
				crate::ui_commands::channel_admin::channel_notice(parts, data);
			}
		}
		"channel_people" => {
			if let Some(data) = val.get("data") {
				crate::ui_commands::channel_admin::channel_people(parts, data);
			}
		}
		"channel_pending_invites" => {
			if let Some(data) = val.get("data") {
				crate::ui_commands::channel_admin::channel_pending_invites(state, parts, data);
			}
		}
		"similar_channels" => {
			let directory = state.borrow().channel_directory.clone();
			if let (Some(directory), Some(data)) = (directory, val.get("data")) {
				directory.apply(data);
			}
		}
		"channel_created" | "channel_updated" | "channel_deleted" | "channel_followers" => {
			if let Some(data) = val.get("data") {
				use crate::ui_commands::channel_admin as admin;
				match t {
					"channel_created" => admin::channel_created(state, parts, data),
					"channel_updated" => admin::channel_updated(state, parts, data),
					"channel_deleted" => admin::channel_deleted(state, parts, data),
					_ => admin::channel_followers(state, parts, data),
				}
			}
		}
		"channel_messages_updated" => {
			let jid = val.get("data").and_then(|d| d.get("jid")).and_then(|j| j.as_str()).unwrap_or("");
			let new_posts = val.get("data").and_then(|d| d.get("newPosts")).and_then(|n| n.as_u64()).unwrap_or(0);
			let mut s = state.borrow_mut();
			// Reloaded from the newest post, so only while the newest are what's
			// loaded, and big enough to keep every older post already scrolled
			// back to.
			if s.selected_chat.as_deref() == Some(jid)
				&& s.quiet_reload_jid.is_none()
				&& !s.history_loading
				&& s.messages_at_latest
			{
				let loaded = whatsnap::real_message_count(&s.messages) + new_posts as usize;
				s.quiet_reload_jid = Some(jid.to_string());
				let payload = serde_json::json!({
					"action": "get_messages",
					"data": {
						"jid": jid,
						"limit": loaded.clamp(crate::MESSAGE_PAGE_SIZE as usize, crate::MAX_LOADED_MESSAGES),
						"offset": 0,
						"no_server_fetch": true
					}
				});
				let _ = s.ws_tx.send(payload.to_string());
			}
		}
		"channel_stats_updated" => {
			let Some(data) = val.get("data") else { return true };
			let jid = data.get("jid").and_then(|j| j.as_str()).unwrap_or("");
			let mut s = state.borrow_mut();
			if s.selected_chat.as_deref() != Some(jid) {
				return true;
			}
			let posts = data.get("posts").and_then(|p| p.as_array()).cloned().unwrap_or_default();
			for post in posts {
				let id = post.get("id").and_then(|i| i.as_str()).unwrap_or("");
				let stats = post.get("stats").and_then(|t| t.as_str()).unwrap_or("").to_string();
				let row = crate::ui::message_display::update_loaded_message(&mut s, id, |m| m.channel_stats = stats);
				if let Some(row) = row
					&& let Some(item) = s.display_items.get(row)
				{
					parts.conversations_parts.messages_list.set_string(row as u32, &item.format_display(false));
				}
			}
		}
		"channel_follow_changed" => {
			if let Some(data) = val.get("data") {
				let jid = data.get("jid").and_then(|j| j.as_str()).unwrap_or("");
				let following = data.get("following").and_then(|f| f.as_bool()).unwrap_or(false);
				let directory = state.borrow().channel_directory.clone();
				if let Some(directory) = directory {
					directory.set_following(jid, following);
				}
				let name = state
					.borrow()
					.contacts
					.get(jid)
					.cloned()
					.unwrap_or_else(|| crate::i18n::tr("the channel").to_string());
				let message = if following {
					crate::i18n::tr_fmt("Following {}. It's in the Channels tab, Alt+6.", &[&name])
				} else {
					crate::i18n::tr_fmt("Unfollowed {}.", &[&name])
				};
				crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &message);
			}
		}
		"group_invite_link" => {
			if let Some(data) = val.get("data") {
				let jid = data.get("jid").and_then(|v| v.as_str()).unwrap_or("").to_string();
				let link = data.get("link").and_then(|v| v.as_str()).unwrap_or("").to_string();
				if !link.is_empty() {
					crate::ui_commands::links::show_group_invite_link(state, parts, jid, link);
				}
			}
		}
		"group_invite_joined" => {
			let name = val
				.get("data")
				.and_then(|d| d.get("jid"))
				.and_then(|j| j.as_str())
				.and_then(|jid| state.borrow().contacts.get(jid).cloned())
				.unwrap_or_else(|| crate::i18n::tr("the group").to_string());
			let msg = crate::i18n::tr_fmt("Joined {}.", &[&name]);
			crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &msg);
		}
		"compose_link_preview" => {
			if let Some(data) = val.get("data") {
				let field = |k: &str| data.get(k).and_then(|v| v.as_str()).unwrap_or("");
				crate::ui_commands::compose_link_preview::preview_arrived(
					&parts.conversations_parts,
					field("link"),
					field("title"),
					field("description"),
				);
			}
		}
		"avatar_previews" => {
			if let Some(data) = val.get("data") {
				crate::ui::avatars::on_previews(data);
			}
		}
		"avatar" => {
			let Some(data) = val.get("data") else { return true };
			let jid = data.get("jid").and_then(|j| j.as_str()).unwrap_or("");
			let path = data.get("path").and_then(|p| p.as_str()).unwrap_or("");
			let s = state.borrow();
			if s.info_chat.as_deref() == Some(jid) {
				let dlg = &parts.conversation_data_dialog;
				crate::ui::conversation_data::show_photo(&dlg.photo, &dlg.info_panel, path);
			}
			if jid.ends_with("@g.us") && s.selected_chat.as_deref() == Some(jid) {
				let dlg = &parts.group_data_dialog;
				crate::ui::conversation_data::show_photo(&dlg.photo, &dlg.members_panel, path);
			}
		}
		"avatar_updated" => {
			if let Some(data) = val.get("data")
				&& let Some(jid) = data.get("jid").and_then(|j| j.as_str())
			{
				if data.get("removed").and_then(|r| r.as_bool()) == Some(true) {
					crate::ui::avatars::mark_unset(jid);
				} else {
					crate::ui::avatars::on_updated(jid);
				}
				if data.get("byMe").and_then(|b| b.as_bool()) == Some(true) && jid.ends_with("@g.us") {
					let text = if data.get("removed").and_then(|r| r.as_bool()) == Some(true) {
						crate::i18n::tr("Group photo removed.")
					} else {
						crate::i18n::tr("Group photo changed.")
					};
					crate::platform::announce::announce(parts.conversations_parts.messages_announcer, text);
				}
				let own = crate::ui::owner_draw::own_jid();
				if parts.settings_dialog.dialog.is_shown() && jid == own {
					let online = state.borrow().conn_online;
					parts.settings_dialog.show_own_photo(&own, online);
				}
			}
		}
		"about_updated" => {
			if let Some(jid) = val.get("data").and_then(|d| d.get("jid")).and_then(|j| j.as_str()) {
				let s = state.borrow();
				let is_relevant =
					s.info_chat.as_deref() == Some(jid) && parts.conversation_data_dialog.dialog.is_shown();
				if is_relevant {
					let payload = serde_json::json!({
						"action": "get_user_info",
						"data": { "jid": jid }
					});
					let _ = s.ws_tx.send(payload.to_string());
				}
			}
		}
		"contact_deleted" => {
			refresh_open_contact_info(state, parts);
			crate::platform::announce::announce(
				parts.conversations_parts.messages_announcer,
				crate::i18n::tr("Contact deleted."),
			);
			let s = state.borrow();
			if s.active_tab == 6 {
				crate::ui_commands::chat_list::request_call_tab_data(&s);
			}
		}
		"user_info" => {
			if let Some(data) = val.get("data") {
				let jid = data.get("jid").and_then(|j| j.as_str()).unwrap_or("");
				let status = data.get("status").and_then(|s| s.as_str()).unwrap_or("");
				let push_name = data.get("pushName").and_then(|p| p.as_str()).unwrap_or("");
				let full_name = data.get("fullName").and_then(|f| f.as_str()).unwrap_or("");

				let s = state.borrow();
				if s.info_chat.as_deref() == Some(jid) {
					let local_name = s.contacts.get(jid).cloned().unwrap_or_else(|| jid.to_string());
					let raw_phone = data
						.get("phone")
						.and_then(|p| p.as_str())
						.filter(|p| !p.is_empty())
						.unwrap_or_else(|| jid.split('@').next().unwrap_or(jid));
					let mut phone = raw_phone.to_string();
					if let Some(formatted) = whatsnap::phone::format_international(raw_phone) {
						phone = formatted;
					}

					let mut text = crate::i18n::tr_fmt("Name: {}\nPhone: {}\n", &[&local_name, &phone]);
					let username = data.get("username").and_then(|u| u.as_str()).unwrap_or("");
					if !username.is_empty() {
						text.push_str(&format!("{}: {}\n", crate::i18n::tr("Username"), username));
					}
					let blocked_line = crate::ui_commands::blocking::info_line(&s, jid);
					text.push_str(blocked_line);
					if !push_name.is_empty() {
						text.push_str(&format!("{}: {}\n", crate::i18n::tr("WhatsApp Name"), push_name));
					} else if !full_name.is_empty() {
						text.push_str(&format!("{}: {}\n", crate::i18n::tr("WhatsApp Name"), full_name));
					} else {
						text.push_str(&format!(
							"{}: {}\n",
							crate::i18n::tr("WhatsApp Name"),
							crate::i18n::tr("Not available")
						));
					}

					if !status.is_empty() {
						text.push_str(&format!("{}: {}\n", crate::i18n::tr("About/Status"), status));
					} else {
						text.push_str(&format!(
							"{}: {}\n",
							crate::i18n::tr("About/Status"),
							crate::i18n::tr("Not set")
						));
					}
					text.push_str(&format!(
						"{}: {}\n",
						crate::i18n::tr("Notifications"),
						if s.muted_jids.contains(jid) { crate::i18n::tr("muted") } else { crate::i18n::tr("on") }
					));
					text.push_str(&format!(
						"{}: {}\n",
						crate::i18n::tr("Locked"),
						if s.is_chat_locked(jid) { crate::i18n::tr("yes") } else { crate::i18n::tr("no") }
					));

					parts.conversation_data_dialog.info_field.set_value(&text);
					drop(s);
					let card = crate::ui_commands::contacts_groups::ContactCard::from_user_info(data);
					crate::ui_commands::contacts_groups::show_contact_card(parts, Some(&card));
					state.borrow_mut().conversation_data_contact = Some(card);
					let msg = crate::i18n::tr_fmt("Conversation data loaded for {}", &[&local_name]);
					crate::platform::announce::announce(parts.conversations_parts.messages_announcer, &msg);
				}
			}
		}
		_ => return false,
	}
	true
}

/// The members a group's header lists, from a `group_info` reply: each by the
/// name the members list gives them, and you as "You".
fn header_member_names(s: &AppState, payload: &serde_json::Value) -> Vec<String> {
	let text = |p: &serde_json::Value, k: &str| p.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
	let Some(participants) = payload.get("Participants").and_then(|p| p.as_array()) else { return Vec::new() };
	let is_me = |p: &&serde_json::Value| p.get("IsMe").and_then(|v| v.as_bool()).unwrap_or(false);
	// WA Web's header names everyone in name order, you last.
	participants
		.iter()
		.filter(|p| !is_me(p))
		.chain(participants.iter().filter(is_me))
		.filter(|p| p.get("JID").and_then(|j| j.as_str()).is_some())
		.map(|p| {
			if p.get("IsMe").and_then(|v| v.as_bool()).unwrap_or(false) {
				return crate::i18n::tr("You").to_string();
			}
			let (name, phone_jid) = (text(p, "Name"), text(p, "PhoneJID"));
			if !name.is_empty() {
				return name;
			}
			if let Some(contact) = s.contacts.get(&phone_jid).filter(|_| !phone_jid.is_empty()) {
				return contact.clone();
			}
			match phone_jid.split('@').next().filter(|p| !p.is_empty()) {
				Some(raw) => whatsnap::phone::format_international(raw).unwrap_or_else(|| raw.to_string()),
				None => crate::i18n::tr("Unknown member").to_string(),
			}
		})
		.collect()
}

/// A JID from the backend's JSON: whatsmeow writes a JID as its
/// "user@server" string. None for a missing or empty one.
fn json_jid(v: Option<&serde_json::Value>) -> Option<String> {
	v.and_then(|j| j.as_str()).filter(|j| j.contains('@')).map(str::to_string)
}
