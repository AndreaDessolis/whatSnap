//! Settings' Username buttons: create, change or delete your username and
//! add, change or remove its key, as WA Web's username screens do.

use std::{cell::RefCell, rc::Rc};

use wxdragon::prelude::*;

use crate::{
	AppState,
	ui::{
		dialogs::username::{self, KeyChoice},
		window::WindowParts,
	},
};

fn confirm(parent: &Dialog, message: &str, title: &str) -> bool {
	MessageDialog::builder(parent, message, title)
		.with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
		.build()
		.show_modal()
		== wxdragon::id::ID_YES
}

fn tell(parent: &Dialog, message: &str) {
	MessageDialog::builder(parent, message, crate::i18n::tr("Username"))
		.with_style(MessageDialogStyle::OK | MessageDialogStyle::IconInformation)
		.build()
		.show_modal();
}

fn send(state: &Rc<RefCell<AppState>>, action: &str, data: serde_json::Value) {
	let payload = serde_json::json!({ "action": action, "data": data });
	let _ = state.borrow().ws_tx.send(payload.to_string());
}

/// Opens the key dialog and sends what it ended with.
fn edit_key(state: &Rc<RefCell<AppState>>, parent: &Dialog) {
	let (name, key) = {
		let s = state.borrow();
		(s.own_username.username.clone(), s.own_username.key.clone())
	};
	match username::show_key_dialog(parent, &name, &key) {
		Some(KeyChoice::Save(new_key)) if new_key != key => {
			send(state, "set_username_key", serde_json::json!({ "key": new_key }));
		}
		Some(KeyChoice::Remove) => remove_key(state, parent),
		_ => {}
	}
}

fn remove_key(state: &Rc<RefCell<AppState>>, parent: &Dialog) {
	if confirm(
		parent,
		crate::i18n::tr(
			"Are you sure you want to remove your username key? Anyone who has your username will be able to message you.",
		),
		crate::i18n::tr("Remove Username Key"),
	) {
		send(state, "set_username_key", serde_json::json!({ "key": "" }));
	}
}

pub(crate) fn wire_settings_username(state: &Rc<RefCell<AppState>>, parts: &WindowParts) {
	let settings = parts.settings_dialog;

	let state_change = state.clone();
	settings.username_change_btn.on_click(move |_| {
		let (current, max_length, ws_tx) = {
			let s = state_change.borrow();
			(s.own_username.username.clone(), s.own_username.max_length, s.ws_tx.clone())
		};
		let store_state = state_change.clone();
		let saved = username::show_username_dialog(&settings.dialog, &current, max_length, ws_tx, move |d| {
			store_state.borrow_mut().username_dialog = d;
		});
		let Some(saved) = saved else { return };
		{
			let mut s = state_change.borrow_mut();
			s.own_username.username = saved.username.clone();
			s.own_username.state = "ACTIVE".to_string();
			let online = s.conn_online;
			let own = s.own_username.clone();
			drop(s);
			settings.show_own_username(&own, online);
		}
		let message = if saved.previous.is_empty() {
			crate::i18n::tr_fmt("Your username is now @{}.", &[&saved.username])
		} else {
			crate::i18n::tr_fmt("You changed your username to @{}.", &[&saved.username])
		};
		tell(&settings.dialog, &message);
		if saved.offer_key
			&& confirm(
				&settings.dialog,
				crate::i18n::tr(
					"Add a username key so only people who know it can message you by your username. Add one now?",
				),
				crate::i18n::tr("Username Key"),
			) {
			edit_key(&state_change, &settings.dialog);
		}
	});

	let state_delete = state.clone();
	settings.username_delete_btn.on_click(move |_| {
		let name = state_delete.borrow().own_username.username.clone();
		if confirm(
			&settings.dialog,
			&crate::i18n::tr_fmt(
				"Delete @{}? People who don't have your phone number saved won't be able to find you by it, and your username key will be removed too. Someone else may take this username.",
				&[&name],
			),
			crate::i18n::tr("Delete Username"),
		) {
			send(&state_delete, "set_username", serde_json::json!({ "username": "" }));
		}
	});

	let state_key = state.clone();
	settings.username_key_btn.on_click(move |_| edit_key(&state_key, &settings.dialog));

	let state_remove = state.clone();
	settings.username_key_remove_btn.on_click(move |_| remove_key(&state_remove, &settings.dialog));
}
