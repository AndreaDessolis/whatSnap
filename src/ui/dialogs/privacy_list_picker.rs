use std::{cell::RefCell, collections::HashSet, rc::Rc};

use wxdragon::prelude::*;

use crate::{
	Contact,
	ui::{
		contact_picker::contact_picker_label,
		dialog_look::{self, Field},
		theme,
	},
};

struct PickerState {
	all: Vec<(String, String)>,
	shown: Vec<String>,
	checked: HashSet<String>,
}

fn picker_rows(contacts: &[Contact], excluded: &[Contact]) -> (Vec<(String, String)>, HashSet<String>) {
	let mut rows: Vec<(String, String)> = Vec::new();
	let mut checked = HashSet::new();
	for person in excluded {
		let found =
			contacts.iter().find(|c| c.jid == person.jid || (!person.phone.is_empty() && c.phone == person.phone));
		let (jid, label) = match found {
			Some(c) => (c.jid.clone(), contact_picker_label(c)),
			None => (person.jid.clone(), contact_picker_label(person)),
		};
		if checked.insert(jid.clone()) {
			rows.push((jid, label));
		}
	}
	let rest = contacts.iter().filter(|c| !checked.contains(&c.jid));
	rows.extend(rest.map(|c| (c.jid.clone(), contact_picker_label(c))));
	(rows, checked)
}

pub fn pick_excluded_contacts(
	parent: &impl WxWidget,
	setting: &str,
	contacts: &[Contact],
	excluded: &[Contact],
) -> Option<Vec<String>> {
	let localized_setting = crate::i18n::tr_str(setting);
	let title = crate::i18n::tr_fmt("{}: My Contacts Except...", &[&localized_setting]);
	pick_contacts(parent, &title, crate::i18n::tr("Checked contacts won't be able to see it"), contacts, excluded)
}

pub struct PickerWords<'a> {
	pub search: &'a str,
	pub on: &'a str,
	pub off: &'a str,
	/// How many are checked: "No contacts excluded.", "1 contact excluded.", "{} contacts excluded."
	pub none: &'a str,
	pub one: &'a str,
	pub many: &'a str,
	pub require_one: Option<&'a str>,
}

const EXCLUDED: PickerWords<'static> = PickerWords {
	search: "Search contacts",
	on: "excluded",
	off: "not excluded",
	none: "No contacts excluded.",
	one: "1 contact excluded.",
	many: "{} contacts excluded.",
	require_one: None,
};

const SHARE_WITH: PickerWords<'static> = PickerWords {
	search: "Search contacts",
	on: "included",
	off: "not included",
	none: "No contacts selected.",
	one: "1 contact selected.",
	many: "{} contacts selected.",
	require_one: Some("Choose at least one contact to share with."),
};

pub fn pick_contacts(
	parent: &impl WxWidget,
	title: &str,
	hint: &str,
	contacts: &[Contact],
	listed: &[Contact],
) -> Option<Vec<String>> {
	pick_with(parent, title, hint, contacts, listed, &EXCLUDED)
}

pub fn pick_share_contacts(
	parent: &impl WxWidget,
	title: &str,
	hint: &str,
	contacts: &[Contact],
	listed: &[Contact],
) -> Option<Vec<String>> {
	pick_with(parent, title, hint, contacts, listed, &SHARE_WITH)
}

pub fn pick_with(
	parent: &impl WxWidget,
	title: &str,
	hint: &str,
	contacts: &[Contact],
	listed: &[Contact],
	words: &PickerWords,
) -> Option<Vec<String>> {
	let excluded = listed;
	let dialog = Dialog::builder(parent, title)
		.with_size(440, 560)
		.with_style(DialogStyle::DefaultDialogStyle | DialogStyle::ResizeBorder)
		.build();
	theme::style_content(&dialog);
	let panel = Panel::builder(&dialog).build();
	theme::style_content(&panel);
	let sizer = BoxSizer::builder(Orientation::Vertical).build();

	let search_label = StaticText::builder(&panel).with_label(&crate::i18n::tr_str(words.search)).build();
	theme::style_muted_label(&search_label);
	sizer.add(&search_label, 0, SizerFlag::Left | SizerFlag::Top, 10);
	let search_field = TextCtrl::builder(&panel).with_style(dialog_look::field_style(TextCtrlStyle::Default)).build();
	dialog_look::add_field(&sizer, &search_field, Field::Search, 0);

	let list_label = StaticText::builder(&panel).with_label(&crate::i18n::tr_str(hint)).build();
	theme::style_muted_label(&list_label);
	list_label.wrap(400);
	sizer.add(&list_label, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);
	let list = CheckListBox::builder(&panel).build();
	list.set_font(&theme::Fonts::body());
	sizer.add(&list, 1, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);

	let select_all = CheckBox::builder(&panel).with_label(crate::i18n::tr("Select all")).build();
	dialog_look::switch(&select_all, theme::Palette::CONTENT_BG());
	sizer.add(&select_all, 0, SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Top, 10);

	let announcer = StaticText::builder(&panel).with_label("").build();
	live_region::set_live_region(&announcer);
	theme::style_muted_label(&announcer);
	sizer.add(&announcer, 0, SizerFlag::Left | SizerFlag::Top, 10);

	let btn_sizer = BoxSizer::builder(Orientation::Horizontal).build();
	let done_btn = Button::builder(&panel).with_id(ID_OK).with_label(crate::i18n::tr("Done")).build();
	dialog_look::pill_button(&done_btn, true, theme::Palette::CONTENT_BG());
	let cancel_btn = Button::builder(&panel).with_id(ID_CANCEL).with_label(crate::i18n::tr("Cancel")).build();
	dialog_look::pill_button(&cancel_btn, false, theme::Palette::CONTENT_BG());
	btn_sizer.add(&done_btn, 0, SizerFlag::Right, 8);
	btn_sizer.add_stretch_spacer(1);
	btn_sizer.add(&cancel_btn, 0, SizerFlag::empty(), 0);
	sizer.add_sizer(&btn_sizer, 0, SizerFlag::Expand | SizerFlag::All, 12);
	panel.set_sizer(sizer, true);
	dialog_look::paint_fields(&panel, &[(search_field, Field::Search)]);
	let outer = BoxSizer::builder(Orientation::Vertical).build();
	outer.add(&panel, 1, SizerFlag::Expand, 0);
	dialog.set_sizer(outer, true);
	dialog.center();

	let (all, checked) = picker_rows(contacts, excluded);
	let state = Rc::new(RefCell::new(PickerState { shown: Vec::new(), all, checked }));
	let state_rows = state.clone();
	dialog_look::contact_check_rows(&list, move |index| {
		state_rows.try_borrow().ok().and_then(|s| s.shown.get(index).cloned())
	});
	fn sync_select_all(select_all: CheckBox, s: &PickerState) {
		let all_shown_checked = !s.shown.is_empty() && s.shown.iter().all(|jid| s.checked.contains(jid));
		select_all.set_value(all_shown_checked);
	}
	let fill = {
		let state = state.clone();
		move |query: &str| {
			let mut s = state.borrow_mut();
			let shown: Vec<(String, String)> = s
				.all
				.iter()
				.filter(|(_, label)| query.is_empty() || label.to_lowercase().contains(query))
				.cloned()
				.collect();
			list.freeze();
			list.clear();
			for (_, label) in &shown {
				list.append(label);
			}
			for (idx, (jid, _)) in shown.iter().enumerate() {
				if s.checked.contains(jid) {
					list.check(idx as u32, true);
				}
			}
			if !shown.is_empty() {
				list.set_selection(0, true);
			}
			list.thaw();
			s.shown = shown.into_iter().map(|(jid, _)| jid).collect();
			sync_select_all(select_all, &s);
			s.shown.len()
		}
	};
	fill("");
	let counts = (
		crate::i18n::tr_str(words.on),
		crate::i18n::tr_str(words.none),
		crate::i18n::tr_str(words.one),
		crate::i18n::tr_str(words.many),
	);
	crate::platform::announce::announce(announcer, &counted(&counts, state.borrow().checked.len()));

	// Rebuilt only once typing pauses, as in the other contact pickers:
	// rebuilding a check list per keystroke leaves NVDA querying rows that
	// no longer exist.
	let search_timer = Rc::new(Timer::new(&dialog));
	let state_search = state.clone();
	let search_words = counts.clone();
	search_timer.on_tick(move |_| {
		let query = search_field.get_value().to_lowercase().trim().to_string();
		let shown = fill(&query);
		let count = state_search.borrow().checked.len();
		let msg = crate::i18n::tr_fmt("{} shown. {}", &[&shown, &counted(&search_words, count)]);
		crate::platform::announce::announce(announcer, &msg);
	});
	let timer_for_typing = search_timer.clone();
	search_field.on_text_changed(move |_| {
		timer_for_typing.stop();
		timer_for_typing.start(250, true);
	});

	let state_toggle = state.clone();
	let counts_all = counts.clone();
	let toggle_words = counts;
	let off = crate::i18n::tr_str(words.off);
	list.on_toggled(move |event| {
		let Some(idx) = event.get_selection() else { return };
		let mut s = state_toggle.borrow_mut();
		let Some(jid) = s.shown.get(idx as usize).cloned() else { return };
		let label = list.get_string(idx as usize).unwrap_or_default();
		let now = if list.is_checked(idx) {
			s.checked.insert(jid);
			toggle_words.0.as_str()
		} else {
			s.checked.remove(&jid);
			off.as_str()
		};
		sync_select_all(select_all, &s);
		crate::platform::announce::announce(
			announcer,
			&format!("{}: {}. {}", label, now, counted(&toggle_words, s.checked.len())),
		);
	});

	let state_all = state.clone();
	let all_words = counts_all;
	select_all.on_toggled(move |event| {
		let on = event.is_checked();
		let mut s = state_all.borrow_mut();
		let shown = s.shown.clone();
		for (idx, jid) in shown.iter().enumerate() {
			list.check(idx as u32, on);
			if on {
				s.checked.insert(jid.clone());
			} else {
				s.checked.remove(jid);
			}
		}
		crate::platform::announce::announce(announcer, &counted(&all_words, s.checked.len()));
	});

	crate::ui::keys::escape_cancels_anywhere(dialog);

	let state_done = state.clone();
	let require_one = words.require_one.map(crate::i18n::tr_str);
	done_btn.on_click(move |_| {
		if let Some(message) = &require_one
			&& state_done.borrow().checked.is_empty()
		{
			crate::platform::announce::announce(announcer, message);
			return;
		}
		dialog.end_modal(ID_OK);
	});
	cancel_btn.on_click(move |_| dialog.end_modal(ID_CANCEL));

	search_field.set_focus();
	let result = dialog.show_modal();
	let chosen = (result == ID_OK).then(|| {
		let s = state.borrow();
		s.all.iter().filter(|(jid, _)| s.checked.contains(jid)).map(|(jid, _)| jid.clone()).collect()
	});
	search_timer.stop();
	// A dialog built per use must be destroyed, or it and every closure bound
	// to it live on hidden.
	dialog.destroy();
	chosen
}

fn counted((_, none, one, many): &(String, String, String, String), count: usize) -> String {
	match count {
		0 => none.clone(),
		1 => one.clone(),
		n => many.replacen("{}", &n.to_string(), 1),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn contact(jid: &str, name: &str, phone: &str) -> Contact {
		Contact {
			jid: jid.to_string(),
			name: name.to_string(),
			phone: phone.to_string(),
			saved: true,
			about: String::new(),
			is_business: false,
		}
	}

	#[test]
	fn excluded_people_match_contacts_by_jid_or_phone() {
		let contacts = vec![
			contact("911@s.whatsapp.net", "Asha", "911"),
			contact("5@lid", "Ravi", "915"),
			contact("916@s.whatsapp.net", "Meena", "916"),
		];
		let excluded = vec![
			contact("911@s.whatsapp.net", "", "911"),
			contact("915@s.whatsapp.net", "", "915"),
			contact("9@lid", "", ""),
		];
		let (rows, checked) = picker_rows(&contacts, &excluded);
		assert_eq!(rows.len(), 4);
		assert_eq!(rows[2].0, "9@lid");
		assert_eq!(rows[3].0, "916@s.whatsapp.net");
		let want: HashSet<String> = ["911@s.whatsapp.net", "5@lid", "9@lid"].iter().map(|s| s.to_string()).collect();
		assert_eq!(checked, want);
	}
}
