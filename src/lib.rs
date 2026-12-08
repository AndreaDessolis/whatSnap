pub mod countries;
pub mod i18n;
pub mod local_time;
pub mod markdown;
pub mod phone;
mod phone_data;
pub mod search;
pub use local_time::{Date, LocalTime};
pub use markdown::{StyledSpan, TextStyle, coalesce_spans, parse_markdown_spans, strip_markdown_for_speech};

static CLOCK_24H: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static REACTION_SPEECH_STYLE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReactionSpeechStyle {
	#[default]
	Auto,
	Summary,
	Detailed,
}

pub fn set_reaction_speech_style(style: ReactionSpeechStyle) {
	let v = match style {
		ReactionSpeechStyle::Auto => 0,
		ReactionSpeechStyle::Summary => 1,
		ReactionSpeechStyle::Detailed => 2,
	};
	REACTION_SPEECH_STYLE.store(v, std::sync::atomic::Ordering::Relaxed);
}

pub fn reaction_speech_style() -> ReactionSpeechStyle {
	match REACTION_SPEECH_STYLE.load(std::sync::atomic::Ordering::Relaxed) {
		1 => ReactionSpeechStyle::Summary,
		2 => ReactionSpeechStyle::Detailed,
		_ => ReactionSpeechStyle::Auto,
	}
}

/// Follows the phone's 24-hour clock setting (WhatsApp's time_format app
/// state, as WA Web's setIs24Hour); None leaves it to the language.
pub fn set_clock_24h(on: Option<bool>) {
	let v = match on {
		None => 0,
		Some(false) => 1,
		Some(true) => 2,
	};
	CLOCK_24H.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// strftime pattern for a message time of day.
pub fn clock_format() -> &'static str {
	let localized = i18n::tr("%I:%M %p");
	match CLOCK_24H.load(std::sync::atomic::Ordering::Relaxed) {
		2 => "%H:%M",
		1 if !localized.contains("%p") => "%I:%M %p",
		_ => localized,
	}
}

fn is_placeholder_name(name: &str) -> bool {
	name.is_empty() || name == "[]"
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq)]
pub struct ChatReaction {
	#[serde(rename = "reactorJid", alias = "reactor_jid", alias = "reactor", default)]
	pub reactor_jid: String,
	#[serde(rename = "reactorName", alias = "reactor_name", default)]
	pub reactor_name: String,
	#[serde(default)]
	pub emoji: String,
	#[serde(default)]
	pub timestamp: i64,
}

impl ChatReaction {
	pub fn is_own(&self) -> bool {
		self.reactor_name == "me" || self.reactor_name == "You" || self.reactor_jid == "me"
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactionPerson {
	pub jid: String,
	pub name: String,
	pub is_me: bool,
	pub timestamp: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactionGroup {
	pub emoji: String,
	pub count: usize,
	pub reacted_by_me: bool,
	pub reactors: Vec<ReactionPerson>,
}

pub fn reactor_label_for(r: &ChatReaction) -> String {
	if r.is_own() {
		i18n::tr("You").to_string()
	} else if !is_placeholder_name(&r.reactor_name) && !r.reactor_name.contains('@') {
		r.reactor_name.clone()
	} else if !r.reactor_jid.is_empty() {
		let user = r.reactor_jid.split('@').next().unwrap_or(r.reactor_jid.as_str());
		let user = user.split(':').next().unwrap_or(user);
		if !user.is_empty() && user.bytes().all(|b| b.is_ascii_digit()) {
			phone::format_international(user).unwrap_or_else(|| format!("+{user}"))
		} else if !user.is_empty() {
			user.to_string()
		} else {
			i18n::tr("Contact").to_string()
		}
	} else {
		i18n::tr("Contact").to_string()
	}
}

pub fn my_reaction_in(reactions: &[ChatReaction]) -> Option<String> {
	reactions.iter().find(|r| r.is_own() && !r.emoji.is_empty()).map(|r| r.emoji.clone())
}

pub fn reaction_time_label(timestamp: i64) -> Option<String> {
	LocalTime::from_unix(timestamp).filter(|_| timestamp > 0).map(time_or_day)
}

pub fn group_reactions(reactions: &[ChatReaction]) -> Vec<ReactionGroup> {
	let mut groups: Vec<ReactionGroup> = Vec::new();
	for r in reactions.iter().filter(|r| !r.emoji.is_empty()) {
		let is_me = r.is_own();
		let person =
			ReactionPerson { jid: r.reactor_jid.clone(), name: reactor_label_for(r), is_me, timestamp: r.timestamp };
		match groups.iter_mut().find(|g| g.emoji == r.emoji) {
			Some(g) => {
				g.count += 1;
				g.reacted_by_me |= is_me;
				g.reactors.push(person);
			}
			None => {
				groups.push(ReactionGroup {
					emoji: r.emoji.clone(),
					count: 1,
					reacted_by_me: is_me,
					reactors: vec![person],
				});
			}
		}
	}
	for g in &mut groups {
		g.reactors.sort_by(|a, b| {
			b.is_me.cmp(&a.is_me).then_with(|| b.timestamp.cmp(&a.timestamp)).then_with(|| a.name.cmp(&b.name))
		});
	}
	groups.sort_by(|a, b| {
		b.count.cmp(&a.count).then_with(|| b.reacted_by_me.cmp(&a.reacted_by_me)).then_with(|| a.emoji.cmp(&b.emoji))
	});
	groups
}

/// How many reactions the message line reads before "and N more".
pub const SPOKEN_REACTIONS: usize = 5;

fn more_reactions_text(more: usize) -> String {
	match more {
		0 => String::new(),
		1 => i18n::tr(", and 1 more reaction").to_string(),
		n => i18n::tr_fmt(", and {} more reactions", &[&n]),
	}
}

pub fn reactions_text_for(reactions: &[ChatReaction], is_group: bool) -> String {
	reactions_text_in_style(reactions, is_group, reaction_speech_style())
}

fn reactions_text_in_style(reactions: &[ChatReaction], is_group: bool, style: ReactionSpeechStyle) -> String {
	let active: Vec<&ChatReaction> = reactions.iter().filter(|r| !r.emoji.is_empty()).collect();
	if active.is_empty() {
		return String::new();
	}
	let use_summary = match style {
		ReactionSpeechStyle::Summary => true,
		ReactionSpeechStyle::Detailed => false,
		ReactionSpeechStyle::Auto => is_group && active.len() > 3,
	};
	if !use_summary {
		let items: Vec<String> = active
			.iter()
			.take(SPOKEN_REACTIONS)
			.map(|r| i18n::tr_fmt("{} reacted with {}", &[&reactor_label_for(r), &r.emoji]))
			.collect();
		return format!(", {}{}", items.join(", "), more_reactions_text(active.len().saturating_sub(SPOKEN_REACTIONS)));
	}
	let groups = group_reactions(reactions);
	let counts: Vec<String> = groups
		.iter()
		.take(SPOKEN_REACTIONS)
		.map(|g| {
			if g.reacted_by_me {
				i18n::tr_fmt("{} {} including you", &[&g.emoji, &g.count])
			} else {
				format!("{} {}", g.emoji, g.count)
			}
		})
		.collect();
	let more: usize = groups.iter().skip(SPOKEN_REACTIONS).map(|g| g.count).sum();
	format!("{}{}", i18n::tr_fmt(", reactions: {}", &[&counts.join(", ")]), more_reactions_text(more))
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct ChatMessage {
	pub id: String,
	pub text: String,
	pub timestamp: i64,
	#[serde(rename = "fromMe", alias = "from_me", default)]
	pub from_me: bool,
	#[serde(rename = "senderJid", alias = "sender_jid", default)]
	pub sender_jid: String,
	#[serde(rename = "senderName", alias = "sender_name", default)]
	pub sender_name: String,
	#[serde(rename = "isAudio", alias = "is_audio", default)]
	pub is_audio: bool,
	#[serde(default)]
	pub is_date_divider: bool,
	#[serde(default)]
	pub is_unread_divider: bool,
	#[serde(rename = "isDeleted", alias = "is_deleted", default)]
	pub is_deleted: bool,
	#[serde(rename = "isEdited", alias = "is_edited", default)]
	pub is_edited: bool,
	#[serde(default)]
	pub starred: bool,
	#[serde(default)]
	pub status: String,
	#[serde(rename = "editedAt", alias = "edited_at", default)]
	pub edited_at: i64,
	#[serde(rename = "sentAt", alias = "sent_at", default)]
	pub sent_at: i64,
	#[serde(rename = "deliveredAt", alias = "delivered_at", default)]
	pub delivered_at: i64,
	#[serde(rename = "readAt", alias = "read_at", default)]
	pub read_at: i64,
	#[serde(rename = "playedAt", alias = "played_at", default)]
	pub played_at: i64,
	#[serde(default)]
	pub reactions: Vec<ChatReaction>,
	#[serde(rename = "quotedId", alias = "quoted_id", default)]
	pub quoted_id: String,
	#[serde(rename = "quotedText", alias = "quoted_text", default)]
	pub quoted_text: String,
	#[serde(rename = "quotedSender", alias = "quoted_sender", default)]
	pub quoted_sender: String,
	#[serde(rename = "mediaType", alias = "media_type", default)]
	pub media_type: String,
	#[serde(rename = "mediaMimetype", alias = "media_mimetype", default)]
	pub media_mimetype: String,
	#[serde(rename = "mediaFilename", alias = "media_filename", default)]
	pub media_filename: String,
	#[serde(rename = "mediaPath", alias = "media_path", default)]
	pub media_path: String,
	#[serde(rename = "mediaSize", alias = "media_size", default)]
	pub media_size: i64,
	#[serde(rename = "albumId", alias = "album_id", default)]
	pub album_id: String,
	#[serde(rename = "pollResults", alias = "poll_results", default)]
	pub poll_results: String,
	/// Where a received location or live location opens (Google Maps, as in
	/// WA Web), empty for other messages.
	#[serde(rename = "mapsUrl", alias = "maps_url", default)]
	pub maps_url: String,
	/// The preview a text message carries for its link (title, description
	/// and the link text it is for), as WA Web's link card shows it.
	#[serde(rename = "linkTitle", default)]
	pub link_title: String,
	#[serde(rename = "linkDescription", default)]
	pub link_description: String,
	#[serde(rename = "linkUrl", default)]
	pub link_url: String,
	#[serde(rename = "channelStats", alias = "channel_stats", default)]
	pub channel_stats: String,
	#[serde(rename = "channelPinned", default)]
	pub channel_pinned: bool,
	#[serde(default)]
	pub pinned: bool,
	#[serde(default)]
	pub kept: bool,
	#[serde(default)]
	pub expiring: bool,
	#[serde(default)]
	pub sticker_favorite: bool,
}

pub fn format_file_size(bytes: i64) -> Option<String> {
	if bytes <= 0 {
		return None;
	}
	const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
	let mut size = bytes as f64;
	let mut unit = 0;
	while size >= 1000.0 && unit < UNITS.len() - 1 {
		size /= 1000.0;
		unit += 1;
	}
	Some(if unit == 0 { i18n::tr_fmt("{} bytes", &[&bytes]) } else { format!("{:.1} {}", size, UNITS[unit]) })
}

pub fn format_date_divider_label(local_dt: LocalTime) -> String {
	let day = local_dt.date();
	let today = LocalTime::now().date();
	if day == today {
		i18n::tr("Today").to_string()
	} else if day == today.add_days(-1) {
		i18n::tr("Yesterday").to_string()
	} else {
		// The order of day, month and year comes from the po file too.
		local_dt.format(i18n::tr("%A, %B %e, %Y")).replace("  ", " ")
	}
}

/// "Today" or "Yesterday" for those two days, otherwise `other`'s format of
/// the date.
pub fn day_name(local_dt: LocalTime, other: &str) -> String {
	let day = local_dt.date();
	let today = LocalTime::now().date();
	if day == today {
		i18n::tr("Today").to_string()
	} else if day == today.add_days(-1) {
		i18n::tr("Yesterday").to_string()
	} else {
		local_dt.format(other).replace("  ", " ")
	}
}

/// "today at 9:05 PM", "yesterday at 9:05 PM" or "Mar 2 at 9:05 PM", for
/// times read inside a sentence.
pub fn day_and_time(local_dt: LocalTime) -> String {
	let time = local_dt.format(i18n::tr("%l:%M %p")).trim().to_string();
	let day = day_name(local_dt, i18n::tr("%b %e"));
	// "Today" and "Yesterday" sit inside the sentence, so they go lowercase.
	let today = LocalTime::now().date();
	let named_day = local_dt.date() == today || local_dt.date() == today.add_days(-1);
	let day = if named_day { day.to_lowercase() } else { day };
	i18n::tr_fmt("{} at {}", &[&day, &time])
}

/// Just the time for today, otherwise [`day_and_time`].
pub fn time_or_day(local_dt: LocalTime) -> String {
	if local_dt.date() == LocalTime::now().date() { local_dt.format(clock_format()) } else { day_and_time(local_dt) }
}

/// Calendar-day key for a timestamp, used to decide whether two messages need
/// a date divider between them. Independent of `format_date_divider_label`'s
/// "Today"/"Yesterday" wording so that changes to the label never affect the
/// same-day comparison.
pub fn date_key(local_dt: LocalTime) -> Date {
	local_dt.date()
}

pub fn friendly_preview_text(text: &str) -> String {
	if text.starts_with("[Voice Message]") {
		return i18n::tr("Voice message").to_string();
	}
	if text.starts_with("[Audio]") {
		return i18n::tr("Audio").to_string();
	}
	for tag in ["[Image]", "[Photo]"] {
		if let Some(rest) = text.strip_prefix(tag) {
			let rest = rest.trim();
			let photo = i18n::tr("Photo");
			return if rest.is_empty() { photo.to_string() } else { format!("{photo}: {rest}") };
		}
	}
	if let Some(rest) = text.strip_prefix("[Video] GIF") {
		let rest = rest.trim_start_matches([':', '.', ' ']);
		return if rest.is_empty() { "GIF".to_string() } else { format!("GIF: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Video]") {
		let rest = rest.trim();
		let video = i18n::tr("Video");
		return if rest.is_empty() { video.to_string() } else { format!("{video}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Document]") {
		let rest = rest.trim();
		let doc = i18n::tr("Document");
		return if rest.is_empty() { doc.to_string() } else { format!("{doc}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Live Location]") {
		let rest = rest.trim();
		let loc = i18n::tr("Live location");
		return if rest.is_empty() { loc.to_string() } else { format!("{loc}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Location]") {
		let rest = rest.trim();
		let loc = i18n::tr("Location");
		return if rest.is_empty() { loc.to_string() } else { format!("{loc}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Contact]") {
		let rest = rest.trim();
		let contact = i18n::tr("Contact");
		return if rest.is_empty() { contact.to_string() } else { format!("{contact}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Poll]") {
		let rest = rest.trim();
		let poll = i18n::tr("Poll");
		let translated = i18n::translate_rich_message_text(rest);
		return if translated.is_empty() { poll.to_string() } else { format!("{poll}: {translated}") };
	}
	if let Some(rest) = text.strip_prefix("[Sticker]") {
		let rest = rest.trim();
		let (sticker, rest) = match rest.strip_prefix(SOUND_STICKER_MARK) {
			Some(after) => (i18n::tr("Sound sticker"), after.trim()),
			None => (i18n::tr("Sticker"), rest),
		};
		return if rest.is_empty() { sticker.to_string() } else { format!("{sticker}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Music]") {
		let rest = rest.trim();
		let music = i18n::tr("Music");
		return if rest.is_empty() { music.to_string() } else { format!("{music}: {rest}") };
	}
	if let Some(rest) = text.strip_prefix("[Quiz]") {
		let rest = rest.trim();
		let quiz = i18n::tr("Quiz");
		let translated = i18n::translate_rich_message_text(rest);
		return if translated.is_empty() { quiz.to_string() } else { format!("{quiz}: {translated}") };
	}
	match text {
		"[Message deleted]" | "[You deleted this message]" | "[This message was deleted]" => {
			i18n::tr("This message was deleted").to_string()
		}
		"[Unsupported Message]" => {
			if i18n::is_indonesian() {
				"Pesan belum didukung".to_string()
			} else {
				i18n::tr("Message").to_string()
			}
		}
		// Shown without *bold* / _italic_ markers, like WhatsApp Web's
		// previews and notifications.
		_ if text.starts_with('[') => strip_markdown_for_speech(&i18n::translate_rich_message_text(text)),
		_ => strip_markdown_for_speech(text),
	}
}

impl ChatMessage {
	pub fn is_document(&self) -> bool {
		self.media_type == "document" || self.text.starts_with("[Document]")
	}

	pub fn is_system(&self) -> bool {
		self.media_type == "system"
	}

	pub fn is_unreadable(&self) -> bool {
		!self.from_me && !self.is_date_divider && self.text == "[Unsupported Message]"
	}

	pub fn is_poll(&self) -> bool {
		self.text.starts_with("[Poll]") || self.text.starts_with("[Quiz]")
	}

	pub fn is_event(&self) -> bool {
		self.text.starts_with("[Event]")
	}

	pub fn has_business_options(&self) -> bool {
		!self.from_me
			&& !self.is_deleted
			&& self.text.lines().any(|line| line.starts_with("Buttons: ") || line.starts_with("Menu: "))
	}

	pub fn is_order(&self) -> bool {
		!self.is_deleted && self.text.starts_with("[Order]")
	}

	pub fn is_product(&self) -> bool {
		!self.is_deleted && self.text.starts_with("[Product]")
	}

	pub fn is_voice(&self) -> bool {
		self.is_audio || self.text.starts_with("[Voice Message]") || self.text.starts_with("[Audio]")
	}

	/// How long after sending WhatsApp's own apps let you start an edit
	/// (`message_edit_client_entry_point_limit_seconds`, default 900). Others
	/// still accept an edit for 20 minutes
	/// (`message_edit_window_duration_seconds`), which whatsmeow's own
	/// `EditWindow` documents, so starting at the 15 minute mark always
	/// leaves room for a slow send. Channel posts get 30 days.
	pub const EDIT_WINDOW_SECS: i64 = 15 * 60;
	pub const CHANNEL_EDIT_WINDOW_SECS: i64 = 30 * 24 * 60 * 60;

	/// Whether this message can still be edited: ours, not deleted, not a
	/// voice message (WhatsApp never allows editing those), and sent less
	/// than the edit window ago. `now` is the caller's own unix-seconds
	/// clock reading, so every call site in one pass agrees on "now" instead
	/// of each computing it separately.
	pub fn is_editable(&self, now: i64, in_channel: bool) -> bool {
		let window = if in_channel { Self::CHANNEL_EDIT_WINDOW_SECS } else { Self::EDIT_WINDOW_SECS };
		self.from_me
			&& !self.is_deleted
			&& !self.is_voice()
			&& !self.is_system()
			&& !self.is_call()
			&& self.edit_text().is_some()
			&& (now - self.timestamp) < window
	}

	/// The text an edit starts from: a plain message's text, or the caption
	/// of a photo, video or document. WhatsApp Web only edits captions that
	/// aren't empty, so media without one has nothing to edit.
	pub fn edit_text(&self) -> Option<&str> {
		if self.media_type.is_empty() {
			return (!self.text.starts_with('[')).then_some(self.text.as_str());
		}
		let caption = match self.media_type.as_str() {
			"image" => ["[Image] ", "[Photo] "].iter().find_map(|tag| self.text.strip_prefix(tag))?,
			"video" if !self.text.starts_with("[Video] GIF") => self.text.strip_prefix("[Video] ")?,
			"document" if !self.media_filename.is_empty() => {
				self.text.strip_prefix("[Document] ")?.strip_prefix(self.media_filename.as_str())?.strip_prefix(": ")?
			}
			_ => return None,
		};
		(!caption.is_empty()).then_some(caption)
	}

	pub const DELETE_FOR_EVERYONE_WINDOW_SECS: i64 = 60 * 60 * 60;

	pub fn is_delete_for_everyone_eligible(&self, now: i64) -> bool {
		self.from_me && !self.is_deleted && (now - self.timestamp) < Self::DELETE_FOR_EVERYONE_WINDOW_SECS
	}

	pub fn is_call(&self) -> bool {
		self.media_type == "call"
	}

	pub fn is_photo_or_video(&self) -> bool {
		!self.is_voice()
			&& (self.media_type == "image"
				|| self.media_type == "video"
				|| self.text.starts_with("[Photo]")
				|| self.text.starts_with("[Image]")
				|| self.text.starts_with("[Video]"))
	}

	/// The first URL-looking word in the message text, if any. Used to
	/// populate the Links tab; messages whose text is a backend placeholder
	/// (e.g. "[Document] file.pdf") never count as links.
	pub fn first_link(&self) -> Option<String> {
		if self.text.starts_with('[') {
			return None;
		}
		self.text.split_whitespace().find_map(|word| {
			let lower = word.to_lowercase();
			if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("www.") {
				Some(word.trim_matches(|c: char| ".,;:!?()'\"".contains(c)).to_string())
			} else {
				None
			}
		})
	}

	/// The first phone-number-looking run of text in the message, if any.
	/// Returns (matched substring as it appeared in the text, digits-only
	/// form suitable for building a `<digits>@s.whatsapp.net` JID). Runs are
	/// validated against libphonenumber's metadata (see phone.rs) so things
	/// like order numbers or dates don't false-positive.
	/// The http and https links in the text, without trailing punctuation,
	/// in order.
	pub fn links(&self) -> Vec<String> {
		let text = &self.text;
		let mut urls = Vec::new();
		let mut start = 0;
		while let Some(found) = text[start..].find("http") {
			let at = start + found;
			let rest = &text[at..];
			if !(rest.starts_with("http://") || rest.starts_with("https://")) {
				start = at + 4;
				continue;
			}
			let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
			let url = rest[..len].trim_end_matches(|c: char| c.is_ascii_punctuation());
			if url.len() > "https://".len() {
				urls.push(url.to_string());
			}
			start = at + len;
		}
		urls
	}

	/// What a link of this message reads as when it has focus: the link
	/// preview's title and description first, then the link itself.
	pub fn link_label(&self, url: &str) -> String {
		let has_preview = !(self.link_title.is_empty() && self.link_description.is_empty());
		if !has_preview || !(same_link(url, &self.link_url) || self.links().len() == 1) {
			return url.to_string();
		}
		let mut parts: Vec<String> = Vec::with_capacity(2);
		for part in [self.link_title.as_str(), self.link_description.as_str()] {
			let part = clip_chars(part.trim(), 300);
			if !part.is_empty() && !parts.contains(&part) {
				parts.push(part);
			}
		}
		let mut label = String::new();
		for part in parts {
			label.push_str(&part);
			if !part.ends_with(['.', '!', '?', '…']) {
				label.push('.');
			}
			label.push(' ');
		}
		label + url
	}

	pub fn first_phone_number(&self) -> Option<(String, String)> {
		if self.text.starts_with('[') {
			return None;
		}
		let chars: Vec<char> = self.text.chars().collect();
		let n = chars.len();
		let mut i = 0;
		while i < n {
			let c = chars[i];
			if (c == '+' || c.is_ascii_digit()) && (i == 0 || !chars[i - 1].is_alphanumeric()) {
				let start = i;
				let mut j = i;
				let mut digit_count = 0usize;
				let mut end = i;
				while j < n {
					let cj = chars[j];
					if cj.is_ascii_digit() {
						digit_count += 1;
						j += 1;
						end = j;
					} else if cj == '+' || cj == '-' || cj == '(' || cj == ')' || cj == '.' {
						j += 1;
					} else if cj == ' ' {
						let mut k = j + 1;
						while k < n && chars[k] == ' ' {
							k += 1;
						}
						if k < n && chars[k].is_ascii_digit() {
							j = k;
						} else {
							break;
						}
					} else {
						break;
					}
				}
				if (8..=15).contains(&digit_count) {
					let candidate: String = chars[start..end].iter().collect();
					let digits: String = candidate.chars().filter(|c| c.is_ascii_digit()).collect();
					if let Some(digits) = phone::valid_digits(&digits) {
						return Some((candidate, digits));
					}
				}
				i = j.max(i + 1);
				continue;
			}
			i += 1;
		}
		None
	}

	pub fn is_media_downloaded(&self) -> bool {
		!self.media_path.is_empty() && std::path::Path::new(&self.media_path).exists()
	}

	pub fn sanitize_filename(filename: &str) -> String {
		filename
			.replace(".x-python", ".py")
			.replace(".x-script.python", ".py")
			.replace(".x-shellscript", ".sh")
			.replace(".x-c", ".c")
			.replace(".x-c++", ".cpp")
			.replace(".x-ruby", ".rb")
			.replace(".x-perl", ".pl")
			.replace(".x-php", ".php")
	}

	pub fn display_filename(&self) -> String {
		let raw = if !self.media_filename.is_empty() {
			self.media_filename.clone()
		} else if let Some(rest) = self.text.strip_prefix("[Document]") {
			let rest = rest.trim();
			let name = rest.split(": ").next().unwrap_or(rest).trim();
			if !name.is_empty() { name.to_string() } else { format!("{}.bin", self.id) }
		} else {
			let mut ext = if !self.media_path.is_empty() {
				std::path::Path::new(&self.media_path).extension().and_then(|e| e.to_str()).unwrap_or("").to_string()
			} else {
				"".to_string()
			};

			if ext.is_empty() || ext == "bin" {
				if self.media_mimetype.contains("jpeg") || self.media_mimetype.contains("jpg") {
					ext = "jpg".to_string();
				} else if self.media_mimetype.contains("png") {
					ext = "png".to_string();
				} else if self.media_mimetype.contains("webp") {
					ext = "webp".to_string();
				} else if self.media_mimetype.contains("mp4") {
					ext = "mp4".to_string();
				} else if self.media_mimetype.contains("ogg") {
					ext = "ogg".to_string();
				} else if self.media_mimetype.contains("mp3") || self.media_mimetype.contains("mpeg") {
					ext = "mp3".to_string();
				} else if self.media_mimetype.contains("pdf") {
					ext = "pdf".to_string();
				} else {
					ext = match self.media_type.as_str() {
						"image" => "jpg",
						"video" => "mp4",
						"voice" => "ogg",
						"audio" => "mp3",
						"sticker" => "webp",
						_ => "bin",
					}
					.to_string();
				}
			}

			let prefix = match self.media_type.as_str() {
				"image" => "WhatsApp Image",
				"video" => "WhatsApp Video",
				"voice" => "WhatsApp PTT",
				"audio" => "WhatsApp Audio",
				_ => "WhatsApp File",
			};

			let mut time_str = String::new();
			if self.timestamp > 0
				&& let Some(local_datetime) = LocalTime::from_unix(self.timestamp)
			{
				time_str = local_datetime.format(" %Y-%m-%d at %H.%M.%S");
			}

			if time_str.is_empty() {
				format!("{} {}.{}", prefix, self.id, ext)
			} else {
				format!("{}{}.{}", prefix, time_str, ext)
			}
		};
		Self::sanitize_filename(&raw)
	}

	/// Just the message's own content - no sender name, timestamp, status,
	/// reply-quote, or reaction suffixes. `format_display` builds its `body`
	/// from this; it's also what a Shift+Enter "view/copy this message"
	/// dialog should show, since a screen reader review field is for reading
	/// the message that was sent, not repeating everything the row already
	/// announced around it.
	pub fn body_text(&self) -> String {
		let is_deleted = self.is_deleted
			|| self.text == "[You deleted this message]"
			|| self.text == "[This message was deleted]"
			|| self.text == "You deleted this message"
			|| self.text == "This message was deleted";
		if is_deleted {
			return i18n::tr("This message was deleted").to_string();
		}

		let is_voice = self.is_audio || self.text.starts_with("[Voice Message]") || self.text.starts_with("[Audio]");
		if is_voice {
			let prefix = if self.text.starts_with("[Audio]") { i18n::tr("Audio") } else { i18n::tr("Voice message") };
			let tag = if self.text.starts_with("[Audio]") { "[Audio]" } else { "[Voice Message]" };

			if self.text == tag || self.text.is_empty() {
				prefix.to_string()
			} else if self.text.starts_with(tag) {
				let rest = self.text[tag.len()..].trim();
				if rest.is_empty() {
					prefix.to_string()
				} else if rest.starts_with('(') && rest.ends_with(')') {
					format!("{prefix} {}{}", i18n::tr("Duration: "), &rest[1..rest.len() - 1])
				} else {
					format!("{prefix} {rest}")
				}
			} else {
				self.text.clone()
			}
		} else if self.text.is_empty() {
			if self.is_document() || self.media_type == "document" {
				format!("{}: {}", i18n::tr("Document"), self.display_filename())
			} else {
				"[Media]".to_string()
			}
		} else if self.is_poll() && !self.poll_results.is_empty() {
			let question = friendly_preview_text(&self.text);
			let sep = if question.ends_with(['?', '!', '.']) { " " } else { ". " };
			let results = i18n::translate_rich_message_text(&self.poll_results);
			format!("{question}{sep}{results}")
		} else if self.is_event() && !self.poll_results.is_empty() {
			let details = i18n::translate_rich_message_text(self.text.trim_end());
			let sep = if details.ends_with(['?', '!', '.']) { " " } else { ". " };
			let results = i18n::translate_rich_message_text(&self.poll_results);
			format!("{details}{sep}{results}")
		} else if self.text.starts_with('[') {
			friendly_preview_text(&self.text)
		} else {
			self.text.clone()
		}
	}

	pub fn reply_parts(&self) -> Option<(String, String)> {
		if self.quoted_text.is_empty() && self.quoted_id.is_empty() {
			return None;
		}
		let q_sender = if self.quoted_sender == "me" || self.quoted_sender == "You" {
			i18n::tr("You").to_string()
		} else if !is_placeholder_name(&self.quoted_sender) && !self.quoted_sender.contains('@') {
			if self.quoted_sender.starts_with('@') {
				self.quoted_sender.clone()
			} else {
				format!("@{}", self.quoted_sender)
			}
		} else {
			i18n::tr("quoted message").to_string()
		};

		let q_body = if self.quoted_text.starts_with("[Voice Message]") {
			let rest = self.quoted_text["[Voice Message]".len()..].trim();
			let prefix = i18n::tr("Voice message");
			if rest.is_empty() {
				prefix.to_string()
			} else if rest.starts_with('(') && rest.ends_with(')') {
				format!("{prefix} {}{}", i18n::tr("Duration: "), &rest[1..rest.len() - 1])
			} else {
				format!("{prefix} {rest}")
			}
		} else if self.quoted_text.starts_with("[Audio]") {
			let rest = self.quoted_text["[Audio]".len()..].trim();
			let prefix = i18n::tr("Audio");
			if rest.is_empty() {
				prefix.to_string()
			} else if rest.starts_with('(') && rest.ends_with(')') {
				format!("{prefix} {}{}", i18n::tr("Duration: "), &rest[1..rest.len() - 1])
			} else {
				format!("{prefix} {rest}")
			}
		} else if self.quoted_text.is_empty() {
			"[Media]".to_string()
		} else if self.quoted_text.starts_with('[') {
			friendly_preview_text(&self.quoted_text)
		} else {
			self.quoted_text.clone()
		};

		Some((q_sender, q_body))
	}

	/// What a screen reader should say for the message this one replies to:
	/// "sender: text", or just the text when the sender is unknown. None when
	/// this message is not a reply.
	pub fn reply_announcement(&self) -> Option<String> {
		let (sender, body) = self.reply_parts()?;
		Some(if sender == i18n::tr("quoted message") {
			body
		} else {
			// reply_parts marks names with a leading @, which a screen reader reads out.
			format!("{}: {}", sender.trim_start_matches('@'), body)
		})
	}

	fn reactions_text(&self, reactions: &[ChatReaction], is_group: bool) -> String {
		reactions_text_for(reactions, is_group)
	}

	fn status_title(&self) -> &str {
		match self.status.as_str() {
			"pending" => i18n::tr("Pending"),
			"uploading" => i18n::tr("Uploading"),
			"failed" => i18n::tr("Failed to send"),
			"sent" | "" => i18n::tr("Sent"),
			"delivered" => i18n::tr("Delivered"),
			"read" => i18n::tr("Read"),
			"played" => i18n::tr("Played"),
			other => other,
		}
	}

	/// Only the ticks and the time of a message, without its text: "Read,
	/// sent at 10:42 AM" for yours, "Received at 10:42 AM" for others',
	/// with ", edited" when it was. What sighted people see at a glance.
	pub fn status_summary(&self) -> String {
		let time = LocalTime::from_unix(self.timestamp)
			.filter(|_| self.timestamp > 0)
			.map(|t| t.format(clock_format()))
			.unwrap_or_default();
		let mut text = match (self.from_me, time.is_empty()) {
			(true, false) => i18n::tr_fmt("{}, sent at {}", &[&self.status_title(), &time]),
			(true, true) => self.status_title().to_string(),
			(false, false) => i18n::tr_fmt("Received at {}", &[&time]),
			(false, true) => i18n::tr("Received").to_string(),
		};
		if self.is_edited {
			text.push_str(i18n::tr(", edited"));
		}
		text
	}

	pub fn format_display(&self, is_group: bool) -> String {
		if self.is_date_divider || self.is_unread_divider {
			return self.text.clone();
		}
		if self.is_system() {
			return i18n::translate_system_message(&self.text);
		}

		let mut formatted_time = String::new();
		if self.timestamp > 0
			&& let Some(local_datetime) = LocalTime::from_unix(self.timestamp)
		{
			formatted_time = local_datetime.format(clock_format());
		}

		let is_deleted = self.is_deleted
			|| self.text == "[You deleted this message]"
			|| self.text == "[This message was deleted]"
			|| self.text == "You deleted this message"
			|| self.text == "This message was deleted";

		if is_deleted {
			return if self.from_me {
				let you = i18n::tr("You");
				if !formatted_time.is_empty() {
					i18n::tr_fmt("{}: deleted this message, sent at {}", &[&you, &formatted_time])
				} else {
					i18n::tr_fmt("{}: deleted this message", &[&you])
				}
			} else {
				let name = if !is_placeholder_name(&self.sender_name) {
					self.sender_name.as_str()
				} else if !self.sender_jid.is_empty() {
					self.sender_jid.as_str()
				} else {
					i18n::tr("Contact")
				};
				if !formatted_time.is_empty() {
					crate::i18n::tr_fmt("{}: deleted this message, received at {}", &[&name, &formatted_time])
				} else {
					crate::i18n::tr_fmt("{}: deleted this message", &[&name])
				}
			};
		}

		let status_title = self.status_title();

		let body = strip_markdown_for_speech(&self.body_text());

		let reply_suffix = match self.reply_parts() {
			Some((q_sender, q_body)) if q_sender == i18n::tr("quoted message") => {
				crate::i18n::tr_fmt(", replied to quoted message: \"{}\"", &[&q_body])
			}
			Some((q_sender, q_body)) => {
				crate::i18n::tr_fmt(", replied to quoted message from {}: \"{}\"", &[&q_sender, &q_body])
			}
			None => String::new(),
		};

		let reactions_suffix = self.reactions_text(&self.reactions, is_group);

		let edit_suffix = if self.is_edited { crate::i18n::tr(", edited") } else { "" };
		let star_suffix = format!(
			"{}{}{}",
			if self.starred { i18n::tr(", starred") } else { "" },
			if self.pinned { i18n::tr(", pinned") } else { "" },
			if self.kept { i18n::tr(", kept") } else { "" }
		);
		let reactions_suffix = if self.channel_stats.is_empty() {
			reactions_suffix
		} else {
			format!("{}, {}", reactions_suffix, self.channel_stats)
		};

		let sep = if format!("{}{}", body, reply_suffix).ends_with(['?', '!']) { " ," } else { "," };

		if self.from_me {
			let you = i18n::tr("You");
			if !formatted_time.is_empty() {
				i18n::tr_fmt(
					"{}: {}{}{} sent at {}, {}{}{}{}",
					&[
						&you,
						&body,
						&reply_suffix,
						&sep,
						&formatted_time,
						&status_title,
						&reactions_suffix,
						&edit_suffix,
						&star_suffix,
					],
				)
			} else {
				format!("{you}: {body}{reply_suffix}{sep} {status_title}{reactions_suffix}{edit_suffix}{star_suffix}")
			}
		} else {
			let name = if !is_placeholder_name(&self.sender_name) {
				self.sender_name.as_str()
			} else if !self.sender_jid.is_empty() {
				self.sender_jid.as_str()
			} else {
				i18n::tr("Contact")
			};

			if !formatted_time.is_empty() {
				crate::i18n::tr_fmt(
					"{}: {}{}{} received at {}{}{}{}",
					&[
						&name,
						&body,
						&reply_suffix,
						&sep,
						&formatted_time,
						&reactions_suffix,
						&edit_suffix,
						&star_suffix,
					],
				)
			} else {
				format!("{name}: {body}{reply_suffix}{reactions_suffix}{edit_suffix}{star_suffix}")
			}
		}
	}

	pub fn format_display_with_progress(&self, is_group: bool, progress: Option<&str>) -> String {
		let orig = self.format_display(is_group);
		if let Some(prog) = progress {
			let voice = i18n::tr("Voice message");
			let audio = i18n::tr("Audio");
			if orig.contains(voice) {
				return orig.replace(voice, &format!("{voice} ({prog})"));
			} else if orig.contains(audio) {
				return orig.replace(audio, &format!("{audio} ({prog})"));
			}
		}
		orig
	}
}

#[cfg(test)]
fn rc(msgs: &[ChatMessage]) -> Vec<Msg> {
	msgs.iter().cloned().map(Msg::new).collect()
}

pub type Msg = std::rc::Rc<ChatMessage>;

#[derive(Clone, Debug)]
pub enum DisplayItem {
	Single(Msg),
	Album { id: String, sender_jid: String, sender_name: String, from_me: bool, timestamp: i64, messages: Vec<Msg> },
}

impl DisplayItem {
	pub fn id(&self) -> &str {
		match self {
			DisplayItem::Single(msg) => &msg.id,
			DisplayItem::Album { id, .. } => id,
		}
	}

	pub fn is_album(&self) -> bool {
		matches!(self, DisplayItem::Album { .. })
	}

	pub fn messages(&self) -> &[Msg] {
		match self {
			DisplayItem::Single(msg) => std::slice::from_ref(msg),
			DisplayItem::Album { messages, .. } => messages,
		}
	}

	pub fn messages_mut(&mut self) -> &mut [Msg] {
		match self {
			DisplayItem::Single(msg) => std::slice::from_mut(msg),
			DisplayItem::Album { messages, .. } => messages,
		}
	}

	pub fn all_reactions(&self) -> Vec<ChatReaction> {
		match self {
			DisplayItem::Single(msg) => msg.reactions.clone(),
			DisplayItem::Album { messages, .. } => messages.iter().flat_map(|m| m.reactions.iter().cloned()).collect(),
		}
	}

	pub fn reaction_groups(&self) -> Vec<ReactionGroup> {
		group_reactions(&self.all_reactions())
	}

	/// Target `(message_id, sender_jid, current_my_reaction)` when reacting to
	/// this row. On an album, prefers the photo/video you already reacted to
	/// so toggling or changing your reaction updates that item instead of
	/// adding a second reaction to the first item.
	pub fn react_target(&self) -> Option<(String, String, Option<String>)> {
		let reactable = |m: &ChatMessage| -> bool {
			!m.is_date_divider
				&& !m.is_unread_divider
				&& !m.is_deleted
				&& !m.is_system()
				&& !m.is_call()
				&& m.status != "uploading"
				&& m.status != "failed"
		};
		let msg = match self {
			DisplayItem::Single(m) => Some(m.as_ref()),
			DisplayItem::Album { messages, .. } => messages
				.iter()
				.find(|m| reactable(m) && my_reaction_in(&m.reactions).is_some())
				.or_else(|| messages.iter().find(|m| reactable(m)))
				.map(|m| m.as_ref()),
		}?;
		if !reactable(msg) {
			return None;
		}
		let sender_jid = if msg.from_me { "me".to_string() } else { msg.sender_jid.clone() };
		let mine = my_reaction_in(&msg.reactions);
		Some((msg.id.clone(), sender_jid, mine))
	}

	pub fn all_downloaded(&self) -> bool {
		match self {
			DisplayItem::Single(msg) => msg.is_media_downloaded(),
			DisplayItem::Album { messages, .. } => {
				!messages.is_empty() && messages.iter().all(|m| m.is_media_downloaded())
			}
		}
	}

	pub fn is_deleted(&self) -> bool {
		match self {
			DisplayItem::Single(msg) => {
				msg.is_deleted
					|| msg.text == "[You deleted this message]"
					|| msg.text == "[This message was deleted]"
					|| msg.text == "You deleted this message"
					|| msg.text == "This message was deleted"
			}
			DisplayItem::Album { messages, .. } => messages.is_empty() || messages.iter().all(|m| m.is_deleted),
		}
	}

	pub fn body_text(&self) -> String {
		match self {
			DisplayItem::Single(msg) => msg.body_text(),
			DisplayItem::Album { messages, .. } => {
				let photo_count = messages
					.iter()
					.filter(|m| {
						m.media_type == "image" || m.text.starts_with("[Photo]") || m.text.starts_with("[Image]")
					})
					.count();
				let video_count =
					messages.iter().filter(|m| m.media_type == "video" || m.text.starts_with("[Video]")).count();
				let total = messages.len();
				if photo_count > 0 && video_count == 0 {
					crate::i18n::tr_fmt("Album: {} photos", &[&photo_count])
				} else if video_count > 0 && photo_count == 0 {
					crate::i18n::tr_fmt("Album: {} videos", &[&video_count])
				} else {
					crate::i18n::tr_fmt("Album: {} media items", &[&total])
				}
			}
		}
	}

	pub fn format_display(&self, is_group: bool) -> String {
		match self {
			DisplayItem::Single(msg) => msg.format_display(is_group),
			DisplayItem::Album { from_me, sender_name, sender_jid, timestamp, messages, .. } => {
				let formatted_time = if *timestamp > 0 {
					if let Some(local_dt) = LocalTime::from_unix(*timestamp) {
						local_dt.format(i18n::tr("%l:%M %p")).trim().to_string()
					} else {
						String::new()
					}
				} else {
					String::new()
				};

				let photo_count = messages
					.iter()
					.filter(|m| {
						m.media_type == "image" || m.text.starts_with("[Photo]") || m.text.starts_with("[Image]")
					})
					.count();
				let video_count =
					messages.iter().filter(|m| m.media_type == "video" || m.text.starts_with("[Video]")).count();
				let total = messages.len();

				let desc = if photo_count > 0 && video_count == 0 {
					crate::i18n::tr_fmt("{} photos", &[&photo_count])
				} else if video_count > 0 && photo_count == 0 {
					crate::i18n::tr_fmt("{} videos", &[&video_count])
				} else {
					crate::i18n::tr_fmt("{} media items", &[&total])
				};

				let all_reactions = self.all_reactions();
				let reactions = reactions_text_for(&all_reactions, is_group);
				if *from_me {
					let you = i18n::tr("You");
					if !formatted_time.is_empty() {
						i18n::tr_fmt("{}: [Album: {}], sent at {}{}", &[&you, &desc, &formatted_time, &reactions])
					} else {
						i18n::tr_fmt("{}: [Album: {}]{}", &[&you, &desc, &reactions])
					}
				} else {
					let name = if !is_placeholder_name(sender_name) {
						sender_name.as_str()
					} else if !sender_jid.is_empty() {
						sender_jid.as_str()
					} else {
						i18n::tr("Contact")
					};
					if !formatted_time.is_empty() {
						crate::i18n::tr_fmt(
							"{}: [Album: {}], received at {}{}",
							&[&name, &desc, &formatted_time, &reactions],
						)
					} else {
						crate::i18n::tr_fmt("{}: [Album: {}]{}", &[&name, &desc, &reactions])
					}
				}
			}
		}
	}

	pub fn format_display_with_progress(&self, is_group: bool, progress: Option<&str>) -> String {
		match self {
			DisplayItem::Single(msg) => msg.format_display_with_progress(is_group, progress),
			DisplayItem::Album { .. } => self.format_display(is_group),
		}
	}
}

pub fn update_shared_messages(
	messages: &mut [Msg],
	display: &mut [DisplayItem],
	other: &mut [DisplayItem],
	mut pick: impl FnMut(&ChatMessage) -> bool,
	mut change: impl FnMut(&mut ChatMessage),
) -> Vec<usize> {
	use std::{collections::HashMap, rc::Rc};

	let hits: Vec<usize> = messages.iter().enumerate().filter(|(_, m)| pick(m)).map(|(i, _)| i).collect();
	if hits.is_empty() {
		return Vec::new();
	}
	let mut changed: HashMap<*const ChatMessage, Option<Msg>> =
		hits.iter().map(|&i| (Rc::as_ptr(&messages[i]), None)).collect();
	let placeholder = Msg::default();

	let mut rows = Vec::new();
	let mut held: Vec<(*const ChatMessage, &mut Msg)> = Vec::new();
	for (row, item) in display.iter_mut().enumerate() {
		let mut hit = false;
		for slot in item.messages_mut() {
			let ptr = Rc::as_ptr(slot);
			if changed.contains_key(&ptr) {
				*slot = placeholder.clone();
				held.push((ptr, slot));
				hit = true;
			}
		}
		if hit {
			rows.push(row);
		}
	}
	for slot in other.iter_mut().flat_map(DisplayItem::messages_mut) {
		let ptr = Rc::as_ptr(slot);
		if changed.contains_key(&ptr) {
			*slot = placeholder.clone();
			held.push((ptr, slot));
		}
	}

	for &i in &hits {
		let ptr = Rc::as_ptr(&messages[i]);
		change(Rc::make_mut(&mut messages[i]));
		changed.insert(ptr, Some(messages[i].clone()));
	}
	for (ptr, slot) in held {
		if let Some(Some(msg)) = changed.get(&ptr) {
			*slot = msg.clone();
		}
	}
	rows
}

#[cfg(test)]
mod update_shared_messages_tests {
	use super::*;

	fn msg(id: &str, ts: i64, media: &str) -> ChatMessage {
		ChatMessage { id: id.into(), timestamp: ts, media_type: media.into(), ..Default::default() }
	}

	fn album_msg(id: &str, ts: i64, media: &str, album_id: &str) -> ChatMessage {
		ChatMessage {
			id: id.into(),
			timestamp: ts,
			media_type: media.into(),
			album_id: album_id.into(),
			..Default::default()
		}
	}

	#[test]
	fn a_change_keeps_every_list_on_one_shared_copy() {
		let mut messages = rc(&[
			msg("a", 1, ""),
			album_msg("p1", 100, "image", "album1"),
			album_msg("p2", 101, "image", "album1"),
			msg("b", 200, ""),
		]);
		let mut display = group_messages_into_display_items(&messages);
		let mut selection = display.clone();
		assert_eq!(display.len(), 3, "the two photos group into an album");

		let rows = update_shared_messages(
			&mut messages,
			&mut display,
			&mut selection,
			|m| m.id == "p2" || m.id == "b",
			|m| m.status = "read".into(),
		);

		assert_eq!(rows, vec![1, 2]);
		for m in &messages {
			assert_eq!(std::rc::Rc::strong_count(m), 3, "{} is shared by all three lists, not copied", m.id);
		}
		assert!(std::rc::Rc::ptr_eq(&messages[2], &display[1].messages()[1]));
		assert!(std::rc::Rc::ptr_eq(&messages[3], &selection[2].messages()[0]));
		assert_eq!(display[1].messages()[1].status, "read");
		assert_eq!(display[2].messages()[0].status, "read");
		assert_eq!(messages[0].status, "", "unpicked messages are untouched");
	}

	#[test]
	fn a_message_held_elsewhere_is_copied_once_and_the_lists_follow_it() {
		let mut messages = rc(&[msg("a", 1, "")]);
		let mut display = group_messages_into_display_items(&messages);
		let snapshot = messages[0].clone();

		update_shared_messages(&mut messages, &mut display, &mut [], |_| true, |m| m.text = "edited".into());

		assert_eq!(snapshot.text, "");
		assert!(std::rc::Rc::ptr_eq(&messages[0], &display[0].messages()[0]));
		assert_eq!(display[0].messages()[0].text, "edited");
	}

	#[test]
	fn nothing_picked_changes_nothing() {
		let mut messages = rc(&[msg("a", 1, "")]);
		let mut display = group_messages_into_display_items(&messages);
		assert!(update_shared_messages(&mut messages, &mut display, &mut [], |_| false, |_| unreachable!()).is_empty());
	}
}

pub fn same_album(prev: &ChatMessage, msg: &ChatMessage) -> bool {
	if prev.from_me != msg.from_me || prev.sender_jid != msg.sender_jid {
		return false;
	}
	// Only the album packet groups media, the way WA Web does: a photo joins
	// an album only when it links to the same album header. Photos from one
	// sender sent close together, like a marketing burst, stay separate.
	!prev.album_id.is_empty() && prev.album_id == msg.album_id
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AttachKind {
	#[default]
	Pasted,
	Document,
	Media,
	Audio,
}

const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp"];
const VIDEO_EXTS: &[&str] = &["mp4", "3gp", "mov"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "ogg", "opus", "aac", "m4a", "amr"];

fn ext_of(path: &str) -> String {
	std::path::Path::new(path).extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

impl AttachKind {
	pub fn file_filter(self) -> String {
		let pattern = |exts: &[&str]| exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
		match self {
			AttachKind::Media => {
				let media: Vec<&str> = IMAGE_EXTS.iter().chain(VIDEO_EXTS).copied().collect();
				format!("{}|{}", i18n::tr("Photos and videos"), pattern(&media))
			}
			AttachKind::Audio => format!("{}|{}", i18n::tr("Audio"), pattern(AUDIO_EXTS)),
			AttachKind::Document | AttachKind::Pasted => format!("{}|*.*", i18n::tr("All files")),
		}
	}

	pub fn send_type(self, path: &str) -> &'static str {
		let ext = ext_of(path);
		let is = |exts: &[&str]| exts.contains(&ext.as_str());
		match self {
			AttachKind::Document => "document",
			AttachKind::Audio => "audio",
			AttachKind::Media | AttachKind::Pasted if is(IMAGE_EXTS) => "image",
			AttachKind::Media | AttachKind::Pasted if is(VIDEO_EXTS) => "video",
			AttachKind::Media | AttachKind::Pasted => "document",
		}
	}

	pub fn has_caption(self) -> bool {
		self != AttachKind::Audio
	}

	/// The ways a pasted batch can be sent, best match first, as (label, kind).
	/// Empty when the files can only go as documents, so no menu is needed.
	pub fn paste_choices(paths: &[String]) -> Vec<(&'static str, AttachKind)> {
		if paths.is_empty() {
			return Vec::new();
		}
		let all = |exts: &[&str]| paths.iter().all(|p| exts.contains(&ext_of(p).as_str()));
		let media = |p: &String| IMAGE_EXTS.contains(&ext_of(p).as_str()) || VIDEO_EXTS.contains(&ext_of(p).as_str());
		let plural = paths.len() > 1;
		let mut choices = Vec::new();
		if all(AUDIO_EXTS) {
			choices.push((i18n::tr("Audio"), AttachKind::Audio));
		} else if paths.iter().all(media) {
			let label = if all(IMAGE_EXTS) {
				if plural { i18n::tr("Photos") } else { i18n::tr("Photo") }
			} else if all(VIDEO_EXTS) {
				if plural { i18n::tr("Videos") } else { i18n::tr("Video") }
			} else {
				i18n::tr("Photos and videos")
			};
			choices.push((label, AttachKind::Media));
		}
		if !choices.is_empty() {
			choices.push((if plural { i18n::tr("Documents") } else { i18n::tr("Document") }, AttachKind::Document));
		}
		choices
	}
}

pub const POLL_MAX_QUESTION_CHARS: usize = 255;
pub const POLL_MAX_OPTION_CHARS: usize = 100;
pub const POLL_MAX_OPTIONS: usize = 12;

/// Follows "[Sticker]" in a sound sticker's text (the backend's soundStickerMark).
pub const SOUND_STICKER_MARK: &str = "(sound)";

pub fn validate_poll(question: &str, options_text: &str) -> Result<Vec<String>, &'static str> {
	let question = question.trim();
	if question.is_empty() {
		return Err(i18n::tr("Type a question for the poll."));
	}
	if question.chars().count() > POLL_MAX_QUESTION_CHARS {
		return Err(i18n::tr("The question is too long. Polls allow up to 255 characters."));
	}
	let options: Vec<String> =
		options_text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
	if options.len() < 2 {
		return Err(i18n::tr("A poll needs at least two options, one per line."));
	}
	if options.len() > POLL_MAX_OPTIONS {
		return Err(i18n::tr("A poll can have at most 12 options."));
	}
	if options.iter().any(|o| o.chars().count() > POLL_MAX_OPTION_CHARS) {
		return Err(i18n::tr("An option is too long. Each option allows up to 100 characters."));
	}
	for (i, o) in options.iter().enumerate() {
		if options[..i].contains(o) {
			return Err(i18n::tr("Two options are the same. Each option must be different."));
		}
	}
	Ok(options)
}

pub fn next_sequential_voice<'a>(messages: &'a [Msg], current_id: &str) -> Option<&'a ChatMessage> {
	let pos = messages.iter().position(|m| m.id == current_id)?;
	let next: &ChatMessage = messages[pos + 1..].iter().find(|m| !m.is_date_divider && !m.is_unread_divider)?;
	let is_voice_note = next.media_type == "voice" || next.text.starts_with("[Voice Message]");
	(is_voice_note && !next.is_deleted).then_some(next)
}

/// How far apart two photos of one album may be, as in WA Web's album grouping.
pub const ALBUM_MAX_GAP_SECS: i64 = 600;

pub fn is_media_for_album(msg: &ChatMessage) -> bool {
	!msg.is_deleted
		&& (msg.media_type == "image"
			|| msg.media_type == "video"
			|| msg.text.starts_with("[Photo]")
			|| msg.text.starts_with("[Image]")
			|| msg.text.starts_with("[Video]"))
}

/// Whether two spellings name the same link: the preview's matched text may
/// leave out the scheme, "www." or a trailing slash.
fn same_link(a: &str, b: &str) -> bool {
	fn bare(s: &str) -> &str {
		let s = s.trim();
		let s = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
		let s = s.strip_prefix("www.").unwrap_or(s);
		s.trim_end_matches('/')
	}
	!b.trim().is_empty() && bare(a).eq_ignore_ascii_case(bare(b))
}

fn clip_chars(s: &str, max: usize) -> String {
	match s.char_indices().nth(max) {
		Some((at, _)) => format!("{}…", s[..at].trim_end()),
		None => s.to_string(),
	}
}

/// The display item `msg` belongs to when it links to an album already shown,
/// even with other messages in between.
pub fn find_album_target(items: &[DisplayItem], msg: &ChatMessage) -> Option<usize> {
	if msg.album_id.is_empty() {
		return None;
	}
	for (idx, item) in items.iter().enumerate().rev() {
		let Some(last) = item.messages().last() else { continue };
		if same_album(last, msg) {
			if msg.timestamp - last.timestamp <= ALBUM_MAX_GAP_SECS {
				return Some(idx);
			}
			return None;
		}
	}
	None
}

pub fn join_album(item: DisplayItem, msg: Msg) -> DisplayItem {
	match item {
		DisplayItem::Single(first) => DisplayItem::Album {
			id: first.id.clone(),
			sender_jid: first.sender_jid.clone(),
			sender_name: first.sender_name.clone(),
			from_me: first.from_me,
			timestamp: first.timestamp,
			messages: vec![first, msg],
		},
		DisplayItem::Album { id, sender_jid, sender_name, from_me, timestamp, mut messages } => {
			messages.push(msg);
			DisplayItem::Album { id, sender_jid, sender_name, from_me, timestamp, messages }
		}
	}
}

/// WA Web's own clustering of photos that carry no album link: this many
/// captionless photos or videos in a row from one sender (at most this far
/// apart) show as one album.
pub const LEGACY_ALBUM_MIN: usize = 4;
pub const LEGACY_ALBUM_MAX: usize = 102;

pub fn is_legacy_album_candidate(msg: &ChatMessage) -> bool {
	msg.album_id.is_empty()
		&& msg.quoted_id.is_empty()
		&& !msg.is_deleted
		&& matches!(msg.text.trim(), "[Photo]" | "[Image]" | "[Video]")
}

pub fn legacy_album_continues(prev: &ChatMessage, msg: &ChatMessage) -> bool {
	is_legacy_album_candidate(prev)
		&& is_legacy_album_candidate(msg)
		&& prev.from_me == msg.from_me
		&& prev.sender_jid == msg.sender_jid
		&& msg.timestamp - prev.timestamp <= ALBUM_MAX_GAP_SECS
}

fn cluster_legacy_albums(items: Vec<DisplayItem>) -> Vec<DisplayItem> {
	let mut out: Vec<DisplayItem> = Vec::with_capacity(items.len());
	// The run is every item since its first photo, date dividers included: WA
	// Web carries a run across midnight, so a divider doesn't end it.
	let mut run: Vec<DisplayItem> = Vec::new();

	fn flush(run: &mut Vec<DisplayItem>, out: &mut Vec<DisplayItem>) {
		let mut tail: Vec<DisplayItem> = Vec::new();
		while run.last().is_some_and(is_date_divider_item) {
			tail.push(run.pop().unwrap());
		}
		tail.reverse();
		flush_photos(run, out);
		out.append(&mut tail);
	}

	fn flush_photos(run: &mut Vec<DisplayItem>, out: &mut Vec<DisplayItem>) {
		let photos: Vec<Msg> = run
			.iter()
			.filter_map(|item| match item {
				DisplayItem::Single(m) if !m.is_date_divider => Some(m.clone()),
				_ => None,
			})
			.collect();
		if photos.len() < LEGACY_ALBUM_MIN {
			out.append(run);
			return;
		}
		out.extend(run.drain(..).filter(is_date_divider_item));
		for chunk in photos.chunks(LEGACY_ALBUM_MAX) {
			if chunk.len() < LEGACY_ALBUM_MIN {
				out.extend(chunk.iter().cloned().map(DisplayItem::Single));
				continue;
			}
			let first = &chunk[0];
			out.push(DisplayItem::Album {
				id: first.id.clone(),
				sender_jid: first.sender_jid.clone(),
				sender_name: first.sender_name.clone(),
				from_me: first.from_me,
				timestamp: first.timestamp,
				messages: chunk.to_vec(),
			});
		}
	}

	let mut last_photo: Option<Msg> = None;
	for item in items {
		let is_divider = is_date_divider_item(&item);
		match &item {
			DisplayItem::Single(msg) if is_legacy_album_candidate(msg) => {
				if last_photo.as_ref().is_some_and(|prev| !legacy_album_continues(prev, msg)) {
					flush(&mut run, &mut out);
				}
				last_photo = Some(msg.clone());
				run.push(item);
			}
			_ if is_divider && !run.is_empty() => run.push(item),
			_ => {
				flush(&mut run, &mut out);
				last_photo = None;
				out.push(item);
			}
		}
	}
	flush(&mut run, &mut out);
	out
}

pub fn group_messages_into_display_items(messages: &[Msg]) -> Vec<DisplayItem> {
	let mut items: Vec<DisplayItem> = Vec::with_capacity(messages.len());
	for msg in messages {
		if is_media_for_album(msg)
			&& let Some(idx) = find_album_target(&items, msg)
		{
			let item = std::mem::replace(&mut items[idx], DisplayItem::Single(msg.clone()));
			items[idx] = join_album(item, msg.clone());
		} else {
			items.push(DisplayItem::Single(msg.clone()));
		}
	}
	cluster_legacy_albums(items)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct PrependPlan {
	pub remove_leading: usize,
	pub insert: usize,
}

fn is_date_divider_item(item: &DisplayItem) -> bool {
	matches!(item, DisplayItem::Single(m) if m.is_date_divider)
}

pub fn prepend_plan(old: &[DisplayItem], new: &[DisplayItem]) -> Option<PrependPlan> {
	let old_first_real = old.iter().position(|d| !is_date_divider_item(d))?;
	if old[..old_first_real].iter().any(|d| !is_date_divider_item(d)) {
		return None;
	}
	let anchor = old[old_first_real].id();
	if anchor.is_empty() {
		return None;
	}
	let k = new.iter().position(|d| d.id() == anchor)?;
	let tail_matches = new.len() - k == old.len() - old_first_real
		&& new[k..].iter().zip(&old[old_first_real..]).all(|(a, b)| a.id() == b.id());
	if !tail_matches {
		return None;
	}
	let plan = if old_first_real > 0 && k > 0 && is_date_divider_item(&new[k - 1]) {
		PrependPlan { remove_leading: old_first_real - 1, insert: k - 1 }
	} else {
		PrependPlan { remove_leading: old_first_real, insert: k }
	};
	(plan.insert > 0).then_some(plan)
}

/// Strips every existing date-divider row from `messages` and reinserts fresh
/// ones on each calendar-day transition, in one pass over the whole list.
///
/// Building a page's date dividers only ever looked at that one page (see
/// the divider-insertion loop in `websocket_events::apply_conversation_messages`),
/// which is correct for a full chat load but not for prepending an older
/// page onto messages already loaded: the older page's own trailing divider
/// and the existing batch's leading divider can both name the same day (two
/// "Yesterday" rows with nothing but real messages between them). Rebuilding
/// across the merged list instead of patching at the seam sidesteps that
/// case entirely - the divider set only ever depends on where the days
/// actually change, never on which page a message came from.
///
/// `is_unread_divider` rows are left in place and untouched, and don't count
/// as a "message" for day-transition purposes (their timestamp is 0, not a
/// real send time).
pub fn rebuild_date_dividers(messages: Vec<Msg>) -> Vec<Msg> {
	let mut out = Vec::with_capacity(messages.len());
	let mut last_date: Option<Date> = None;
	for msg in messages.into_iter().filter(|m| !m.is_date_divider) {
		if !msg.is_unread_divider
			&& let Some(local_datetime) = LocalTime::from_unix(msg.timestamp)
		{
			let day = date_key(local_datetime);
			if last_date != Some(day) {
				last_date = Some(day);
				out.push(Msg::new(ChatMessage {
					text: format_date_divider_label(local_datetime),
					timestamp: msg.timestamp,
					is_date_divider: true,
					..Default::default()
				}));
			}
		}
		out.push(msg);
	}
	out
}

/// Counts the real messages in `messages` - i.e. excluding date and unread
/// dividers, which are synthetic display rows the backend's `messages` table
/// has no concept of. This is what `get_messages`'s `offset` must be counted
/// against: using `messages.len()` there previously (which does include the
/// divider rows) overcounted the position by one for every divider already
/// inserted, silently skipping that many real messages from every page after
/// the first.
/// The oldest real (non-divider, persisted) message loaded, as the
/// `(before_timestamp, before_id)` cursor the next older page is requested
/// from. Paging by position instead of by offset means a message arriving in
/// between two pages can't shift what the next one returns, and it still works
/// for a window opened around a search hit in the middle of a chat.
pub fn oldest_message_cursor<M: std::ops::Deref<Target = ChatMessage>>(messages: &[M]) -> Option<(i64, String)> {
	messages
		.iter()
		.find(|m| !m.is_date_divider && !m.is_unread_divider && !m.id.is_empty())
		.map(|m| (m.timestamp, m.id.clone()))
}

pub fn newest_message_cursor<M: std::ops::Deref<Target = ChatMessage>>(messages: &[M]) -> Option<(i64, String)> {
	messages
		.iter()
		.rev()
		.find(|m| !m.is_date_divider && !m.is_unread_divider && !m.id.is_empty())
		.map(|m| (m.timestamp, m.id.clone()))
}

pub fn real_message_count<M: std::ops::Deref<Target = ChatMessage>>(messages: &[M]) -> usize {
	messages.iter().filter(|m| !m.is_date_divider && !m.is_unread_divider).count()
}

pub fn trim_real_messages(mut messages: Vec<Msg>, keep: usize, keep_start: bool) -> (Vec<Msg>, usize) {
	let real = real_message_count(&messages);
	if real <= keep {
		return (messages, 0);
	}
	let dropped = real - keep;
	let nth_real = |messages: &[Msg], n: usize| {
		let mut seen = 0;
		messages
			.iter()
			.position(|m| {
				if !m.is_date_divider && !m.is_unread_divider {
					seen += 1;
				}
				seen == n
			})
			.unwrap_or(messages.len())
	};
	if keep_start {
		let cut = nth_real(&messages, keep + 1);
		messages.truncate(cut);
	} else {
		let cut = nth_real(&messages, dropped + 1);
		messages.drain(..cut);
	}
	(rebuild_date_dividers(messages), dropped)
}

/// Whether a row added one to its chat's unread count: an incoming message,
/// not our own, a call line or a notice (the backend's countsAsUnread).
pub fn counts_as_unread(m: &ChatMessage) -> bool {
	!m.from_me
		&& !m.is_date_divider
		&& !m.is_unread_divider
		&& !m.is_system()
		&& !m.is_call()
		&& !m.id.is_empty()
		&& !m.id.starts_with("system_")
}

/// Puts the "N unread messages" line right above the oldest unread message:
/// `from` when the backend named it and it is loaded, else above the
/// `count`th newest row that counts as unread, so our own messages, calls and
/// notices in between don't push it off.
pub fn insert_unread_divider(messages: &mut Vec<Msg>, count: u64, from: Option<&str>) {
	let n = count as usize;
	if n == 0 {
		return;
	}
	let anchor =
		from.and_then(|id| messages.iter().position(|m| !m.is_date_divider && !m.is_unread_divider && m.id == id));
	let insert_at = match anchor {
		Some(at) => at,
		None => {
			let Some(at) =
				messages.iter().enumerate().rev().filter(|(_, m)| counts_as_unread(m)).nth(n - 1).map(|(i, _)| i)
			else {
				return;
			};
			at
		}
	};
	// WA Web's shouldShowUnreadDivider: no line when the chat ends with a
	// message of ours, or when nothing loaded above it is a message (every
	// message there is unread, so the line would mark nothing).
	let is_message = |m: &ChatMessage| {
		!m.is_date_divider && !m.is_unread_divider && !m.is_system() && !m.is_call() && !m.id.starts_with("system_")
	};
	if messages.iter().rev().find(|m| is_message(m)).is_some_and(|m| m.from_me) {
		return;
	}
	if !messages[..insert_at].iter().any(|m| is_message(m)) {
		return;
	}
	let label =
		if n == 1 { i18n::tr("1 unread message").to_string() } else { i18n::tr_fmt("{} unread messages", &[&n]) };
	messages.insert(insert_at, Msg::new(ChatMessage { text: label, is_unread_divider: true, ..Default::default() }));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchivedAlert {
	#[default]
	Silent,
	SoundOnly,
	Full,
}

/// What this computer alone does about a chat's new messages, picked from
/// the chat's "Notifications" menu. It's kept in settings.json and never
/// sent to the phone, unlike WhatsApp's own mute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatAlert {
	#[default]
	Default,
	Full,
	NoSound,
	SoundOnly,
	Off,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ChatNotify {
	pub alert: ChatAlert,
	pub hide_content: bool,
	/// The chat's notification tone, numbered like [`TONE_DEFAULT`]. Unlike
	/// the rest this one is shared with WhatsApp on other computers, except
	/// [`TONE_CUSTOM`], which only this computer can play.
	pub tone: u8,
	/// The sound file [`TONE_CUSTOM`] plays.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub tone_file: String,
	/// What a call from this chat rings with, see [`RINGTONE_WHATSAPP`]; empty
	/// follows the call or group call ringtone from Settings.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub ringtone: String,
	/// Which new messages are read out while this chat is open; None follows
	/// the setting in Settings.
	#[serde(skip_serializing_if = "Option::is_none", deserialize_with = "read_aloud_or_switch")]
	pub announce: Option<ReadAloud>,
}

/// Which messages in the open chat are read out as they come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadAloud {
	Off,
	/// Messages from others, not your own.
	#[default]
	Received,
	/// Your own sent messages too.
	All,
}

impl ReadAloud {
	/// Alt+L in a chat goes round them in this order.
	pub fn next(self) -> Self {
		match self {
			Self::Off => Self::Received,
			Self::Received => Self::All,
			Self::All => Self::Off,
		}
	}

	pub fn reads(self, from_me: bool) -> bool {
		match self {
			Self::Off => false,
			Self::Received => !from_me,
			Self::All => true,
		}
	}
}

/// A chat's read aloud choice, also as it was saved when it was only on or
/// off: on read received messages, off nothing.
fn read_aloud_or_switch<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<ReadAloud>, D::Error> {
	#[derive(serde::Deserialize)]
	#[serde(untagged)]
	enum Saved {
		Switch(bool),
		Mode(ReadAloud),
	}
	Ok(<Option<Saved> as serde::Deserialize>::deserialize(d)?.map(|saved| match saved {
		Saved::Switch(true) => ReadAloud::Received,
		Saved::Switch(false) => ReadAloud::Off,
		Saved::Mode(mode) => mode,
	}))
}

impl Default for ChatNotify {
	fn default() -> Self {
		Self {
			alert: ChatAlert::Default,
			hide_content: false,
			tone: TONE_DEFAULT,
			tone_file: String::new(),
			ringtone: String::new(),
			announce: None,
		}
	}
}

/// WhatsApp for Windows' notification tones (WAWebWindowsNotificationToneOption),
/// numbered the way settings sync carries them: None 0, Default 1 and
/// Alert 1 to Alert 10 as 2 to 11. A chat on Default follows the message or
/// group tone from Settings.
pub const TONE_NONE: u8 = 0;
pub const TONE_DEFAULT: u8 = 1;
pub const TONE_LAST: u8 = 11;
/// A sound file picked on this computer. WhatsApp has no number for it, so
/// it is never synced.
pub const TONE_CUSTOM: u8 = 12;

/// Ringtones are kept as text: WhatsApp's own ringtone, none, or the path of
/// a sound file (a Windows ringtone or one the user picked), looped.
pub const RINGTONE_WHATSAPP: &str = "whatsapp";
pub const RINGTONE_NONE: &str = "none";

pub fn tone_label(tone: u8) -> String {
	match tone {
		TONE_NONE => "None".to_string(),
		2..=TONE_LAST => format!("Alert {}", tone - 1),
		TONE_CUSTOM => "Custom".to_string(),
		_ => "Default".to_string(),
	}
}

pub fn synced_tone(value: &serde_json::Value) -> Option<u8> {
	value.as_i64().filter(|tone| (0..=TONE_LAST as i64).contains(tone)).map(|tone| tone as u8)
}

pub fn with_chat_alert(alert: IncomingAlert, muted: bool, chat: ChatAlert) -> IncomingAlert {
	if muted {
		return IncomingAlert { sound: false, toast: false };
	}
	match chat {
		ChatAlert::Default => alert,
		ChatAlert::Full => IncomingAlert { sound: true, toast: true },
		ChatAlert::NoSound => IncomingAlert { sound: false, toast: true },
		ChatAlert::SoundOnly => IncomingAlert { sound: true, toast: false },
		ChatAlert::Off => IncomingAlert { sound: false, toast: false },
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncomingAlert {
	pub sound: bool,
	pub toast: bool,
}

pub fn incoming_alert(muted: bool, archived: bool, level: ArchivedAlert) -> IncomingAlert {
	if muted {
		return IncomingAlert { sound: false, toast: false };
	}
	if !archived {
		return IncomingAlert { sound: true, toast: true };
	}
	match level {
		ArchivedAlert::Silent => IncomingAlert { sound: false, toast: false },
		ArchivedAlert::SoundOnly => IncomingAlert { sound: true, toast: false },
		ArchivedAlert::Full => IncomingAlert { sound: true, toast: true },
	}
}

/// Whether Windows is holding its own notifications back, from the two
/// readings `do_not_disturb` takes: `focus_assist` is the live Do Not Disturb
/// / Focus Assist state, and `notification_state` is
/// `SHQueryUserNotificationState`'s answer. `None` means that reading failed.
///
/// Full-screen games and presentation mode count. The legacy quiet-time state
/// counts only when Focus Assist couldn't be read, because the old API
/// predates Focus Assist and goes stale; a Focus Assist reading of off
/// overrides it. `QUNS_BUSY` (2) never counts: it's reported in situations
/// where Windows itself still sounds its notifications. Every doubt answers
/// false, since a wrong false costs one sound and a wrong true silently hides
/// every message.
pub fn windows_is_quieting(focus_assist: Option<bool>, notification_state: Option<i32>) -> bool {
	const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
	const QUNS_PRESENTATION_MODE: i32 = 4;
	const QUNS_QUIET_TIME: i32 = 6;
	if focus_assist == Some(true) {
		return true;
	}
	match notification_state {
		Some(QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) => true,
		Some(QUNS_QUIET_TIME) => focus_assist.is_none(),
		_ => false,
	}
}

/// Total unread across every chat that would actually have alerted about it, by
/// the same [`incoming_alert`] rules the "message" event applies. Muted chats
/// and silent archived ones are left out deliberately: this is a summary of what
/// is waiting for attention, not a raw count of everything unopened, and a
/// tooltip advertising chats that are set never to make a sound would contradict
/// the setting that silenced them.
pub fn unread_notification_total(
	unread_counts: &std::collections::HashMap<String, u64>,
	muted_jids: &std::collections::HashSet<String>,
	archived_jids: &std::collections::HashSet<String>,
	archived_levels: &std::collections::HashMap<String, ArchivedAlert>,
) -> u64 {
	unread_counts
		.iter()
		.filter(|(jid, _)| {
			let level = archived_levels.get(*jid).copied().unwrap_or_default();
			let alert = incoming_alert(muted_jids.contains(*jid), archived_jids.contains(*jid), level);
			alert.sound || alert.toast
		})
		.map(|(_, n)| *n)
		.sum()
}

pub fn unread_chat_count<'a>(
	chats: impl IntoIterator<Item = &'a String>,
	unread_counts: &std::collections::HashMap<String, u64>,
	shown: impl Fn(&str) -> bool,
) -> usize {
	chats.into_iter().filter(|jid| unread_counts.get(jid.as_str()).is_some_and(|&n| n > 0) && shown(jid)).count()
}

/// The tray icon's accessible name, supplied as the tooltip when the icon is
/// first added to the notification area.
///
/// The shell fixes a notification-area item's name from the tooltip it was added
/// with, and routes every later tooltip change to the item's description
/// instead; a screen reader reads both, in that order. So the name has to be the
/// app's identity and nothing else - install the icon carrying a count and that
/// count is stuck in the announcement forever, however stale it goes
/// ("No unread messages, 7 unread messages").
pub const TRAY_APP_NAME: &str = "whatSnap";

/// Tooltip text for the tray icon, written over it as the unread count changes.
/// A screen reader reads this out after [`TRAY_APP_NAME`] when the icon is
/// focused in the notification area (Tab to it, or Win+B), which makes it the
/// only way to check for new messages without restoring the window - so the
/// count is spelled out in words rather than left to a badge overlay, which is
/// purely visual.
///
/// Carries no app name of its own: it is read as the second half of
/// "whatSnap, 7 unread messages", and naming whatSnap again here is what made the
/// icon stutter its own name.
pub fn tray_tooltip_text(unread: u64) -> String {
	match unread {
		0 => i18n::tr("No unread messages").to_string(),
		1 => i18n::tr("1 unread message").to_string(),
		n => i18n::tr_fmt("{} unread messages", &[&n]),
	}
}

/// How the unread chats of the accounts not on screen read in the window
/// title and the tray icon; nothing when there are none.
pub fn unread_elsewhere_text(chats: usize) -> Option<String> {
	match chats {
		0 => None,
		1 => Some(i18n::tr("1 unread chat in other accounts").to_string()),
		n => Some(i18n::tr_fmt("{} unread chats in other accounts", &[&n])),
	}
}

pub const BACKLOG_MESSAGE_AGE_SECS: i64 = 60;

pub fn is_backlog_message(timestamp: i64, now: i64) -> bool {
	timestamp > 0 && now - timestamp > BACKLOG_MESSAGE_AGE_SECS
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CatchUpAlerts {
	messages: u32,
	missed_calls: u32,
	chats: std::collections::HashSet<String>,
	sound: bool,
	toast: bool,
}

impl CatchUpAlerts {
	pub fn record_message(&mut self, jid: &str, alert: IncomingAlert) {
		if !alert.sound && !alert.toast {
			return;
		}
		self.messages += 1;
		self.note(jid, alert);
	}

	pub fn record_missed_call(&mut self, jid: &str, alert: IncomingAlert) {
		if !alert.sound && !alert.toast {
			return;
		}
		self.missed_calls += 1;
		self.note(jid, alert);
	}

	fn note(&mut self, jid: &str, alert: IncomingAlert) {
		self.chats.insert(jid.to_string());
		self.sound |= alert.sound;
		self.toast |= alert.toast;
	}

	pub fn is_empty(&self) -> bool {
		self.messages == 0 && self.missed_calls == 0
	}

	pub fn sound(&self) -> bool {
		self.sound
	}

	pub fn toast(&self) -> bool {
		self.toast
	}

	pub fn summary(&self) -> String {
		let mut segments = Vec::new();
		if self.messages > 0 {
			let messages = match self.messages {
				1 => "1 new message".to_string(),
				n => format!("{} new messages", n),
			};
			if self.missed_calls == 0 && self.chats.len() > 1 {
				segments.push(format!("{} in {} chats", messages, self.chats.len()));
			} else {
				segments.push(messages);
			}
		}
		match self.missed_calls {
			0 => {}
			1 => segments.push("1 missed call".to_string()),
			n => segments.push(format!("{} missed calls", n)),
		}
		segments.join(" and ")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn day_of(ids: &[(&str, i64)]) -> Vec<Msg> {
		rebuild_date_dividers(
			ids.iter()
				.map(|(id, ts)| Msg::new(ChatMessage { id: (*id).into(), timestamp: *ts, ..Default::default() }))
				.collect(),
		)
	}

	fn row_ids(messages: &[Msg]) -> Vec<String> {
		messages.iter().map(|m| if m.is_date_divider { "-".to_string() } else { m.id.clone() }).collect()
	}

	#[test]
	fn edits_start_within_fifteen_minutes_or_thirty_days_in_channels() {
		let mine =
			ChatMessage { id: "m".into(), text: "hi".into(), from_me: true, timestamp: 1000, ..Default::default() };
		assert!(mine.is_editable(1000 + 14 * 60, false));
		assert!(!mine.is_editable(1000 + 15 * 60, false));
		assert!(mine.is_editable(1000 + 29 * 24 * 3600, true));
		assert!(!mine.is_editable(1000 + 31 * 24 * 3600, true));
	}

	#[test]
	fn edits_start_from_the_caption_of_photos_videos_and_documents() {
		let sent = |media_type: &str, filename: &str, text: &str| ChatMessage {
			id: "m".into(),
			text: text.into(),
			media_type: media_type.into(),
			media_filename: filename.into(),
			from_me: true,
			timestamp: 1000,
			..Default::default()
		};
		assert_eq!(sent("", "", "hi").edit_text(), Some("hi"));
		assert_eq!(sent("image", "", "[Image] beach day").edit_text(), Some("beach day"));
		assert_eq!(sent("video", "", "[Video] clip: part 2").edit_text(), Some("clip: part 2"));
		assert_eq!(sent("document", "a.pdf", "[Document] a.pdf: see page 2").edit_text(), Some("see page 2"));
		assert_eq!(sent("image", "", "[Image]").edit_text(), None);
		assert_eq!(sent("document", "a.pdf", "[Document] a.pdf").edit_text(), None);
		assert_eq!(sent("document", "", "[Document] see page 2").edit_text(), None);
		assert_eq!(sent("video", "", "[Video] GIF. fun").edit_text(), None);
		assert_eq!(sent("audio", "", "[Audio] (0:03)").edit_text(), None);
		assert!(sent("image", "", "[Image] beach day").is_editable(1000 + 60, false));
		assert!(!sent("image", "", "[Image]").is_editable(1000 + 60, false));
	}

	#[test]
	fn trimming_keeps_the_newest_or_oldest_messages_with_their_dates() {
		const DAY: i64 = 86_400;
		let msgs = day_of(&[("a", 12 * 3600), ("b", 13 * 3600), ("c", DAY + 12 * 3600), ("d", 2 * DAY + 12 * 3600)]);
		assert_eq!(row_ids(&msgs), ["-", "a", "b", "-", "c", "-", "d"]);

		let (newest, dropped) = trim_real_messages(msgs.clone(), 2, false);
		assert_eq!(dropped, 2);
		assert_eq!(row_ids(&newest), ["-", "c", "-", "d"]);

		let (oldest, dropped) = trim_real_messages(msgs.clone(), 3, true);
		assert_eq!(dropped, 1);
		assert_eq!(row_ids(&oldest), ["-", "a", "b", "-", "c"]);

		let (all, dropped) = trim_real_messages(msgs, 4, true);
		assert_eq!(dropped, 0);
		assert_eq!(all.len(), 7);
	}

	#[test]
	fn test_chat_message_format_group_vs_direct() {
		let msg_from_me = ChatMessage {
			id: "1".into(),
			text: "kya kar raha hai?".into(),
			timestamp: 0,
			from_me: true,
			sender_jid: "user@s.whatsapp.net".into(),
			sender_name: "Me".into(),
			is_audio: false,
			is_date_divider: false,
			is_deleted: false,
			status: "delivered".into(),
			sent_at: 0,
			delivered_at: 0,
			read_at: 0,
			played_at: 0,
			reactions: Vec::new(),
			quoted_id: "".into(),
			quoted_text: "".into(),
			quoted_sender: "".into(),
			..Default::default()
		};
		assert_eq!(msg_from_me.format_display(true), "You: kya kar raha hai? , Delivered");
		assert_eq!(msg_from_me.format_display(false), "You: kya kar raha hai? , Delivered");

		let msg_named = ChatMessage {
			id: "2".into(),
			text: "Hi".into(),
			timestamp: 0,
			from_me: false,
			sender_jid: "123@s.whatsapp.net".into(),
			sender_name: "Alice".into(),
			is_audio: false,
			is_date_divider: false,
			is_deleted: false,
			status: "".into(),
			sent_at: 0,
			delivered_at: 0,
			read_at: 0,
			played_at: 0,
			reactions: Vec::new(),
			quoted_id: "".into(),
			quoted_text: "".into(),
			quoted_sender: "".into(),
			..Default::default()
		};
		assert_eq!(msg_named.format_display(true), "Alice: Hi");
		assert_eq!(msg_named.format_display(false), "Alice: Hi");

		let msg_markdown = ChatMessage {
			id: "2m".into(),
			text: "Hello *world* and _everyone_".into(),
			timestamp: 0,
			from_me: false,
			sender_jid: "123@s.whatsapp.net".into(),
			sender_name: "Alice".into(),
			..Default::default()
		};
		assert_eq!(msg_markdown.format_display(false), "Alice: Hello world and everyone");

		let voice_received = ChatMessage {
			id: "3".into(),
			text: "[Voice Message] (0:10)".into(),
			timestamp: 0,
			from_me: false,
			sender_jid: "123@s.whatsapp.net".into(),
			sender_name: "Ravi".into(),
			is_audio: true,
			is_date_divider: false,
			is_deleted: false,
			status: "".into(),
			sent_at: 0,
			delivered_at: 0,
			read_at: 0,
			played_at: 0,
			reactions: Vec::new(),
			quoted_id: "q1".into(),
			quoted_text: "[Voice Message] (0:23)".into(),
			quoted_sender: "alex".into(),
			..Default::default()
		};
		assert_eq!(
			voice_received.format_display(true),
			"Ravi: Voice message Duration: 0:10, replied to quoted message from @alex: \"Voice message Duration: 0:23\""
		);

		let voice_reply_no_pushname = ChatMessage {
			id: "4".into(),
			text: "Yes you are right".into(),
			timestamp: 0,
			from_me: false,
			sender_jid: "919800000003@s.whatsapp.net".into(),
			sender_name: "Sam Rivers".into(),
			is_date_divider: false,
			is_deleted: false,
			status: "".into(),
			sent_at: 0,
			delivered_at: 0,
			read_at: 0,
			played_at: 0,
			reactions: Vec::new(),
			quoted_id: "q2".into(),
			quoted_text: "[Voice Message] (0:49)".into(),
			quoted_sender: "[]".into(),
			..Default::default()
		};
		assert_eq!(
			voice_reply_no_pushname.format_display(true),
			"Sam Rivers: Yes you are right, replied to quoted message: \"Voice message Duration: 0:49\""
		);
	}

	#[test]
	fn test_chat_message_json_deserialization() {
		let json = r#"{"id":"m1","text":"test","timestamp":1700000000,"fromMe":false,"senderJid":"sender@s.whatsapp.net","senderName":"Sender","status":"read"}"#;
		let msg: ChatMessage = serde_json::from_str(json).unwrap();
		assert_eq!(msg.id, "m1");
		assert_eq!(msg.text, "test");
		assert_eq!(msg.timestamp, 1700000000);
		assert!(!msg.from_me);
		assert_eq!(msg.sender_jid, "sender@s.whatsapp.net");
		assert_eq!(msg.sender_name, "Sender");
		assert_eq!(msg.status, "read");
	}

	#[test]
	fn test_chat_message_field_aliases_and_renames() {
		use serde::Deserialize;

		let json = r#"{"messages":[
			{"id":"m1","text":"hi","timestamp":1700000000,"fromMe":true,"senderJid":"a@s.whatsapp.net","isAudio":true,"mediaType":"audio","albumId":"alb1","sentAt":17,"reactions":[{"reactorJid":"b@s.whatsapp.net","emoji":"x"}]},
			{"id":"m2","text":"yo","timestamp":1700000001,"from_me":false,"sender_jid":"b@s.whatsapp.net","media_type":"image","album_id":"alb2"}
		]}"#;
		let val: serde_json::Value = serde_json::from_str(json).unwrap();
		let arr = val.get("messages").and_then(|m| m.as_array()).unwrap();
		let parsed: Vec<ChatMessage> = arr.iter().map(|m| ChatMessage::deserialize(m).unwrap()).collect();

		assert_eq!(parsed.len(), 2);
		assert_eq!(parsed[0].id, "m1");
		assert!(parsed[0].from_me);
		assert!(parsed[0].is_audio);
		assert_eq!(parsed[0].sender_jid, "a@s.whatsapp.net");
		assert_eq!(parsed[0].media_type, "audio");
		assert_eq!(parsed[0].album_id, "alb1");
		assert_eq!(parsed[0].sent_at, 17);
		assert_eq!(parsed[0].reactions.len(), 1);
		assert_eq!(parsed[0].reactions[0].emoji, "x");
		assert_eq!(parsed[0].quoted_id, "");
		assert_eq!(parsed[0].read_at, 0);

		assert_eq!(parsed[1].id, "m2");
		assert!(!parsed[1].from_me);
		assert_eq!(parsed[1].sender_jid, "b@s.whatsapp.net");
		assert_eq!(parsed[1].media_type, "image");
		assert_eq!(parsed[1].album_id, "alb2");
	}

	#[test]
	fn test_unread_notification_total_excludes_muted() {
		let mut counts = std::collections::HashMap::new();
		counts.insert("a@s.whatsapp.net".to_string(), 3u64);
		counts.insert("b@s.whatsapp.net".to_string(), 5u64);
		counts.insert("c@g.us".to_string(), 7u64);
		let mut muted = std::collections::HashSet::new();
		muted.insert("c@g.us".to_string());
		let none = std::collections::HashSet::new();
		let no_levels = std::collections::HashMap::new();
		assert_eq!(unread_notification_total(&counts, &muted, &none, &no_levels), 8);

		muted.insert("a@s.whatsapp.net".to_string());
		muted.insert("b@s.whatsapp.net".to_string());
		assert_eq!(unread_notification_total(&counts, &muted, &none, &no_levels), 0);
		let zeroed: std::collections::HashMap<String, u64> =
			[("a@s.whatsapp.net".to_string(), 0u64)].into_iter().collect();
		assert_eq!(unread_notification_total(&zeroed, &none, &none, &no_levels), 0);
	}

	#[test]
	fn test_unread_notification_total_respects_archived_levels() {
		let counts: std::collections::HashMap<String, u64> = [
			("silent@s.whatsapp.net".to_string(), 2u64),
			("sound@s.whatsapp.net".to_string(), 3u64),
			("full@s.whatsapp.net".to_string(), 4u64),
		]
		.into_iter()
		.collect();
		let archived: std::collections::HashSet<String> = counts.keys().cloned().collect();
		let muted = std::collections::HashSet::new();

		assert_eq!(unread_notification_total(&counts, &muted, &archived, &std::collections::HashMap::new()), 0);

		let levels: std::collections::HashMap<String, ArchivedAlert> = [
			("sound@s.whatsapp.net".to_string(), ArchivedAlert::SoundOnly),
			("full@s.whatsapp.net".to_string(), ArchivedAlert::Full),
		]
		.into_iter()
		.collect();
		assert_eq!(unread_notification_total(&counts, &muted, &archived, &levels), 7);

		let muted_full: std::collections::HashSet<String> = ["full@s.whatsapp.net".to_string()].into_iter().collect();
		assert_eq!(unread_notification_total(&counts, &muted_full, &archived, &levels), 3);
	}

	#[test]
	fn quieting_follows_focus_assist_first() {
		assert!(windows_is_quieting(Some(true), None));
		assert!(windows_is_quieting(Some(true), Some(5)));
		assert!(!windows_is_quieting(Some(false), None));
		assert!(!windows_is_quieting(None, None));
	}

	#[test]
	fn quieting_counts_full_screen_and_presentations() {
		assert!(windows_is_quieting(Some(false), Some(3)));
		assert!(windows_is_quieting(Some(false), Some(4)));
		assert!(windows_is_quieting(None, Some(4)));
	}

	#[test]
	fn legacy_quiet_time_yields_to_a_live_focus_assist_reading() {
		assert!(windows_is_quieting(None, Some(6)));
		assert!(!windows_is_quieting(Some(false), Some(6)));
	}

	#[test]
	fn busy_and_normal_states_never_quiet() {
		for state in [1, 2, 5, 7] {
			assert!(!windows_is_quieting(None, Some(state)));
			assert!(!windows_is_quieting(Some(false), Some(state)));
		}
	}

	#[test]
	fn chat_alert_overrides_all_but_whatsapps_mute() {
		let quiet = IncomingAlert { sound: false, toast: false };
		let full = IncomingAlert { sound: true, toast: true };
		assert_eq!(with_chat_alert(full, false, ChatAlert::Default), full);
		assert_eq!(with_chat_alert(quiet, false, ChatAlert::Full), full);
		assert_eq!(with_chat_alert(full, false, ChatAlert::Off), quiet);
		assert_eq!(with_chat_alert(full, false, ChatAlert::NoSound), IncomingAlert { sound: false, toast: true });
		assert_eq!(with_chat_alert(full, false, ChatAlert::SoundOnly), IncomingAlert { sound: true, toast: false });
		assert_eq!(with_chat_alert(full, true, ChatAlert::Full), quiet);
	}

	#[test]
	fn test_incoming_alert() {
		for level in [ArchivedAlert::Silent, ArchivedAlert::SoundOnly, ArchivedAlert::Full] {
			assert_eq!(incoming_alert(false, false, level), IncomingAlert { sound: true, toast: true });
		}
		for level in [ArchivedAlert::Silent, ArchivedAlert::SoundOnly, ArchivedAlert::Full] {
			assert_eq!(incoming_alert(true, true, level), IncomingAlert { sound: false, toast: false });
			assert_eq!(incoming_alert(true, false, level), IncomingAlert { sound: false, toast: false });
		}
		assert_eq!(incoming_alert(false, true, ArchivedAlert::default()), IncomingAlert { sound: false, toast: false });
		assert_eq!(incoming_alert(false, true, ArchivedAlert::SoundOnly), IncomingAlert { sound: true, toast: false });
		assert_eq!(incoming_alert(false, true, ArchivedAlert::Full), IncomingAlert { sound: true, toast: true });
	}

	#[test]
	fn test_archived_alert_serde_roundtrip() {
		assert_eq!(serde_json::to_string(&ArchivedAlert::Silent).unwrap(), "\"silent\"");
		assert_eq!(serde_json::to_string(&ArchivedAlert::SoundOnly).unwrap(), "\"sound_only\"");
		assert_eq!(serde_json::to_string(&ArchivedAlert::Full).unwrap(), "\"full\"");
		assert_eq!(serde_json::from_str::<ArchivedAlert>("\"sound_only\"").unwrap(), ArchivedAlert::SoundOnly);
		assert_eq!(ArchivedAlert::default(), ArchivedAlert::Silent);
	}

	#[test]
	fn test_is_backlog_message() {
		assert!(!is_backlog_message(1_000, 1_000));
		assert!(!is_backlog_message(1_000, 1_000 + BACKLOG_MESSAGE_AGE_SECS));
		assert!(is_backlog_message(1_000, 1_001 + BACKLOG_MESSAGE_AGE_SECS));
		assert!(!is_backlog_message(2_000, 1_000));
		assert!(!is_backlog_message(0, 1_000_000));
	}

	#[test]
	fn test_catch_up_alerts_summary() {
		let full = IncomingAlert { sound: true, toast: true };
		let silent = IncomingAlert { sound: false, toast: false };
		let mut tally = CatchUpAlerts::default();
		assert!(tally.is_empty());

		tally.record_message("muted@g.us", silent);
		tally.record_missed_call("muted@g.us", silent);
		assert!(tally.is_empty());

		tally.record_message("a@s.whatsapp.net", IncomingAlert { sound: true, toast: false });
		assert_eq!(tally.summary(), "1 new message");
		assert!(tally.sound() && !tally.toast());

		tally.record_message("a@s.whatsapp.net", full);
		assert_eq!(tally.summary(), "2 new messages");
		tally.record_message("b@g.us", full);
		assert_eq!(tally.summary(), "3 new messages in 2 chats");
		assert!(tally.toast());

		tally.record_missed_call("c@s.whatsapp.net", full);
		assert_eq!(tally.summary(), "3 new messages and 1 missed call");

		let mut calls = CatchUpAlerts::default();
		calls.record_missed_call("c@s.whatsapp.net", full);
		calls.record_missed_call("c@s.whatsapp.net", full);
		assert_eq!(calls.summary(), "2 missed calls");
	}

	#[test]
	fn test_unread_elsewhere_text() {
		assert_eq!(unread_elsewhere_text(0), None);
		assert_eq!(unread_elsewhere_text(1).as_deref(), Some("1 unread chat in other accounts"));
		assert_eq!(unread_elsewhere_text(3).as_deref(), Some("3 unread chats in other accounts"));
	}

	#[test]
	fn test_tray_tooltip_text() {
		assert_eq!(tray_tooltip_text(0), "No unread messages");
		assert_eq!(tray_tooltip_text(1), "1 unread message");
		assert_eq!(tray_tooltip_text(12), "12 unread messages");
		for n in [0, 1, 12] {
			assert!(!tray_tooltip_text(n).contains(TRAY_APP_NAME));
		}
	}

	#[test]
	fn test_unread_chat_count_counts_chats_not_messages() {
		let chats: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|j| j.to_string()).collect();
		let counts: std::collections::HashMap<String, u64> =
			[("a", 3), ("b", 1), ("c", 0), ("d", 40), ("e", 2)].into_iter().map(|(j, n)| (j.to_string(), n)).collect();
		assert_eq!(unread_chat_count(&chats, &counts, |j| j != "e"), 3);
		assert_eq!(unread_chat_count(&chats, &counts, |_| true), 4);
		assert_eq!(unread_chat_count(&chats, &std::collections::HashMap::new(), |_| true), 0);
	}

	#[test]
	fn test_failed_message_display_format() {
		let failed_msg = ChatMessage {
			id: "fail1".into(),
			text: "[Photo] photo.jpg".into(),
			timestamp: 1700000000,
			from_me: true,
			sender_name: "You".into(),
			status: "failed".into(),
			media_type: "image".into(),
			media_filename: "photo.jpg".into(),
			media_path: "C:\\some\\file.jpg".into(),
			..Default::default()
		};
		let display = failed_msg.format_display(false);
		assert!(display.contains("Failed to send"), "Expected 'Failed to send' in '{}'", display);
	}

	fn media(id: &str, album_id: &str, sender: &str, ts: i64) -> ChatMessage {
		ChatMessage {
			id: id.into(),
			text: "[Photo]".into(),
			timestamp: ts,
			sender_jid: sender.into(),
			media_type: "image".into(),
			album_id: album_id.into(),
			..Default::default()
		}
	}

	fn text(id: &str, body: &str) -> ChatMessage {
		ChatMessage { id: id.into(), text: body.into(), ..Default::default() }
	}

	fn ids(items: &[DisplayItem]) -> Vec<Vec<String>> {
		items
			.iter()
			.map(|item| match item {
				DisplayItem::Single(m) => vec![m.id.clone()],
				DisplayItem::Album { messages, .. } => messages.iter().map(|m| m.id.clone()).collect(),
			})
			.collect()
	}

	#[test]
	fn grouping_keeps_lone_media_and_plain_text_as_singles() {
		let msgs = vec![text("a", "hi"), media("b", "", "x@s.whatsapp.net", 100), text("c", "bye")];
		assert_eq!(ids(&group_messages_into_display_items(&rc(&msgs))), vec![vec!["a"], vec!["b"], vec!["c"]]);
	}

	#[test]
	fn grouping_collects_a_run_of_same_album_media() {
		let msgs = vec![
			media("a", "alb1", "x@s.whatsapp.net", 100),
			media("b", "alb1", "x@s.whatsapp.net", 101),
			media("c", "alb1", "x@s.whatsapp.net", 102),
		];
		let items = group_messages_into_display_items(&rc(&msgs));
		assert_eq!(ids(&items), vec![vec!["a", "b", "c"]]);
		match &items[0] {
			DisplayItem::Album { id, sender_jid, timestamp, .. } => {
				assert_eq!(id, "a");
				assert_eq!(sender_jid, "x@s.whatsapp.net");
				assert_eq!(*timestamp, 100);
			}
			DisplayItem::Single(_) => panic!("expected an album"),
		}
	}

	#[test]
	fn grouping_splits_adjacent_albums_and_flushes_before_text() {
		let msgs = vec![
			media("a", "alb1", "x@s.whatsapp.net", 100),
			media("b", "alb1", "x@s.whatsapp.net", 101),
			media("c", "alb2", "x@s.whatsapp.net", 102),
			media("d", "alb2", "x@s.whatsapp.net", 103),
			text("e", "look"),
			media("f", "alb3", "x@s.whatsapp.net", 200),
		];
		assert_eq!(
			ids(&group_messages_into_display_items(&rc(&msgs))),
			vec![vec!["a", "b"], vec!["c", "d"], vec!["e"], vec!["f"]]
		);
	}

	#[test]
	fn album_photos_group_across_a_message_in_between_within_ten_minutes() {
		let msgs = vec![
			media("a", "alb1", "x@s.whatsapp.net", 100),
			ChatMessage { timestamp: 150, ..text("t", "hi") },
			media("b", "alb1", "x@s.whatsapp.net", 400),
			ChatMessage { timestamp: 800, ..text("u", "ok") },
			media("c", "alb1", "x@s.whatsapp.net", 900),
			media("d", "alb1", "x@s.whatsapp.net", 2000),
		];
		assert_eq!(
			ids(&group_messages_into_display_items(&rc(&msgs))),
			vec![vec!["a", "b", "c"], vec!["t"], vec!["u"], vec!["d"]]
		);
	}

	#[test]
	fn a_few_photos_without_an_album_packet_stay_separate() {
		let msgs = vec![
			media("a", "", "x@s.whatsapp.net", 100),
			media("b", "", "x@s.whatsapp.net", 105),
			media("c", "", "x@s.whatsapp.net", 200),
		];
		assert_eq!(ids(&group_messages_into_display_items(&rc(&msgs))), vec![vec!["a"], vec!["b"], vec!["c"]]);
	}

	#[test]
	fn a_run_of_photos_carries_across_a_date_divider() {
		let divider = ChatMessage { id: "day".into(), is_date_divider: true, timestamp: 300, ..Default::default() };
		let msgs = vec![
			media("a", "", "x@s.whatsapp.net", 100),
			media("b", "", "x@s.whatsapp.net", 200),
			divider,
			media("c", "", "x@s.whatsapp.net", 400),
			media("d", "", "x@s.whatsapp.net", 500),
			text("e", "bye"),
		];
		assert_eq!(
			ids(&group_messages_into_display_items(&rc(&msgs))),
			vec![vec!["day"], vec!["a", "b", "c", "d"], vec!["e"]]
		);
	}

	#[test]
	fn four_or_more_photos_in_a_row_group_like_wa_web() {
		let msgs = vec![
			media("a", "", "x@s.whatsapp.net", 100),
			media("b", "", "x@s.whatsapp.net", 105),
			media("c", "", "x@s.whatsapp.net", 200),
			media("d", "", "x@s.whatsapp.net", 800),
			media("e", "", "x@s.whatsapp.net", 2000),
		];
		assert_eq!(ids(&group_messages_into_display_items(&rc(&msgs))), vec![vec!["a", "b", "c", "d"], vec!["e"]]);
	}

	#[test]
	fn grouping_never_merges_across_senders() {
		let msgs = vec![media("a", "", "x@s.whatsapp.net", 100), media("b", "", "y@s.whatsapp.net", 101)];
		assert_eq!(ids(&group_messages_into_display_items(&rc(&msgs))), vec![vec!["a"], vec!["b"]]);
	}

	#[test]
	fn grouping_of_nothing_yields_nothing() {
		assert!(group_messages_into_display_items(&[]).is_empty());
	}
}

#[cfg(test)]
mod attach_and_poll_tests {
	use super::*;

	#[test]
	fn each_attach_option_sends_its_own_way() {
		assert_eq!(AttachKind::Document.send_type("C:/a/photo.JPG"), "document");
		assert_eq!(AttachKind::Media.send_type("C:/a/photo.JPG"), "image");
		assert_eq!(AttachKind::Media.send_type("clip.mp4"), "video");
		assert_eq!(AttachKind::Audio.send_type("song.mp3"), "audio");
		assert_eq!(AttachKind::Pasted.send_type("notes.txt"), "document");
		assert_eq!(AttachKind::Pasted.send_type("shot.png"), "image");
		assert!(!AttachKind::Audio.has_caption());
		assert!(AttachKind::Media.file_filter().contains("*.mov"));
		assert!(AttachKind::Audio.file_filter().starts_with("Audio|*.mp3"));
	}

	#[test]
	fn poll_results_follow_the_question() {
		let poll = ChatMessage {
			text: "[Poll] Lunch?".into(),
			poll_results: "Yes 50%, 1 vote; No 50%, 1 vote. 2 people voted.".into(),
			..Default::default()
		};
		let body = poll.body_text();
		assert_eq!(body, "Poll: Lunch? Yes 50%, 1 vote; No 50%, 1 vote. 2 people voted.");
		assert!(poll.is_poll());
	}

	#[test]
	fn quiz_and_event_results_follow_them() {
		let quiz = ChatMessage {
			text: "[Quiz] Capital of France?".into(),
			poll_results: "Options: Lyon, Paris. No votes yet.".into(),
			..Default::default()
		};
		assert!(quiz.is_poll());
		assert_eq!(quiz.body_text(), "Quiz: Capital of France? Options: Lyon, Paris. No votes yet.");
		let event = ChatMessage {
			text: "[Event] Picnic\nSat 3 Oct 2026, 12:00".into(),
			poll_results: "2 going, 0 maybe, 1 can't go.".into(),
			..Default::default()
		};
		assert!(event.is_event() && !event.is_poll());
		assert_eq!(event.body_text(), "[Event] Picnic\nSat 3 Oct 2026, 12:00. 2 going, 0 maybe, 1 can't go.");
	}

	#[test]
	fn poll_options_come_one_per_line() {
		assert_eq!(validate_poll(" Lunch? ", "Pizza\r\n\n  Pasta  \n"), Ok(vec!["Pizza".into(), "Pasta".into()]));
	}

	#[test]
	fn polls_are_checked_like_whatsapp() {
		let lines = |n: usize| (1..=n).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
		assert!(validate_poll("", "a\nb").is_err());
		assert!(validate_poll("Q", "a").is_err());
		assert!(validate_poll("Q", "a\na").is_err());
		assert!(validate_poll("Q", &lines(13)).is_err());
		assert!(validate_poll(&"q".repeat(256), "a\nb").is_err());
		assert!(validate_poll("Q", &format!("a\n{}", "o".repeat(101))).is_err());
		assert!(validate_poll(&"q".repeat(255), &lines(12)).is_ok());
	}
}

#[cfg(test)]
mod sequential_voice_tests {
	use super::*;

	fn msg(id: &str, text: &str, media_type: &str) -> ChatMessage {
		ChatMessage { id: id.into(), text: text.into(), media_type: media_type.into(), ..Default::default() }
	}

	#[test]
	fn plays_the_voice_note_straight_after() {
		let m = vec![msg("a", "[Voice Message] (0:05)", "voice"), msg("b", "[Voice Message] (0:03)", "voice")];
		assert_eq!(next_sequential_voice(&rc(&m), "a").map(|m| m.id.as_str()), Some("b"));
		assert!(next_sequential_voice(&rc(&m), "b").is_none());
	}

	#[test]
	fn autoplay_follows_display_order_even_with_equal_or_older_timestamps() {
		let mut a = msg("z", "[Voice Message]", "voice");
		let mut b = msg("a", "[Voice Message]", "voice");
		let mut c = msg("b", "[Voice Message]", "voice");
		a.timestamp = 100;
		b.timestamp = 100;
		c.timestamp = 99;
		let messages = rc(&[a, b, c]);
		assert_eq!(next_sequential_voice(&messages, "z").map(|m| m.id.as_str()), Some("a"));
		assert_eq!(next_sequential_voice(&messages, "a").map(|m| m.id.as_str()), Some("b"));
		assert!(next_sequential_voice(&messages, "b").is_none());
	}

	#[test]
	fn anything_in_between_ends_the_run() {
		let m = vec![
			msg("a", "[Voice Message] (0:05)", "voice"),
			msg("t", "ok", ""),
			msg("b", "[Voice Message] (0:03)", "voice"),
		];
		assert!(next_sequential_voice(&rc(&m), "a").is_none());
	}

	#[test]
	fn audio_files_and_deleted_notes_are_not_played() {
		let mut deleted = msg("d", "[Voice Message] (0:03)", "voice");
		deleted.is_deleted = true;
		let m = vec![msg("a", "[Voice Message] (0:05)", "voice"), msg("f", "[Audio] (3:10)", "audio")];
		assert!(next_sequential_voice(&rc(&m), "a").is_none());
		let m = vec![msg("a", "[Voice Message] (0:05)", "voice"), deleted];
		assert!(next_sequential_voice(&rc(&m), "a").is_none());
	}

	#[test]
	fn looks_past_dividers() {
		let divider = ChatMessage { text: "Today".into(), is_date_divider: true, ..Default::default() };
		let unread = ChatMessage { text: "1 unread".into(), is_unread_divider: true, ..Default::default() };
		let m = vec![
			msg("a", "[Voice Message] (0:05)", "voice"),
			divider,
			unread,
			msg("b", "[Voice Message] (0:03)", "voice"),
		];
		assert_eq!(next_sequential_voice(&rc(&m), "a").map(|m| m.id.as_str()), Some("b"));
	}
}

#[cfg(test)]
mod call_row_tests {
	use super::ChatMessage;

	#[test]
	fn call_rows_are_recognised_and_nothing_else_is() {
		let call = ChatMessage { media_type: "call".to_string(), ..Default::default() };
		assert!(call.is_call());
		assert!(!call.is_voice(), "a call row must not be mistaken for a voice message");

		for other in ["", "system", "image", "audio", "document"] {
			let msg = ChatMessage { media_type: other.to_string(), ..Default::default() };
			assert!(!msg.is_call(), "media_type {other:?} must not read as a call row");
		}
	}

	#[test]
	fn call_rows_parse_from_either_spelling() {
		let bodies = [
			r#"{"id":"call:abc","text":"Missed voice call","timestamp":1,"media_type":"call"}"#,
			r#"{"id":"call:abc","text":"Missed voice call","timestamp":1,"mediaType":"call"}"#,
		];
		for body in bodies {
			let msg: ChatMessage = serde_json::from_str(body).expect("parse");
			assert!(msg.is_call(), "{body} should parse as a call row");
			assert_eq!(msg.text, "Missed voice call");
		}
	}
}

#[cfg(test)]
mod prepend_plan_tests {
	use super::*;

	fn msg(id: &str) -> DisplayItem {
		DisplayItem::Single(Msg::new(ChatMessage { id: id.to_string(), text: id.to_string(), ..Default::default() }))
	}

	fn day(label: &str) -> DisplayItem {
		DisplayItem::Single(Msg::new(ChatMessage {
			text: label.to_string(),
			is_date_divider: true,
			..Default::default()
		}))
	}

	#[test]
	fn older_page_ending_on_an_earlier_day_keeps_the_old_divider() {
		let old = vec![day("Tue"), msg("c"), msg("d")];
		let new = vec![day("Mon"), msg("a"), msg("b"), day("Tue"), msg("c"), msg("d")];
		assert_eq!(prepend_plan(&old, &new), Some(PrependPlan { remove_leading: 0, insert: 3 }));
	}

	#[test]
	fn older_page_ending_on_the_same_day_moves_the_divider_up() {
		let old = vec![day("Tue"), msg("c"), msg("d")];
		let new = vec![day("Mon"), msg("a"), day("Tue"), msg("b"), msg("c"), msg("d")];
		assert_eq!(prepend_plan(&old, &new), Some(PrependPlan { remove_leading: 1, insert: 4 }));
	}

	#[test]
	fn applying_the_plan_reproduces_the_new_rows() {
		let old = vec![day("Tue"), msg("c"), msg("d")];
		let new = vec![day("Mon"), msg("a"), day("Tue"), msg("b"), msg("c"), msg("d")];
		let plan = prepend_plan(&old, &new).unwrap();
		let mut rows: Vec<String> = old.iter().map(|d| d.format_display(false)).collect();
		rows.drain(..plan.remove_leading);
		for (i, item) in new[..plan.insert].iter().enumerate() {
			rows.insert(i, item.format_display(false));
		}
		let expected: Vec<String> = new.iter().map(|d| d.format_display(false)).collect();
		assert_eq!(rows, expected);
	}

	#[test]
	fn regrouped_seam_falls_back_to_a_rebuild() {
		let old = vec![day("Tue"), msg("c"), msg("d")];
		let new = vec![day("Tue"), msg("b"), msg("x"), msg("d")];
		assert_eq!(prepend_plan(&old, &new), None);
	}

	#[test]
	fn nothing_new_is_not_a_prepend() {
		let old = vec![day("Tue"), msg("c")];
		assert_eq!(prepend_plan(&old, &old.clone()), None);
	}
}

pub fn community_tab_order<'a>(
	chats: &'a [String],
	communities: &std::collections::HashSet<String>,
	parents: &std::collections::HashMap<String, String>,
	announcements: &std::collections::HashSet<String>,
) -> Vec<&'a String> {
	let mut children: std::collections::HashMap<&str, Vec<&String>> = std::collections::HashMap::new();
	for jid in chats {
		if let Some(parent) = parents.get(jid)
			&& communities.contains(parent)
		{
			children.entry(parent.as_str()).or_default().push(jid);
		}
	}
	let mut order = Vec::new();
	for jid in chats.iter().filter(|j| communities.contains(*j)) {
		order.push(jid);
		if let Some(groups) = children.get_mut(jid.as_str()) {
			groups.sort_by_key(|g| !announcements.contains(*g));
			order.extend(groups.iter().copied());
		}
	}
	order
}

#[cfg(test)]
mod community_tab_order_tests {
	use super::community_tab_order;

	fn strings(v: &[&str]) -> Vec<String> {
		v.iter().map(|s| s.to_string()).collect()
	}

	fn order(
		chats: &[String],
		communities: &std::collections::HashSet<String>,
		parents: &std::collections::HashMap<String, String>,
		announcements: &std::collections::HashSet<String>,
	) -> Vec<String> {
		community_tab_order(chats, communities, parents, announcements).into_iter().cloned().collect()
	}

	#[test]
	fn groups_follow_their_community_with_announcements_first() {
		let chats = strings(&["g1", "c2", "g2", "ann1", "c1", "dm", "ann2"]);
		let communities = ["c1", "c2"].iter().map(|s| s.to_string()).collect();
		let parents = [("g1", "c1"), ("ann1", "c1"), ("g2", "c2"), ("ann2", "c2")]
			.iter()
			.map(|(a, b)| (a.to_string(), b.to_string()))
			.collect();
		let announcements = ["ann1", "ann2"].iter().map(|s| s.to_string()).collect();
		assert_eq!(
			order(&chats, &communities, &parents, &announcements),
			strings(&["c2", "ann2", "g2", "c1", "ann1", "g1"])
		);
	}

	#[test]
	fn groups_of_an_unknown_community_are_left_out() {
		let chats = strings(&["g1", "c1"]);
		let communities = ["c1"].iter().map(|s| s.to_string()).collect();
		let parents = [("g1", "elsewhere")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
		let announcements = Default::default();
		assert_eq!(order(&chats, &communities, &parents, &announcements), strings(&["c1"]));
	}
}

/// One row of a community's Groups list: the group's name and what it is to
/// us, so a screen reader hears whether Enter will open it or join it.
pub fn community_group_label(
	name: &str,
	announcements: bool,
	general_chat: bool,
	joined: bool,
	participant_count: u64,
) -> String {
	let mut parts = vec![if name.is_empty() { i18n::tr("Unnamed group").to_string() } else { name.to_string() }];
	if announcements {
		parts.push(i18n::tr("announcements").to_string());
	} else if general_chat {
		parts.push(i18n::tr("general chat").to_string());
	}
	parts.push(if joined { i18n::tr("joined") } else { i18n::tr("not joined") }.to_string());
	match participant_count {
		0 => {}
		1 => parts.push(i18n::tr("1 member").to_string()),
		n => parts.push(i18n::tr_fmt("{} members", &[&n])),
	}
	parts.join(", ")
}

#[cfg(test)]
mod community_group_label_tests {
	use super::community_group_label;

	#[test]
	fn says_what_the_group_is_and_whether_we_are_in_it() {
		assert_eq!(community_group_label("NAB", true, false, true, 0), "NAB, announcements, joined");
		assert_eq!(community_group_label("Class 11", false, false, false, 42), "Class 11, not joined, 42 members");
		assert_eq!(community_group_label("", false, true, true, 1), "Unnamed group, general chat, joined, 1 member");
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhatsAppLink {
	Send { phone: Option<String>, text: String },
	Invite { code: String },
	Channel { code: String },
	Call { token: String, video: bool },
}

pub fn parse_whatsapp_link(link: &str) -> Option<WhatsAppLink> {
	let link = link.trim().trim_matches('"');
	let (scheme, rest) = link.split_once("://")?;
	let scheme = scheme.to_ascii_lowercase();
	let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
	let location = location.split('#').next().unwrap_or("").trim_end_matches('/');
	let query = query.split('#').next().unwrap_or("");
	let param = |name: &str| {
		query.split('&').find_map(|pair| {
			let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
			(key.eq_ignore_ascii_case(name)).then(|| percent_decode_query(value))
		})
	};
	let (host, path) = location.split_once('/').unwrap_or((location, ""));
	let host = host.to_ascii_lowercase();
	let host = host.strip_prefix("www.").unwrap_or(&host);
	let path = path.trim_matches('/');

	let send = |phone: Option<String>| {
		let phone = phone.map(|p| p.chars().filter(char::is_ascii_digit).collect::<String>()).filter(|p| !p.is_empty());
		let text = param("text").unwrap_or_default();
		(phone.is_some() || !text.is_empty()).then_some(WhatsAppLink::Send { phone, text })
	};
	let invite = |code: String| (!code.is_empty()).then_some(WhatsAppLink::Invite { code });

	match (scheme.as_str(), host) {
		("whatsapp", "send") => send(param("phone")),
		("whatsapp", "chat") => invite(param("code")?),
		("whatsapp", "channel") => {
			let code = param("code").unwrap_or_else(|| path.split('/').next().unwrap_or("").to_string());
			(!code.is_empty()).then_some(WhatsAppLink::Channel { code })
		}
		("http" | "https", "wa.me") if path.is_empty() => send(param("phone")),
		("http" | "https", "wa.me") => send(Some(path.to_string())),
		("http" | "https", "api.whatsapp.com" | "web.whatsapp.com") if path == "send" => send(param("phone")),
		("http" | "https", "whatsapp.com") if path.starts_with("channel/") => {
			let code = path["channel/".len()..].split('/').next().unwrap_or("").to_string();
			(!code.is_empty()).then_some(WhatsAppLink::Channel { code })
		}
		// WA Web's call link forms (WAWebVoipParseCallLinkType): call.whatsapp.com,
		// regional call.<region>.whatsapp.com, web.whatsapp.com/call and whatsapp://call.
		("https", "call.whatsapp.com") | ("whatsapp", "call") => call_link(path),
		("https", "web.whatsapp.com") if path.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("call/")) => {
			call_link(&path[5..])
		}
		("https", host) if is_regional_call_host(host) => call_link(path),
		("http" | "https", "chat.whatsapp.com") => {
			invite(param("code").unwrap_or_else(|| path.strip_prefix("invite/").unwrap_or(path).to_string()))
		}
		_ => None,
	}
}

/// A call link path, `voice|video/<token>`. `audio` is kept for links made by
/// earlier releases.
fn call_link(path: &str) -> Option<WhatsAppLink> {
	let (media, token) = path.split_once('/')?;
	let video = match media.to_ascii_lowercase().as_str() {
		"voice" | "audio" => false,
		"video" => true,
		_ => return None,
	};
	(!token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
		.then(|| WhatsAppLink::Call { token: token.to_string(), video })
}

/// `call.<region>.whatsapp.com`, with only hostname characters in the region
/// (no user info or port).
fn is_regional_call_host(host: &str) -> bool {
	host.strip_prefix("call.").and_then(|rest| rest.strip_suffix(".whatsapp.com")).is_some_and(|region| {
		!region.is_empty() && region.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
	})
}

fn percent_decode_query(value: &str) -> String {
	let bytes = value.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		match bytes[i] {
			b'+' => out.push(b' '),
			b'%' => {
				let escape = bytes.get(i + 1..i + 3).and_then(|hex| std::str::from_utf8(hex).ok());
				match escape.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
					Some(byte) => {
						out.push(byte);
						i += 3;
						continue;
					}
					None => out.push(b'%'),
				}
			}
			byte => out.push(byte),
		}
		i += 1;
	}
	String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod whatsapp_link_tests {
	use super::{ChatMessage, WhatsAppLink, parse_whatsapp_link};

	fn send(phone: Option<&str>, text: &str) -> Option<WhatsAppLink> {
		Some(WhatsAppLink::Send { phone: phone.map(str::to_string), text: text.to_string() })
	}

	#[test]
	fn share_links() {
		assert_eq!(parse_whatsapp_link("whatsapp://send?text=Hello%20there%21"), send(None, "Hello there!"));
		assert_eq!(parse_whatsapp_link("whatsapp://send/?text=a+b&phone=+91%2098100"), send(Some("9198100"), "a b"));
		assert_eq!(
			parse_whatsapp_link("https://api.whatsapp.com/send?phone=919810012345&text=Hi"),
			send(Some("919810012345"), "Hi")
		);
		assert_eq!(parse_whatsapp_link("https://wa.me/919810012345?text=%E0%A4%A8"), send(Some("919810012345"), "न"));
		assert_eq!(parse_whatsapp_link("https://wa.me/?text=news"), send(None, "news"));
		assert_eq!(parse_whatsapp_link("\"whatsapp://send?text=100%\""), send(None, "100%"));
	}

	#[test]
	fn invite_links() {
		let invite = |c: &str| Some(WhatsAppLink::Invite { code: c.to_string() });
		assert_eq!(parse_whatsapp_link("https://chat.whatsapp.com/AbC123"), invite("AbC123"));
		assert_eq!(parse_whatsapp_link("https://chat.whatsapp.com/invite/AbC123/"), invite("AbC123"));
		assert_eq!(parse_whatsapp_link("whatsapp://chat/?code=AbC123"), invite("AbC123"));
	}

	#[test]
	fn channel_links() {
		let channel = |c: &str| Some(WhatsAppLink::Channel { code: c.to_string() });
		assert_eq!(parse_whatsapp_link("https://whatsapp.com/channel/0029VaAbC"), channel("0029VaAbC"));
		assert_eq!(parse_whatsapp_link("whatsapp://channel/0029VaAbC"), channel("0029VaAbC"));
		assert_eq!(parse_whatsapp_link("whatsapp://channel?code=0029VaAbC"), channel("0029VaAbC"));
		assert_eq!(
			parse_whatsapp_link("https://whatsapp.com/channel/0029VbEF0hk0wajnFXjT4g2b"),
			channel("0029VbEF0hk0wajnFXjT4g2b")
		);
		assert_eq!(parse_whatsapp_link("https://www.whatsapp.com/channel/0029VaAbC/123"), channel("0029VaAbC"));
		assert_eq!(parse_whatsapp_link("https://whatsapp.com/download"), None);
	}

	#[test]
	fn link_labels_read_the_preview_first() {
		let msg = ChatMessage {
			text: "look https://youtu.be/abc and https://example.com".into(),
			link_title: "A  video".into(),
			link_description: "Watch it".into(),
			link_url: "youtu.be/abc/".into(),
			..Default::default()
		};
		assert_eq!(msg.link_label("https://youtu.be/abc"), "A  video. Watch it. https://youtu.be/abc");
		assert_eq!(msg.link_label("https://example.com"), "https://example.com");
		let single = ChatMessage {
			text: "https://example.com/x".into(),
			link_title: "Example?".into(),
			link_description: "Example?".into(),
			..Default::default()
		};
		assert_eq!(single.link_label("https://example.com/x"), "Example? https://example.com/x");
		let plain = ChatMessage { text: "https://example.com".into(), ..Default::default() };
		assert_eq!(plain.link_label("https://example.com"), "https://example.com");
	}

	#[test]
	fn call_links() {
		let call = |t: &str, video| Some(WhatsAppLink::Call { token: t.to_string(), video });
		assert_eq!(parse_whatsapp_link("https://call.whatsapp.com/voice/AbC123"), call("AbC123", false));
		assert_eq!(parse_whatsapp_link("https://call.whatsapp.com/audio/AbC123?x=1"), call("AbC123", false));
		assert_eq!(parse_whatsapp_link("https://call.whatsapp.com/video/AbC123/"), call("AbC123", true));
		assert_eq!(parse_whatsapp_link("https://call.whatsapp.com/AbC123"), None);
		assert_eq!(parse_whatsapp_link("https://call.whatsapp.com/fax/AbC123"), None);
		assert_eq!(parse_whatsapp_link("https://CALL.whatsapp.com/Voice/AbC123"), call("AbC123", false));
		assert_eq!(parse_whatsapp_link("https://web.whatsapp.com/call/video/AbC123"), call("AbC123", true));
		assert_eq!(parse_whatsapp_link("https://web.whatsapp.com/call/"), None);
		assert_eq!(parse_whatsapp_link("https://call.us.whatsapp.com/voice/AbC123"), call("AbC123", false));
		assert_eq!(parse_whatsapp_link("https://call.us@chat.whatsapp.com/voice/AbC123"), None);
		assert_eq!(parse_whatsapp_link("https://call.us.whatsapp.com:8443/voice/AbC123"), None);
		assert_eq!(parse_whatsapp_link("whatsapp://call/voice/AbC123"), call("AbC123", false));
	}

	#[test]
	fn not_ours() {
		assert_eq!(parse_whatsapp_link("https://example.com/send?text=x"), None);
		assert_eq!(parse_whatsapp_link("whatsapp://send"), None);
		assert_eq!(parse_whatsapp_link("hello"), None);
	}
}

#[cfg(test)]
mod paste_choices_tests {
	use super::AttachKind;

	fn files(names: &[&str]) -> Vec<String> {
		names.iter().map(|n| n.to_string()).collect()
	}

	#[test]
	fn audio_offers_audio_or_document() {
		let c = AttachKind::paste_choices(&files(&["song.MP3"]));
		assert_eq!(c, vec![("Audio", AttachKind::Audio), ("Document", AttachKind::Document)]);
	}

	#[test]
	fn images_and_videos_offer_media_or_document() {
		let c = AttachKind::paste_choices(&files(&["a.png", "b.jpg"]));
		assert_eq!(c, vec![("Photos", AttachKind::Media), ("Documents", AttachKind::Document)]);
		let c = AttachKind::paste_choices(&files(&["a.png", "b.mp4"]));
		assert_eq!(c[0], ("Photos and videos", AttachKind::Media));
	}

	#[test]
	fn other_files_get_no_menu() {
		assert!(AttachKind::paste_choices(&files(&["a.zip"])).is_empty());
		assert!(AttachKind::paste_choices(&files(&["a.mp3", "b.zip"])).is_empty());
		assert!(AttachKind::paste_choices(&files(&["a.mp3", "b.png"])).is_empty());
		assert!(AttachKind::paste_choices(&[]).is_empty());
	}
}

#[cfg(test)]
mod location_preview_tests {
	use super::friendly_preview_text;

	#[test]
	fn locations_read_with_their_place() {
		assert_eq!(friendly_preview_text("[Location]"), "Location");
		assert_eq!(friendly_preview_text("[Location] India Gate, New Delhi"), "Location: India Gate, New Delhi");
		assert_eq!(friendly_preview_text("[Live Location] On my way"), "Live location: On my way");
	}
}

#[cfg(test)]
mod reaction_tests {
	use super::*;

	fn r(jid: &str, name: &str, emoji: &str, ts: i64) -> ChatReaction {
		ChatReaction { reactor_jid: jid.into(), reactor_name: name.into(), emoji: emoji.into(), timestamp: ts }
	}

	#[test]
	fn reactor_label_does_not_leak_message_sender_name() {
		let msg = ChatMessage {
			id: "m1".into(),
			text: "hello".into(),
			sender_name: "Alice".into(),
			from_me: false,
			reactions: vec![r("919876543210@s.whatsapp.net", "", "👍", 10)],
			..Default::default()
		};
		let out = msg.format_display(true);
		assert!(!out.contains("Alice reacted with 👍"), "unexpected leak: {out}");
		assert!(out.contains("reacted with 👍"), "expected reaction text: {out}");
	}

	#[test]
	fn group_reactions_sorts_by_count_and_places_you_first() {
		let reactions = vec![
			r("a@s.whatsapp.net", "Alice", "👍", 10),
			r("b@s.whatsapp.net", "Bob", "❤️", 20),
			r("me", "You", "❤️", 30),
			r("c@s.whatsapp.net", "Charlie", "❤️", 25),
			r("d@s.whatsapp.net", "Dave", "", 40),
		];
		let groups = group_reactions(&reactions);
		assert_eq!(groups.len(), 2);
		assert_eq!(groups[0].emoji, "❤️");
		assert_eq!(groups[0].count, 3);
		assert!(groups[0].reacted_by_me);
		assert!(groups[0].reactors[0].is_me);
		assert_eq!(groups[1].emoji, "👍");
		assert_eq!(groups[1].count, 1);
		assert!(!groups[1].reacted_by_me);
	}

	#[test]
	fn reaction_speech_style_summarizes_busy_groups() {
		let many = vec![
			r("1@s.whatsapp.net", "A", "❤️", 1),
			r("2@s.whatsapp.net", "B", "❤️", 2),
			r("3@s.whatsapp.net", "C", "👍", 3),
			r("me", "You", "😂", 4),
		];
		let group_line = reactions_text_in_style(&many, true, ReactionSpeechStyle::Auto);
		assert_eq!(group_line, ", reactions: ❤️ 2, 😂 1 including you, 👍 1");

		let dm_line = reactions_text_in_style(&many, false, ReactionSpeechStyle::Auto);
		assert!(dm_line.contains("A reacted with ❤️"), "DM should list normally: {dm_line}");
	}

	#[test]
	fn reaction_speech_reads_five_then_the_rest() {
		let emojis = ["👍", "❤️", "😂", "😮", "😢", "🙏", "🔥"];
		let many: Vec<ChatReaction> = emojis
			.iter()
			.enumerate()
			.flat_map(|(i, e)| (0..=i).map(move |n| r(&format!("{i}{n}@s.whatsapp.net"), "X", e, 1)))
			.collect();
		let line = reactions_text_in_style(&many, true, ReactionSpeechStyle::Summary);
		assert_eq!(line, ", reactions: 🔥 7, 🙏 6, 😢 5, 😮 4, 😂 3, and 3 more reactions");
		let line = reactions_text_in_style(&many[..6], false, ReactionSpeechStyle::Detailed);
		assert!(line.ends_with(", and 1 more reaction"), "got: {line}");
	}

	#[test]
	fn non_reactable_items_return_no_target() {
		let uploading = DisplayItem::Single(Msg::new(ChatMessage {
			id: "u1".into(),
			from_me: true,
			status: "uploading".into(),
			..Default::default()
		}));
		let failed = DisplayItem::Single(Msg::new(ChatMessage {
			id: "f1".into(),
			from_me: true,
			status: "failed".into(),
			..Default::default()
		}));
		let call = DisplayItem::Single(Msg::new(ChatMessage {
			id: "c1".into(),
			media_type: "call".into(),
			..Default::default()
		}));
		assert!(uploading.react_target().is_none());
		assert!(failed.react_target().is_none());
		assert!(call.react_target().is_none());
		assert!(reaction_time_label(0).is_none());
		assert!(reaction_time_label(-5).is_none());
		assert!(reaction_time_label(1_700_000_000).is_some());
	}
}

#[cfg(test)]
mod unread_divider_tests {
	use super::*;

	fn row(id: &str, from_me: bool, media_type: &str) -> Msg {
		Msg::new(ChatMessage { id: id.into(), from_me, media_type: media_type.into(), ..Default::default() })
	}

	fn divider_before(messages: &[Msg]) -> Option<String> {
		let at = messages.iter().position(|m| m.is_unread_divider)?;
		messages.get(at + 1).map(|m| m.id.clone())
	}

	#[test]
	fn goes_above_the_message_the_backend_named() {
		let mut list = vec![row("a", false, ""), row("b", false, ""), row("c", false, ""), row("d", false, "")];
		insert_unread_divider(&mut list, 2, Some("b"));
		assert_eq!(divider_before(&list).as_deref(), Some("b"));
	}

	#[test]
	fn counting_back_skips_notices_and_calls() {
		let mut list = vec![
			row("a", false, ""),
			row("b", false, ""),
			row("system_1", false, "system"),
			row("c", false, ""),
			row("call", false, "call"),
		];
		insert_unread_divider(&mut list, 2, None);
		assert_eq!(divider_before(&list).as_deref(), Some("b"));
	}

	#[test]
	fn no_line_when_the_chat_ends_with_our_message() {
		let mut list = vec![row("a", false, ""), row("b", false, ""), row("c", true, "")];
		insert_unread_divider(&mut list, 1, Some("b"));
		assert_eq!(divider_before(&list), None);
	}

	#[test]
	fn no_line_when_every_loaded_message_is_unread() {
		let mut list = vec![row("system_1", false, "system"), row("a", false, ""), row("b", false, "")];
		insert_unread_divider(&mut list, 2, None);
		assert_eq!(divider_before(&list), None);
	}
}
