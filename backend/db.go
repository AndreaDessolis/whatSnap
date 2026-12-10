package main

import (
	"cmp"
	"context"
	"database/sql"
	"fmt"
	"log"
	"strings"
	"time"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"google.golang.org/protobuf/proto"
)

// tableColumns returns the set of column names for a table, queried once and
// cached in the provided map so repeated checks during migration are free.
func (acc *Account) tableColumns(cache map[string]map[string]bool, table string) map[string]bool {
	if cols, ok := cache[table]; ok {
		return cols
	}
	cols := map[string]bool{}
	rows, err := acc.db.Query(fmt.Sprintf("PRAGMA table_info(%s)", table))
	if err == nil {
		defer rows.Close()
		for rows.Next() {
			var cid int
			var name, typ string
			var notNull, pk int
			var dflt *string
			if rows.Scan(&cid, &name, &typ, &notNull, &dflt, &pk) == nil {
				cols[name] = true
			}
		}
	}
	cache[table] = cols
	return cols
}

// addColumnIfMissing executes ALTER TABLE ADD COLUMN only when the column
// doesn't already exist, avoiding the exclusive schema lock overhead on every
// startup.
func (acc *Account) addColumnIfMissing(cache map[string]map[string]bool, table, column, rest string) {
	cols := acc.tableColumns(cache, table)
	if cols[column] {
		return
	}
	acc.db.Exec(fmt.Sprintf("ALTER TABLE %s ADD COLUMN %s %s", table, column, rest))
	cols[column] = true
}

func (acc *Account) migrateDB() error {
	colCache := map[string]map[string]bool{}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS chats (
		jid TEXT PRIMARY KEY,
		name TEXT,
		timestamp INTEGER
	)`); err != nil {
		return err
	}
	acc.addColumnIfMissing(colCache, "chats", "unread_count", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "pinned", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "muted", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "preview_snippet", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "chats", "archived", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "preview_sender", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "chats", "preview_from_me", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "preview_is_reaction", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "preview_reaction_emoji", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "chats", "is_community", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "is_admin", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "is_locked", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "participant_count", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "parent_jid", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "chats", "is_announce_group", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "admins_only", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "is_channel", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "channel_role", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "chats", "limit_sharing", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "mute_end_ms", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "mention_all_mute_ms", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "limit_sharing_ts", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "restricted", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "restricted_ts", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "ephemeral_expiration", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "ephemeral_setting_ts", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "marked_unread", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "wire_jid", "TEXT DEFAULT ''")
	// When the chat was pinned (orders the pinned chats, newest pin first,
	// like WA Web's chat.pin) and when its pin state last changed through
	// app state, so an older pin/unpin (or a later history chunk) can't
	// undo a newer one.
	acc.addColumnIfMissing(colCache, "chats", "pinned_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "pin_changed_at", "INTEGER DEFAULT 0")
	// Unread messages that mention me, mention everyone or reply to me (WA
	// Web's getIsImportantMessage / unreadMentionsOfMe). WA Web drops them
	// when the chat is read, so this goes to 0 with unread_count.
	acc.addColumnIfMissing(colCache, "chats", "unread_mentions", "INTEGER DEFAULT 0")
	acc.db.Exec(`CREATE TRIGGER IF NOT EXISTS chats_clear_unread_mentions AFTER UPDATE OF unread_count ON chats
		WHEN NEW.unread_count = 0 AND COALESCE(OLD.unread_mentions, 0) > 0
		BEGIN UPDATE chats SET unread_mentions = 0 WHERE jid = NEW.jid; END`)
	acc.db.Exec(`CREATE TRIGGER IF NOT EXISTS chats_clear_marked_unread AFTER UPDATE OF unread_count ON chats
		WHEN NEW.unread_count = 0 AND COALESCE(OLD.marked_unread, 0) = 1
		BEGIN UPDATE chats SET marked_unread = 0 WHERE jid = NEW.jid; END`)

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS status_recipients (
		status_id TEXT,
		jid TEXT,
		PRIMARY KEY (status_id, jid)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS status_viewers (
		status_id TEXT,
		viewer TEXT,
		viewed_at INTEGER,
		reaction TEXT,
		PRIMARY KEY (status_id, viewer)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS status_mutes (jid TEXT PRIMARY KEY)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS status_mentions (
		status_id TEXT NOT NULL,
		chat_jid TEXT NOT NULL,
		message_id TEXT NOT NULL,
		is_group INTEGER NOT NULL DEFAULT 0,
		timestamp INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (status_id, chat_jid, message_id)
	)`); err != nil {
		return err
	}

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS sticker_favorites (
		hash TEXT PRIMARY KEY,
		action BLOB,
		ts INTEGER
	)`); err != nil {
		return err
	}

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS chat_lists (id TEXT PRIMARY KEY, action BLOB)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS chat_list_members (
		list_id TEXT,
		jid TEXT,
		PRIMARY KEY (list_id, jid)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS chat_favorites (jid TEXT PRIMARY KEY, position INTEGER)`); err != nil {
		return err
	}

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS app_settings (
		key TEXT PRIMARY KEY,
		value BLOB
	)`); err != nil {
		return err
	}

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS history_requests (
		jid TEXT PRIMARY KEY,
		anchor_id TEXT NOT NULL,
		requested_at INTEGER NOT NULL
	)`); err != nil {
		return err
	}
	acc.addColumnIfMissing(colCache, "history_requests", "oldest_id", "TEXT DEFAULT ''")

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS messages (
		id TEXT PRIMARY KEY,
		jid TEXT,
		from_me BOOLEAN,
		text TEXT,
		timestamp INTEGER,
		sender_jid TEXT
	)`); err != nil {
		return err
	}
	acc.addColumnIfMissing(colCache, "messages", "sender_jid", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "raw", "BLOB")
	acc.addColumnIfMissing(colCache, "messages", "voice_waveform", "BLOB")
	acc.addColumnIfMissing(colCache, "messages", "status", "TEXT DEFAULT 'sent'")
	acc.addColumnIfMissing(colCache, "messages", "media_type", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "media_mimetype", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "media_filename", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "media_path", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "media_size", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "quoted_id", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "quoted_text", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "quoted_sender", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "is_edited", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "is_deleted", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "sent_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "delivered_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "read_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "played_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "edited_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "starred", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "viewed", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "wire_sender", "TEXT DEFAULT ''")
	// The server's store time in microseconds (the incoming message's sts),
	// which WA Web echoes back as the newest one on its read receipts.
	acc.addColumnIfMissing(colCache, "messages", "server_sts", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "album_id", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "server_id", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "channel_views", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "channel_reactions", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "channel_poll_votes", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "messages", "channel_pinned", "INTEGER DEFAULT 0")
	// When a disappearing message is due to vanish (unix seconds, 0 = never).
	acc.addColumnIfMissing(colCache, "messages", "expires_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "view_once", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "pinned_until", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "pinned_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "messages", "kept", "INTEGER DEFAULT 0")
	acc.db.Exec(`CREATE TABLE IF NOT EXISTS hd_media (parent_id TEXT PRIMARY KEY, raw BLOB)`)
	acc.db.Exec(`CREATE TABLE IF NOT EXISTS message_edits (
		edit_id TEXT PRIMARY KEY,
		target_id TEXT NOT NULL,
		jid TEXT NOT NULL,
		timestamp INTEGER DEFAULT 0
	)`)
	acc.db.Exec("UPDATE messages SET sent_at = timestamp WHERE from_me = 1 AND (sent_at IS NULL OR sent_at = 0)")
	// Excludes is_deleted=1 rows: those are deliberate "this message was
	// deleted" tombstones (a revoke stub synced from history, or a live
	// revoke of a message whose content we never had) - empty text and no
	// raw is their normal, intended state, matching official WhatsApp
	// keeping the tombstone after a "delete for everyone". Only "delete for
	// me" removes the row outright, and that already happens immediately via
	// deleteMessageForMe, not through this startup sweep.
	acc.db.Exec("DELETE FROM messages WHERE COALESCE(is_deleted, 0) = 0 AND (text = '' OR text IS NULL OR text = '[Unsupported Message]' OR text = '[Protocol Message]') AND (media_type IS NULL OR media_type = '') AND (raw IS NULL OR length(raw) = 0)")
	acc.runOnce("backfill_template_messages_v1", acc.backfillTemplateMessages)
	acc.runOnce("backfill_template_messages_v2", acc.backfillTemplateMessages)
	acc.runOnce("backfill_template_messages_v3", acc.backfillTemplateMessages)
	// v4: Meta AI replies were all stored as "[Unsupported Message]" because
	// their rich response JSON was parsed one level too deep.
	acc.runOnce("backfill_template_messages_v4", acc.backfillTemplateMessages)
	acc.runOnce("backfill_album_messages_v1", acc.backfillAlbumMessages)
	acc.runOnce("backfill_album_association_v1", acc.backfillAlbumAssociation)
	acc.runOnce("backfill_media_sizes_v1", acc.backfillMediaSizes)
	acc.runOnce("backfill_document_details_v1", acc.backfillDocumentDetails)
	acc.runOnce("remove_key_distribution_stubs_v1", acc.removeKeyDistributionStubs)
	acc.runOnce("tokenize_system_line_names_v1", acc.tokenizeBakedSystemLines)
	acc.runOnce("clear_lid_fake_phones_v1", func() {
		acc.db.Exec(`UPDATE contacts_cache SET phone = '' WHERE jid LIKE '%@lid'`)
	})
	acc.runOnce("drop_call_history_only_chats_v1", acc.dropCallHistoryOnlyChats)
	acc.initArchiveActions()
	// An upload that was still running when the app last quit can never
	// finish now - and retry only accepts pending/failed rows, so leaving it
	// as "uploading" stranded it on screen forever with no way to resend.
	acc.db.Exec(`UPDATE messages SET status = 'failed' WHERE from_me = 1 AND status = 'uploading'`)

	if _, err := acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_jid_timestamp ON messages(jid, timestamp DESC);`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_sender_jid ON messages(sender_jid)`); err != nil {
		return err
	}
	acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_outgoing_status ON messages(status) WHERE from_me = 1`)
	acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_incoming_status ON messages(jid, status) WHERE from_me = 0`)
	acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_expires_at ON messages(expires_at) WHERE expires_at > 0`)
	acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_message_edits_target ON message_edits(target_id)`)
	acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_starred ON messages(timestamp DESC) WHERE starred = 1`)
	acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_messages_quoted_id ON messages(quoted_id)`)
	acc.migrateRowVersions()

	acc.ensureChatThemeColumns()
	if err := acc.ensurePollExtras(); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS poll_votes (
		poll_id TEXT NOT NULL,
		voter TEXT NOT NULL,
		selected TEXT NOT NULL DEFAULT '',
		timestamp INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (poll_id, voter)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS group_member_labels (
		group_jid TEXT NOT NULL,
		member TEXT NOT NULL,
		label TEXT NOT NULL DEFAULT '',
		set_at INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (group_jid, member)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS event_responses (
		event_id TEXT NOT NULL,
		responder TEXT NOT NULL,
		response INTEGER NOT NULL DEFAULT 0,
		extra_guests INTEGER NOT NULL DEFAULT 0,
		timestamp INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (event_id, responder)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS reactions (
		message_id TEXT NOT NULL,
		chat_jid TEXT NOT NULL,
		reactor_jid TEXT NOT NULL,
		emoji TEXT NOT NULL DEFAULT '',
		timestamp INTEGER,
		PRIMARY KEY (message_id, reactor_jid)
	)`); err != nil {
		return err
	}
	if _, err := acc.db.Exec(`CREATE INDEX IF NOT EXISTS idx_reactions_chat_timestamp ON reactions(chat_jid, timestamp DESC)`); err != nil {
		return err
	}

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS message_receipts (
		message_id TEXT NOT NULL,
		participant_jid TEXT NOT NULL,
		status TEXT NOT NULL DEFAULT 'delivered',
		timestamp INTEGER DEFAULT 0,
		PRIMARY KEY (message_id, participant_jid)
	)`); err != nil {
		return err
	}
	acc.addColumnIfMissing(colCache, "message_receipts", "delivered_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "message_receipts", "read_at", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "message_receipts", "played_at", "INTEGER DEFAULT 0")

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS contacts_cache (
		jid TEXT PRIMARY KEY,
		name TEXT DEFAULT '',
		phone TEXT DEFAULT '',
		is_business INTEGER DEFAULT 0,
		about TEXT DEFAULT '',
		avatar_path TEXT DEFAULT '',
		avatar_id TEXT DEFAULT '',
		is_blocked INTEGER DEFAULT 0,
		updated_at INTEGER DEFAULT 0
	)`); err != nil {
		return err
	}

	if err := acc.ensureCallRecords(); err != nil {
		return err
	}
	if err := acc.ensureAvatarPreviews(); err != nil {
		return err
	}
	if err := acc.ensureScheduledMessages(); err != nil {
		return err
	}
	if err := acc.ensureUsernames(); err != nil {
		return err
	}

	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS blocked_contacts (jid TEXT PRIMARY KEY, pn TEXT DEFAULT '')`); err != nil {
		return err
	}
	acc.addColumnIfMissing(colCache, "blocked_contacts", "pn", "TEXT DEFAULT ''")

	acc.purgeExpiredStatuses()
	cleanupScratchTempDirs(24 * time.Hour)
	return nil
}

func (acc *Account) runOnce(key string, fn func()) {
	var done int
	if acc.db.QueryRow(`SELECT COUNT(*) FROM app_settings WHERE key = ?`, "migration:"+key).Scan(&done) == nil && done > 0 {
		return
	}
	fn()
	acc.db.Exec(`INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, '1')`, "migration:"+key)
}

// runOnceIfOK is runOnce for work that can fail: it's only marked done when
// fn reports success, so a failed try runs again next time.
func (acc *Account) runOnceIfOK(key string, fn func() bool) {
	var done int
	if acc.db.QueryRow(`SELECT COUNT(*) FROM app_settings WHERE key = ?`, "migration:"+key).Scan(&done) == nil && done > 0 {
		return
	}
	if fn() {
		acc.db.Exec(`INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, '1')`, "migration:"+key)
	}
}

func cachePhone(jid types.JID) string {
	if jid.Server == types.DefaultUserServer {
		return jid.User
	}
	return ""
}

func statusRank(status string) int {
	switch status {
	case "pending":
		return 0
	case "sent":
		return 1
	case "delivered":
		return 2
	case "read":
		return 3
	case "played":
		return 4
	default:
		return 1
	}
}

// statusRankSQL is statusRank as an SQL expression over col, so an upsert
// (history sync re-sending an older copy of a message) never moves a tick back.
// Unsent states rank below sent: history knowing a message went out wins.
func statusRankSQL(col string) string {
	return "(CASE " + col + " WHEN 'played' THEN 4 WHEN 'read' THEN 3 WHEN 'delivered' THEN 2 " +
		"WHEN 'pending' THEN 0 WHEN 'uploading' THEN 0 WHEN 'failed' THEN 0 ELSE 1 END)"
}

// saveMessage is the single write path for inserting/updating a message row,
// used by history sync, live incoming messages, and everything we send
// ourselves. Using ON CONFLICT throughout means re-delivery / re-sync never
// creates duplicate rows.
func (acc *Account) saveMessage(sm StoredMessage) error {
	sm.Text = ownStatusMentionText(sm.Text, sm.FromMe)
	if sm.Status == "" {
		sm.Status = "sent"
	}
	sentAt := int64(0)
	if sm.FromMe {
		sentAt = sm.Timestamp
	}
	_, err := acc.db.Exec(`INSERT INTO messages
			(id, jid, from_me, text, timestamp, sender_jid, raw, status, media_type, media_mimetype, media_filename, media_path, media_size, quoted_id, quoted_text, quoted_sender, sent_at, album_id, server_id, wire_sender)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT(id) DO UPDATE SET
			-- A message can be delivered more than once (reconnect resync, or a
			-- group message whose two encrypted halves each raise an event), and
			-- the copies can land in either order. Never let a copy we couldn't
			-- make sense of overwrite one we could - keep the whole content set
			-- together so text, raw and media stay consistent.
			text=CASE WHEN excluded.text = '[Unsupported Message]' AND messages.text NOT IN ('', '[Unsupported Message]') THEN messages.text ELSE excluded.text END,
			timestamp=excluded.timestamp,
			sender_jid=excluded.sender_jid,
			raw=CASE WHEN excluded.text = '[Unsupported Message]' AND messages.text NOT IN ('', '[Unsupported Message]') THEN messages.raw ELSE excluded.raw END,
			media_type=CASE WHEN excluded.text = '[Unsupported Message]' AND messages.text NOT IN ('', '[Unsupported Message]') THEN messages.media_type ELSE excluded.media_type END,
			media_mimetype=CASE WHEN excluded.text = '[Unsupported Message]' AND messages.text NOT IN ('', '[Unsupported Message]') THEN messages.media_mimetype ELSE excluded.media_mimetype END,
			media_filename=CASE WHEN excluded.text = '[Unsupported Message]' AND messages.text NOT IN ('', '[Unsupported Message]') THEN messages.media_filename ELSE excluded.media_filename END,
			media_path=CASE WHEN excluded.media_path != '' THEN excluded.media_path ELSE messages.media_path END,
			media_size=CASE WHEN excluded.text = '[Unsupported Message]' AND messages.text NOT IN ('', '[Unsupported Message]') THEN messages.media_size ELSE excluded.media_size END,
			quoted_id=excluded.quoted_id,
			quoted_text=excluded.quoted_text,
			quoted_sender=excluded.quoted_sender,
			sent_at=CASE WHEN excluded.sent_at != 0 THEN excluded.sent_at ELSE messages.sent_at END,
			album_id=CASE WHEN excluded.album_id != '' THEN excluded.album_id ELSE messages.album_id END,
			server_id=CASE WHEN excluded.server_id != 0 THEN excluded.server_id ELSE messages.server_id END,
			wire_sender=COALESCE(NULLIF(excluded.wire_sender, ''), messages.wire_sender)`,
		sm.ID, sm.JID, sm.FromMe, sm.Text, sm.Timestamp, sm.SenderJID, sm.Raw, sm.Status,
		sm.MediaType, sm.MediaMimetype, sm.MediaFilename, sm.MediaPath, sm.MediaSize,
		sm.QuotedID, sm.QuotedText, sm.QuotedSender, sentAt, sm.AlbumID, sm.ServerID, sm.WireSender)
	// Several call sites (local echo of a send, media/status messages) don't
	// check this error themselves, so a write failure here would otherwise
	// vanish silently instead of just losing the message on screen.
	if err != nil {
		log.Println("saveMessage failed for", sm.ID, "in", sm.JID, ":", err)
	}
	return err
}

func (acc *Account) updateMessageStatusIfNewer(ids []string, newStatus string, receiptTS int64) []string {
	if len(ids) == 0 {
		return nil
	}
	newRank := statusRank(newStatus)
	var tsCol string
	switch newStatus {
	case "delivered":
		tsCol = "delivered_at"
	case "read":
		tsCol = "read_at"
	case "played":
		tsCol = "played_at"
	}
	var updated []string
	for _, id := range ids {
		if target := acc.editTargetID(id); target != "" {
			id = target
		}
		if tsCol != "" && receiptTS > 0 {
			acc.db.Exec("UPDATE messages SET "+tsCol+" = ? WHERE id = ? AND "+tsCol+" = 0", receiptTS, id)
		}
		var current string
		err := acc.db.QueryRow("SELECT status FROM messages WHERE id = ?", id).Scan(&current)
		if err != nil {
			continue
		}
		if statusRank(current) >= newRank {
			continue
		}
		if _, err := acc.db.Exec("UPDATE messages SET status = ? WHERE id = ?", newStatus, id); err == nil {
			updated = append(updated, id)
		}
	}
	return updated
}

func (acc *Account) updateParticipantReceiptIfNewer(ids []string, participantJID, newStatus string, receiptTS int64) {
	for _, id := range ids {
		if target := acc.editTargetID(id); target != "" {
			id = target
		}
		if err := recordParticipantReceipt(acc.db, id, participantJID, newStatus, receiptTS); err != nil {
			log.Println("Error recording participant receipt:", err)
		}
	}
}

func (acc *Account) updateGroupMessageStatuses(ids []string, groupJID string, receiptTS int64) map[string][]string {
	var members int
	acc.db.QueryRow(`SELECT COALESCE(participant_count, 0) FROM chats WHERE jid = ?`, groupJID).Scan(&members)
	others := members - 1
	changed := map[string][]string{}
	for _, id := range ids {
		if target := acc.editTargetID(id); target != "" {
			id = target
		}
		var delivered, read, played int
		if acc.db.QueryRow(`SELECT
				COALESCE(SUM(CASE WHEN status IN ('delivered', 'read', 'played') THEN 1 ELSE 0 END), 0),
				COALESCE(SUM(CASE WHEN status IN ('read', 'played') THEN 1 ELSE 0 END), 0),
				COALESCE(SUM(CASE WHEN status = 'played' THEN 1 ELSE 0 END), 0)
			FROM message_receipts WHERE message_id = ?`, id).Scan(&delivered, &read, &played) != nil {
			continue
		}
		status := ""
		switch {
		case others <= 0:
			// Group size not known yet (the joined-groups list hasn't been
			// fetched this session): never claim more than "delivered".
			if delivered > 0 {
				status = "delivered"
			}
		case played >= others:
			status = "played"
		case read >= others:
			status = "read"
		case delivered >= others:
			status = "delivered"
		}
		if status == "" {
			continue
		}
		for _, updatedID := range acc.updateMessageStatusIfNewer([]string{id}, status, receiptTS) {
			changed[status] = append(changed[status], updatedID)
		}
	}
	return changed
}

type sqlExecer interface {
	Exec(query string, args ...interface{}) (sql.Result, error)
}

type stmtTx struct {
	tx    *sql.Tx
	stmts map[string]*sql.Stmt
}

func (acc *Account) beginStmtTx() (*stmtTx, error) {
	tx, err := acc.db.Begin()
	if err != nil {
		return nil, err
	}
	return &stmtTx{tx: tx, stmts: map[string]*sql.Stmt{}}, nil
}

func (t *stmtTx) Exec(query string, args ...interface{}) (sql.Result, error) {
	stmt, ok := t.stmts[query]
	if !ok {
		var err error
		if stmt, err = t.tx.Prepare(query); err != nil {
			return nil, err
		}
		t.stmts[query] = stmt
	}
	return stmt.Exec(args...)
}

const batchSize = 500

// writeBatch runs pre-built writes in short transactions. The closures must
// only run SQL on the executor they're given - never call into whatsmeow's
// stores, which hold their own in-memory locks while waiting for SQLite's
// write lock and so deadlock against an open write transaction until the busy
// timeout.
func (acc *Account) writeBatch(writes []func(tx sqlExecer)) {
	for start := 0; start < len(writes); start += batchSize {
		end := min(start+batchSize, len(writes))
		tx, err := acc.beginStmtTx()
		if err != nil {
			log.Println("Error starting batched write transaction:", err)
			return
		}
		for _, w := range writes[start:end] {
			w(tx)
		}
		if err := tx.tx.Commit(); err != nil {
			log.Println("Error committing batched write transaction:", err)
		}
	}
}

func recordParticipantReceipt(ex sqlExecer, messageID, participantJID, status string, ts int64) error {
	var col string
	switch status {
	case "delivered":
		col = "delivered_at"
	case "read":
		col = "read_at"
	case "played":
		col = "played_at"
	default:
		return nil
	}
	const rank = `CASE %s WHEN 'played' THEN 4 WHEN 'read' THEN 3 WHEN 'delivered' THEN 2 ELSE 1 END`
	advance := fmt.Sprintf(rank, "excluded.status") + " > " + fmt.Sprintf(rank, "message_receipts.status")
	_, err := ex.Exec(`INSERT INTO message_receipts (message_id, participant_jid, status, timestamp, `+col+`) VALUES (?, ?, ?, ?, ?)
		ON CONFLICT(message_id, participant_jid) DO UPDATE SET
			status = CASE WHEN `+advance+` THEN excluded.status ELSE message_receipts.status END,
			timestamp = CASE WHEN `+advance+` THEN excluded.timestamp ELSE message_receipts.timestamp END,
			`+col+` = CASE WHEN COALESCE(message_receipts.`+col+`, 0) = 0 THEN excluded.`+col+` ELSE message_receipts.`+col+` END`,
		messageID, participantJID, status, ts, ts)
	return err
}

func (acc *Account) recordEditStanza(editID, targetID, jid string, ts int64) {
	if editID == "" || targetID == "" || editID == targetID {
		return
	}
	acc.db.Exec(`INSERT INTO message_edits (edit_id, target_id, jid, timestamp) VALUES (?, ?, ?, ?)
		ON CONFLICT(edit_id) DO UPDATE SET target_id = excluded.target_id`, editID, targetID, jid, ts)
}

func (acc *Account) editTargetID(editID string) string {
	seen := 0
	current := editID
	for seen < 8 {
		var target string
		if acc.db.QueryRow(`SELECT target_id FROM message_edits WHERE edit_id = ?`, current).Scan(&target) != nil {
			break
		}
		current = target
		seen++
	}
	if current == editID {
		return ""
	}
	return current
}

func editPlainText(msg *waE2E.Message) string {
	msg = unwrapMessage(msg)
	switch {
	case msg == nil:
		return ""
	case msg.GetConversation() != "":
		return msg.GetConversation()
	case msg.GetExtendedTextMessage() != nil:
		return msg.GetExtendedTextMessage().GetText()
	case msg.GetImageMessage() != nil:
		return msg.GetImageMessage().GetCaption()
	case msg.GetVideoMessage() != nil:
		return msg.GetVideoMessage().GetCaption()
	case msg.GetDocumentMessage() != nil:
		return msg.GetDocumentMessage().GetCaption()
	}
	return ""
}

// mergeEdit applies an edit to the original message instead of replacing it.
// An edit only carries the new text: storing it as the whole message (as this
// used to) threw away a photo's media keys - so it could never be downloaded
// again - and a reply's quote. Returns the raw protobuf to keep and the
// display text for it, or ok=false if there's no usable original to merge
// into (the edit's own content is then all there is).
func (acc *Account) mergeEdit(id string, newContent *waE2E.Message) (raw []byte, text string, ok bool) {
	var origRaw []byte
	if acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, id).Scan(&origRaw) != nil || len(origRaw) == 0 {
		return nil, "", false
	}
	orig := &waE2E.Message{}
	if proto.Unmarshal(origRaw, orig) != nil {
		return nil, "", false
	}
	newText := editPlainText(newContent)
	carrier := mediaCarrier(orig)
	switch {
	case carrier.GetImageMessage() != nil:
		carrier.GetImageMessage().Caption = proto.String(newText)
	case carrier.GetVideoMessage() != nil:
		carrier.GetVideoMessage().Caption = proto.String(newText)
	case carrier.GetDocumentMessage() != nil:
		carrier.GetDocumentMessage().Caption = proto.String(newText)
	default:
		inner := unwrapMessage(orig)
		ctx := getContextInfo(inner)
		if inner.GetExtendedTextMessage() != nil {
			inner.GetExtendedTextMessage().Text = proto.String(newText)
		} else if inner.Conversation != nil {
			inner.Conversation = proto.String(newText)
		} else {
			orig = proto.Clone(newContent).(*waE2E.Message)
			if ctx != nil && orig.GetConversation() != "" {
				orig = &waE2E.Message{ExtendedTextMessage: &waE2E.ExtendedTextMessage{
					Text: proto.String(orig.GetConversation()), ContextInfo: ctx,
				}}
			}
		}
	}
	merged, err := proto.Marshal(orig)
	if err != nil {
		return nil, "", false
	}
	return merged, acc.extractText(orig), true
}

func (acc *Account) markMessageEdited(id, jid string, newContent *waE2E.Message, fallbackText string, editTime int64) (string, error) {
	text := fallbackText
	var err error
	if newContent == nil {
		_, err = acc.db.Exec(`UPDATE messages SET text = ?, is_edited = 1, edited_at = ? WHERE id = ? AND jid = ?`, text, editTime, id, jid)
	} else if raw, merged, ok := acc.mergeEdit(id, newContent); ok {
		text = merged
		_, err = acc.db.Exec(`UPDATE messages SET text = ?, raw = ?, is_edited = 1, edited_at = ? WHERE id = ? AND jid = ?`, text, raw, editTime, id, jid)
	} else {
		raw, _ := proto.Marshal(newContent)
		_, err = acc.db.Exec(`UPDATE messages SET text = ?, raw = ?, is_edited = 1, edited_at = ? WHERE id = ? AND jid = ?`, text, raw, editTime, id, jid)
	}
	acc.db.Exec(`UPDATE messages SET quoted_text = ? WHERE quoted_id = ?`, text, id)
	acc.UpdateChatSnippet(jid)
	return text, err
}

func (acc *Account) markMessageDeleted(id, jid string) error {
	_, err := acc.db.Exec(`UPDATE messages SET is_deleted = 1, text = '' WHERE id = ? AND jid = ?`, id, jid)
	acc.UpdateChatSnippet(jid)
	// The chat list row shows the new preview straight away, not only on
	// the next list refresh.
	acc.broadcastChats()
	return err
}

// deleteMessageForMe removes a message entirely from the local cache, for
// "delete for me" (both our own and synced from another linked device via
// events.DeleteForMe). Unlike markMessageDeleted this leaves no tombstone -
// the row just disappears, matching official WhatsApp: a message you (or
// another of your devices) deleted for yourself was never a "this message
// was deleted" placeholder, it's simply gone from your view.
func (acc *Account) deleteMessageForMe(id, jid string) error {
	acc.purgeMessages(`id = ? AND jid = ?`, id, jid)
	var left int
	acc.db.QueryRow(`SELECT COUNT(*) FROM messages WHERE jid = ?`, jid).Scan(&left)
	if left == 0 {
		acc.emptyChatPreview(jid)
	} else {
		acc.UpdateChatSnippet(jid)
	}
	acc.broadcastChats()
	return nil
}

func (acc *Account) markMessageStarred(id, jid string, starred bool) error {
	starredInt := 0
	if starred {
		starredInt = 1
	}
	_, err := acc.db.Exec(`UPDATE messages SET starred = ? WHERE id = ? AND jid = ?`, starredInt, id, jid)
	return err
}

func (acc *Account) backfillMediaSizes() {
	rows, err := acc.db.Query(`SELECT id, raw FROM messages
		WHERE media_type != '' AND COALESCE(media_size, 0) = 0 AND raw IS NOT NULL AND length(raw) > 0`)
	if err != nil {
		return
	}
	type sized struct {
		id   string
		size int64
	}
	var fixed []sized
	for rows.Next() {
		var id string
		var raw []byte
		if rows.Scan(&id, &raw) != nil {
			continue
		}
		msg := &waE2E.Message{}
		if proto.Unmarshal(raw, msg) != nil {
			continue
		}
		if _, _, _, fileSize := mediaInfoFromMessage(msg); fileSize > 0 {
			fixed = append(fixed, sized{id, fileSize})
		}
	}
	rows.Close()
	for _, m := range fixed {
		acc.db.Exec(`UPDATE messages SET media_size = ? WHERE id = ?`, m.size, m.id)
	}
}

// backfillDocumentDetails adds the size and page count to documents stored
// before their text carried them. Only rows still showing the plain
// "[Document] name" text change.
func (acc *Account) backfillDocumentDetails() {
	rows, err := acc.db.Query(`SELECT id, COALESCE(text, ''), raw FROM messages
		WHERE text LIKE '[Document]%' AND raw IS NOT NULL AND length(raw) > 0`)
	if err != nil {
		return
	}
	type update struct{ id, text string }
	var updates []update
	for rows.Next() {
		var id, text string
		var raw []byte
		if rows.Scan(&id, &text, &raw) != nil {
			continue
		}
		msg := &waE2E.Message{}
		if proto.Unmarshal(raw, msg) != nil {
			continue
		}
		doc := mediaCarrier(msg).GetDocumentMessage()
		if doc == nil || text != documentTextWithDetails(doc, "") {
			continue
		}
		if newText := documentText(doc); newText != text {
			updates = append(updates, update{id, newText})
		}
	}
	rows.Close()
	for _, u := range updates {
		acc.db.Exec(`UPDATE messages SET text = ? WHERE id = ?`, u.text, u.id)
	}
}

func (acc *Account) backfillTemplateMessages() {
	rows, err := acc.db.Query(`SELECT id, jid, COALESCE(sender_jid, ''), raw FROM messages
		WHERE text = '[Unsupported Message]' AND raw IS NOT NULL AND length(raw) > 0`)
	if err != nil {
		return
	}
	type recovered struct {
		id, jid, text, mediaType, mimetype, filename string
		fileSize                                     int64
	}
	type stored struct {
		id, jid, senderStr string
		raw                []byte
	}
	// Read in full first: the text extraction below can look up names, which
	// runs queries of its own and mustn't wait on a second connection while
	// these rows hold one.
	var storedRows []stored
	for rows.Next() {
		var r stored
		if rows.Scan(&r.id, &r.jid, &r.senderStr, &r.raw) == nil {
			storedRows = append(storedRows, r)
		}
	}
	rows.Close()
	var fixed []recovered
	var bookkeeping []string
	for _, r := range storedRows {
		id, jid, senderStr, raw := r.id, r.jid, r.senderStr, r.raw
		msg := &waE2E.Message{}
		if proto.Unmarshal(raw, msg) != nil {
			continue
		}
		if notice := msg.GetMessageHistoryNotice(); notice != nil {
			senderJID, _ := types.ParseJID(senderStr)
			text := acc.messageHistoryNoticeText(notice, senderJID)
			fixed = append(fixed, recovered{id, jid, text, "system", "", "", 0})
			continue
		}
		if msg.GetMessageHistoryBundle() != nil {
			bookkeeping = append(bookkeeping, id)
			continue
		}
		text := acc.extractText(msg)
		if text == "[Protocol Message]" {
			bookkeeping = append(bookkeeping, id)
			continue
		}
		if text == "" || text == "[Unsupported Message]" {
			continue
		}
		mediaType, mimetype, filename, fileSize := mediaInfoFromMessage(msg)
		fixed = append(fixed, recovered{id, jid, text, mediaType, mimetype, filename, fileSize})
	}

	chats := make(map[string]struct{}, len(fixed))
	for _, msg := range fixed {
		acc.db.Exec(`UPDATE messages SET text = ?, media_type = ?, media_mimetype = ?, media_filename = ?, media_size = ?
			WHERE id = ?`, msg.text, msg.mediaType, msg.mimetype, msg.filename, msg.fileSize, msg.id)
		chats[msg.jid] = struct{}{}
	}
	for _, id := range bookkeeping {
		var jid string
		acc.db.QueryRow(`SELECT jid FROM messages WHERE id = ?`, id).Scan(&jid)
		acc.purgeMessages(`id = ?`, id)
		chats[jid] = struct{}{}
	}
	for jid := range chats {
		acc.UpdateChatSnippet(jid)
	}
}

// backfillAlbumMessages converts album headers that were stored back when they
// had no handling - each one showed up as a stray "[Unsupported Message]"
// bubble next to the photos it announced - into the album_id grouping the
// frontend now uses, then removes the header rows themselves.
// removeKeyDistributionStubs deletes rows that only ever held a group sender
// key, never any content. Older builds stored these as "[Unsupported Message]"
// bubbles, and one of them could even overwrite the real message it shared an
// ID with - the content is unrecoverable from what's left, so drop the stub
// rather than keep showing it.
func (acc *Account) removeKeyDistributionStubs() {
	rows, err := acc.db.Query(`SELECT id, jid, COALESCE(sender_jid, ''), raw FROM messages
		WHERE text = '[Unsupported Message]' AND raw IS NOT NULL AND length(raw) > 0`)
	if err != nil {
		return
	}
	type stub struct{ id, jid, senderJID string }
	var stubs []stub
	for rows.Next() {
		var id, jid, senderJID string
		var raw []byte
		if rows.Scan(&id, &jid, &senderJID, &raw) != nil {
			continue
		}
		msg := &waE2E.Message{}
		if proto.Unmarshal(raw, msg) != nil {
			continue
		}
		if isKeyDistributionOnly(msg) {
			stubs = append(stubs, stub{id, jid, senderJID})
		}
	}
	rows.Close()

	chats := make(map[string]struct{}, len(stubs))
	for _, st := range stubs {
		acc.requestMessageResend(st.id, st.jid, st.senderJID)
		acc.db.Exec("DELETE FROM messages WHERE id = ?", st.id)
		chats[st.jid] = struct{}{}
	}
	for jid := range chats {
		acc.UpdateChatSnippet(jid)
	}
}

func (acc *Account) backfillAlbumMessages() {
	rows, err := acc.db.Query(`SELECT id, jid, COALESCE(sender_jid, ''), timestamp, raw FROM messages
		WHERE text = '[Unsupported Message]' AND raw IS NOT NULL AND length(raw) > 0`)
	if err != nil {
		return
	}
	type header struct {
		id, jid, senderJID string
		timestamp          int64
		expected           int
	}
	var headers []header
	for rows.Next() {
		var id, jid, senderJID string
		var ts int64
		var raw []byte
		if rows.Scan(&id, &jid, &senderJID, &ts, &raw) != nil {
			continue
		}
		msg := &waE2E.Message{}
		if proto.Unmarshal(raw, msg) != nil {
			continue
		}
		album := unwrapMessage(msg).GetAlbumMessage()
		if album == nil {
			continue
		}
		headers = append(headers, header{id, jid, senderJID, ts,
			int(album.GetExpectedImageCount() + album.GetExpectedVideoCount())})
	}
	rows.Close()

	chats := make(map[string]struct{}, len(headers))
	for _, h := range headers {
		acc.stampAlbumMembers(h.id, h.jid, h.senderJID, h.timestamp, h.expected)
		acc.db.Exec("DELETE FROM messages WHERE id = ?", h.id)
		chats[h.jid] = struct{}{}
	}
	for jid := range chats {
		acc.UpdateChatSnippet(jid)
	}
}

func (acc *Account) UpdateChatSnippet(jid string) {
	var msgText, msgSender string
	var msgFromMe, msgDeleted int
	var msgTS int64
	hasMsg := acc.db.QueryRow(`SELECT COALESCE(text, ''), COALESCE(sender_jid, ''), from_me, is_deleted, timestamp
		FROM messages WHERE jid = ? AND (text != '' OR media_type != '' OR (raw IS NOT NULL AND length(raw) > 0))
			AND NOT (COALESCE(media_type, '') = 'system' AND id GLOB '*' || ?)
		ORDER BY timestamp DESC LIMIT 1`, jid, quietSystemSuffix).Scan(&msgText, &msgSender, &msgFromMe, &msgDeleted, &msgTS) == nil

	var reactorJID, emoji, reactedText string
	var reactionTS int64
	hasReaction := acc.db.QueryRow(`SELECT r.reactor_jid, r.emoji, r.timestamp, m.text
		FROM reactions r JOIN messages m ON m.id = r.message_id
		WHERE r.chat_jid = ? AND COALESCE(m.is_deleted, 0) = 0 AND COALESCE(m.text, '') != '' AND r.emoji != ''
		ORDER BY r.timestamp DESC LIMIT 1`, jid).Scan(&reactorJID, &emoji, &reactionTS, &reactedText) == nil

	if hasReaction && (!hasMsg || reactionTS > msgTS) {
		fromMe := 0
		if reactorJID == "me" {
			fromMe = 1
		}
		acc.db.Exec(`UPDATE chats SET
				preview_snippet = ?, preview_sender = ?, preview_from_me = ?,
				preview_is_reaction = 1, preview_reaction_emoji = ?
			WHERE jid = ?`, reactedText, reactorJID, fromMe, emoji, jid)
		return
	}

	snippet := ""
	if hasMsg {
		if msgDeleted == 1 {
			if msgFromMe == 1 {
				snippet = "You deleted this message"
			} else {
				snippet = "This message was deleted"
			}
		} else {
			snippet = msgText
		}
	}
	acc.db.Exec(`UPDATE chats SET
			preview_snippet = COALESCE(NULLIF(?, ''), preview_snippet),
			preview_sender = ?,
			preview_from_me = ?,
			preview_is_reaction = 0,
			preview_reaction_emoji = ''
		WHERE jid = ?`, snippet, msgSender, msgFromMe, jid)
}

// clearChatPreview empties a chat row's preview after Clear chat left no
// messages in it. UpdateChatSnippet keeps the old text when it finds nothing
// (history sync rows can have a preview without stored messages), so a
// cleared chat kept showing its last message. WA Web keeps the row, its time
// and its place in the list, with no preview and nothing unread.
func (acc *Account) clearChatPreview(jid string) {
	acc.emptyChatPreview(jid)
	acc.db.Exec(`UPDATE chats SET unread_mentions = 0,
			unread_count = CASE WHEN COALESCE(marked_unread, 0) = 1 THEN unread_count ELSE 0 END
		WHERE jid = ?`, jid)
}

func (acc *Account) emptyChatPreview(jid string) {
	acc.db.Exec(`UPDATE chats SET
			preview_snippet = '', preview_sender = '', preview_from_me = 0,
			preview_is_reaction = 0, preview_reaction_emoji = ''
		WHERE jid = ?`, jid)
}

func (acc *Account) UpdateAllChatSnippets() {
	rows, err := acc.db.Query(`SELECT jid FROM chats`)
	if err != nil {
		return
	}
	var jids []string
	for rows.Next() {
		var jid string
		if rows.Scan(&jid) == nil {
			jids = append(jids, jid)
		}
	}
	rows.Close()
	for _, jid := range jids {
		acc.UpdateChatSnippet(jid)
	}
}

func (acc *Account) setMessageMediaPath(id, path string) error {
	_, err := acc.db.Exec(`UPDATE messages SET media_path = ? WHERE id = ?`, path, id)
	return err
}

func (acc *Account) getMessageRaw(id string) (raw []byte, jid string, senderJID string, fromMe bool, err error) {
	err = acc.db.QueryRow(`SELECT raw, jid, COALESCE(sender_jid, ''), from_me FROM messages WHERE id = ?`, id).
		Scan(&raw, &jid, &senderJID, &fromMe)
	return
}

type messageOrigin struct {
	FromMe    bool
	SenderJID string
}

// lookupMessageOrigins is lookupMessageOrigin for a batch of messages, keyed
// by id; ids we don't have are simply absent.
func (acc *Account) lookupMessageOrigins(ids []string) map[string]messageOrigin {
	result := map[string]messageOrigin{}
	const chunk = 900
	for start := 0; start < len(ids); start += chunk {
		part := ids[start:min(start+chunk, len(ids))]
		args := make([]interface{}, len(part))
		for i, id := range part {
			args[i] = id
		}
		placeholders := strings.TrimSuffix(strings.Repeat("?,", len(part)), ",")
		rows, err := acc.db.Query(`SELECT id, from_me, COALESCE(sender_jid, '') FROM messages WHERE id IN (`+placeholders+`)`, args...)
		if err != nil {
			log.Println("Error looking up quoted messages:", err)
			continue
		}
		for rows.Next() {
			var id string
			var origin messageOrigin
			if rows.Scan(&id, &origin.FromMe, &origin.SenderJID) == nil {
				result[id] = origin
			}
		}
		rows.Close()
	}
	return result
}

func (acc *Account) getMessageForQuote(id string) (msg *waE2E.Message, senderJID string, preview string, err error) {
	var raw []byte
	var text string
	rawErr := acc.db.QueryRow(`SELECT raw, COALESCE(sender_jid, ''), COALESCE(text, '') FROM messages WHERE id = ?`, id).
		Scan(&raw, &senderJID, &text)
	if rawErr != nil {
		err = rawErr
		return
	}
	preview = text
	msg = &waE2E.Message{}
	if len(raw) > 0 {
		if unmarshalErr := proto.Unmarshal(raw, msg); unmarshalErr == nil {
			extracted := acc.extractText(msg)
			if extracted != "" {
				preview = extracted
			}
		} else {
			msg = &waE2E.Message{Conversation: proto.String(text)}
		}
	} else {
		msg = &waE2E.Message{Conversation: proto.String(text)}
	}
	msg = prepareForQuote(msg)
	return
}

// prepareForQuote trims a stored message down to what WhatsApp Web puts in
// ContextInfo.QuotedMessage. Web rebuilds the quote from its message model
// (WAWebE2EProtoGenerator, msgContext "quoted") rather than copying the
// message as received, so the quote never carries:
//   - messageContextInfo: Web leaves the messageSecret out of quotes, and the
//     device-list metadata is per-send, not part of the message;
//   - the quoted message's own reply chain or other context - its
//     ContextInfo is rebuilt with nothing but its mentions;
//   - the device-sent/ephemeral wrappers it arrived in.
func prepareForQuote(msg *waE2E.Message) *waE2E.Message {
	if msg == nil {
		return nil
	}
	msg = proto.Clone(msg).(*waE2E.Message)
	for {
		if inner := msg.GetDeviceSentMessage().GetMessage(); inner != nil {
			msg = inner
			continue
		}
		if inner := msg.GetEphemeralMessage().GetMessage(); inner != nil {
			msg = inner
			continue
		}
		break
	}
	msg.MessageContextInfo = nil
	if ctx := getContextInfo(msg); ctx != nil {
		mentioned, groupMentions := ctx.GetMentionedJID(), ctx.GetGroupMentions()
		proto.Reset(ctx)
		ctx.MentionedJID, ctx.GroupMentions = mentioned, groupMentions
	}
	return msg
}

func (acc *Account) getReactionsForMessageIDs(ids []string) map[string][]ReactionInfo {
	result := map[string][]ReactionInfo{}
	names := map[string]string{}
	const chunk = 900
	for start := 0; start < len(ids); start += chunk {
		part := ids[start:min(start+chunk, len(ids))]
		args := make([]interface{}, len(part))
		for i, id := range part {
			args[i] = id
		}
		placeholders := strings.TrimSuffix(strings.Repeat("?,", len(part)), ",")
		rows, err := acc.db.Query(`SELECT message_id, reactor_jid, emoji, timestamp FROM reactions WHERE message_id IN (`+placeholders+`) AND emoji != ''`, args...)
		if err != nil {
			log.Println("Error loading reactions:", err)
			continue
		}
		for rows.Next() {
			var messageID, reactorJID, emoji string
			var ts int64
			if err := rows.Scan(&messageID, &reactorJID, &emoji, &ts); err == nil {
				result[messageID] = append(result[messageID], ReactionInfo{
					ReactorJID: reactorJID,
					Emoji:      emoji,
					Timestamp:  ts,
				})
			}
		}
		rows.Close()
	}
	// Names are looked up with the rows closed, as that runs queries of its own.
	for _, list := range result {
		for i := range list {
			jid := list[i].ReactorJID
			name, ok := names[jid]
			if !ok {
				name = jid
				if jid == "me" {
					name = "You"
				} else if parsed, perr := types.ParseJID(jid); perr == nil {
					name = acc.resolveDisplayName(parsed)
				}
				names[jid] = name
			}
			list[i].ReactorName = name
		}
	}
	return result
}

func (acc *Account) upsertReaction(messageID, chatJID, reactorJID, emoji string, ts int64) error {
	if emoji == "" {
		_, err := acc.db.Exec(`DELETE FROM reactions WHERE message_id = ? AND reactor_jid = ?`, messageID, reactorJID)
		return err
	}
	_, err := acc.db.Exec(`INSERT INTO reactions (message_id, chat_jid, reactor_jid, emoji, timestamp) VALUES (?, ?, ?, ?, ?)
		ON CONFLICT(message_id, reactor_jid) DO UPDATE SET emoji = excluded.emoji, timestamp = excluded.timestamp`,
		messageID, chatJID, reactorJID, emoji, ts)
	return err
}

func (acc *Account) updateChatReactionPreview(chatJID, reactedMessageID, reactorJID, emoji string, reactorIsFromMe bool) {
	if emoji == "" {
		acc.db.Exec(`UPDATE chats SET preview_is_reaction = 0, preview_reaction_emoji = '' WHERE jid = ?`, chatJID)
		acc.UpdateChatSnippet(chatJID)
		return
	}
	var text, mediaType string
	var isDeleted int
	err := acc.db.QueryRow(`SELECT COALESCE(text, ''), COALESCE(media_type, ''), is_deleted FROM messages WHERE id = ?`, reactedMessageID).Scan(&text, &mediaType, &isDeleted)
	if err != nil || isDeleted == 1 {
		return
	}
	if text == "" {
		switch mediaType {
		case "image":
			text = "[Photo]"
		case "video":
			text = "[Video]"
		case "voice":
			text = "[Voice Message]"
		case "audio":
			text = "[Audio]"
		case "document":
			text = "[Document]"
		case "sticker":
			text = "[Sticker]"
		default:
			if mediaType != "" {
				text = "[Media]"
			}
		}
	}
	if text == "" {
		return
	}
	fromMe := 0
	if reactorIsFromMe {
		fromMe = 1
	}
	acc.db.Exec(`UPDATE chats SET
			preview_snippet = ?,
			preview_sender = ?,
			preview_from_me = ?,
			preview_is_reaction = 1,
			preview_reaction_emoji = ?
		WHERE jid = ?`, text, reactorJID, fromMe, emoji, chatJID)
}

// upsertContactCacheRow keeps the local contacts_cache table (used for fast,
// offline-friendly get_contacts/check_contacts responses) in sync. A real
// name is never downgraded to an empty one or to the "+<phone>" placeholder
// callers use when they don't know the name. Nor is a business ever turned
// back into a person: most callers (push names, address-book edits) don't
// know either way and pass false.
func (acc *Account) upsertContactCacheRow(jid, name, phone string, isBusiness bool) error {
	return upsertContactCacheRowWith(acc.db, jid, name, phone, isBusiness)
}

func upsertContactCacheRowWith(ex sqlExecer, jid, name, phone string, isBusiness bool) error {
	_, err := ex.Exec(`INSERT INTO contacts_cache (jid, name, phone, is_business, updated_at) VALUES (?, ?, ?, ?, ?)
		ON CONFLICT(jid) DO UPDATE SET
			name = CASE
				WHEN (excluded.name = '' OR excluded.name LIKE '+%')
					AND COALESCE(contacts_cache.name, '') != '' AND contacts_cache.name NOT LIKE '+%'
				THEN contacts_cache.name
				ELSE excluded.name
			END,
			phone = COALESCE(NULLIF(excluded.phone, ''), contacts_cache.phone),
			is_business = MAX(COALESCE(contacts_cache.is_business, 0), excluded.is_business),
			updated_at = excluded.updated_at
		WHERE (CASE
				WHEN (excluded.name = '' OR excluded.name LIKE '+%')
					AND COALESCE(contacts_cache.name, '') != '' AND contacts_cache.name NOT LIKE '+%'
				THEN contacts_cache.name
				ELSE excluded.name
			END) IS NOT contacts_cache.name
			OR COALESCE(NULLIF(excluded.phone, ''), contacts_cache.phone) IS NOT contacts_cache.phone
			OR MAX(COALESCE(contacts_cache.is_business, 0), excluded.is_business) IS NOT contacts_cache.is_business`,
		jid, name, phone, isBusiness, time.Now().Unix())
	return err
}

func (acc *Account) deleteContactCacheRow(jid string) error {
	_, err := acc.db.Exec(`DELETE FROM contacts_cache WHERE jid = ?`, jid)
	return err
}

func (acc *Account) updateContactAvatarCache(jid, avatarPath, avatarID string) error {
	_, err := acc.db.Exec(`INSERT INTO contacts_cache (jid, avatar_path, avatar_id, updated_at) VALUES (?, ?, ?, ?)
		ON CONFLICT(jid) DO UPDATE SET avatar_path=excluded.avatar_path, avatar_id=excluded.avatar_id, updated_at=excluded.updated_at`,
		jid, avatarPath, avatarID, time.Now().Unix())
	return err
}

func (acc *Account) updateContactAboutCache(jid, about string) error {
	_, err := acc.db.Exec(`INSERT INTO contacts_cache (jid, about, updated_at) VALUES (?, ?, ?)
		ON CONFLICT(jid) DO UPDATE SET about=excluded.about, updated_at=excluded.updated_at`,
		jid, about, time.Now().Unix())
	return err
}

func (acc *Account) getCachedAvatarPath(jid string) string {
	var path string
	acc.db.QueryRow(`SELECT COALESCE(avatar_path, '') FROM contacts_cache WHERE jid = ?`, jid).Scan(&path)
	return path
}

// isPSAJID reports the official WhatsApp account (0@s.whatsapp.net); WA Web
// treats it as a name-only account, never a phone number.
func isPSAJID(jid types.JID) bool {
	jid = jid.ToNonAD()
	return jid == types.PSAJID || jid == types.LegacyPSAJID
}

func (acc *Account) resolveDisplayName(jid types.JID) string {
	jid = jid.ToNonAD()
	if acc.wa() != nil && acc.wa().Store != nil && acc.wa().Store.ID != nil {
		if (jid.Server == types.DefaultUserServer && jid.User == acc.wa().Store.ID.User) || (jid.Server == types.HiddenUserServer && jid.User == acc.wa().Store.GetLID().User) {
			return "You"
		}
	}
	if isPSAJID(jid) {
		return "WhatsApp"
	}
	// Meta AI's bot JID has no phone number and whatsmeow only learns its
	// pushname ("Meta AI") from the notify attribute on its first reply -
	// until then this fell through to the "+<user>" phone-number fallback
	// below, showing a bogus number for a JID that was never a phone number.
	if jid.Server == types.BotServer && (jid.User == types.NewMetaAIJID.User || jid.User == types.TeeMetaAIJID.User) {
		return "Meta AI"
	}
	if jid.Server == types.GroupServer {
		var name string
		if acc.db != nil {
			acc.db.QueryRow(`SELECT COALESCE(name, '') FROM chats WHERE jid = ?`, jid.String()).Scan(&name)
		}
		if name != "" {
			return name
		}
	}
	if jid.Server == types.NewsletterServer {
		var name string
		if acc.db != nil {
			acc.db.QueryRow(`SELECT COALESCE(name, '') FROM chats WHERE jid = ?`, jid.String()).Scan(&name)
		}
		return cmp.Or(name, "Channel")
	}
	contactJID := jid
	var twin types.JID
	redactedPhone := ""
	if acc.wa() != nil && acc.wa().Store != nil && acc.wa().Store.LIDs != nil {
		switch jid.Server {
		case types.HiddenUserServer:
			if pn, err := acc.wa().Store.LIDs.GetPNForLID(context.Background(), jid); err == nil && !pn.IsEmpty() {
				contactJID = pn
				twin = jid
			}
		case types.DefaultUserServer:
			if lid, err := acc.wa().Store.LIDs.GetLIDForPN(context.Background(), jid); err == nil && !lid.IsEmpty() {
				twin = lid
			}
		}
	}
	if acc.wa() != nil && acc.wa().Store != nil && acc.wa().Store.Contacts != nil {
		pushName, businessName := "", ""
		for _, candidate := range []types.JID{contactJID, twin} {
			if candidate.IsEmpty() {
				continue
			}
			info, err := acc.wa().Store.Contacts.GetContact(context.Background(), candidate)
			if err != nil || !info.Found {
				continue
			}
			if info.FullName != "" {
				return info.FullName
			}
			pushName = cmp.Or(pushName, info.PushName)
			businessName = cmp.Or(businessName, info.BusinessName)
			redactedPhone = cmp.Or(redactedPhone, info.RedactedPhone)
		}
		if name := cmp.Or(pushName, businessName); name != "" {
			return name
		}
	}
	var name, phone string
	if acc.db != nil {
		_ = acc.db.QueryRow(`SELECT name, phone FROM contacts_cache WHERE (jid = ? OR jid = ?) AND (name != '' OR phone != '') LIMIT 1`, jid.String(), contactJID.String()).Scan(&name, &phone)
		if name != "" {
			return name
		}
	}
	// WA Web shows an unsaved person's username before their number
	// (getFormattedUsernameOrPhone).
	if username := acc.shownUsername(jid); username != "" {
		return username
	}
	if acc.db != nil {
		if phone != "" {
			return "+" + phone
		}
	}
	if contactJID.Server != "g.us" && contactJID.Server != "lid" && contactJID.Server != "" && contactJID.User != "" {
		return "+" + contactJID.User
	}
	if redactedPhone != "" {
		return redactedPhone
	}
	return jid.String()
}

func (acc *Account) removeOrphanedDeviceRows() {
	rows, err := acc.db.Query(`SELECT m.name, f."from"
		FROM sqlite_master m, pragma_foreign_key_list(m.name) f
		WHERE m.type = 'table' AND f."table" = 'whatsmeow_device'`)
	if err != nil {
		log.Println("Orphan cleanup: listing foreign keys failed:", err)
		return
	}
	type ref struct{ table, column string }
	var refs []ref
	for rows.Next() {
		var r ref
		if rows.Scan(&r.table, &r.column) == nil {
			refs = append(refs, r)
		}
	}
	rows.Close()
	for _, r := range refs {
		res, err := acc.db.Exec(fmt.Sprintf(`DELETE FROM %q WHERE %q NOT IN (SELECT jid FROM whatsmeow_device)`, r.table, r.column))
		if err != nil {
			log.Printf("Orphan cleanup of %s failed: %v", r.table, err)
			continue
		}
		if n, _ := res.RowsAffected(); n > 0 {
			log.Printf("Orphan cleanup: removed %d rows from %s left by old device pairings", n, r.table)
		}
	}
}

func (acc *Account) saveChatLockSecretCode(b []byte) error {
	_, err := acc.db.Exec(`INSERT INTO app_settings (key, value) VALUES ('chat_lock_secret_code', ?) ON CONFLICT(key) DO UPDATE SET value=excluded.value`, b)
	return err
}

func (acc *Account) clearChatLockSecretCode() error {
	_, err := acc.db.Exec(`DELETE FROM app_settings WHERE key = 'chat_lock_secret_code'`)
	return err
}

func (acc *Account) saveChatLockHide(hide bool) error {
	v := "0"
	if hide {
		v = "1"
	}
	_, err := acc.db.Exec(`INSERT INTO app_settings (key, value) VALUES ('chat_lock_hide', ?) ON CONFLICT(key) DO UPDATE SET value=excluded.value`, []byte(v))
	return err
}

func (acc *Account) getChatLockHide() bool {
	var b []byte
	if err := acc.db.QueryRow(`SELECT value FROM app_settings WHERE key = 'chat_lock_hide'`).Scan(&b); err != nil {
		return false
	}
	return string(b) == "1"
}

func (acc *Account) getChatLockSecretCode() ([]byte, error) {
	var b []byte
	err := acc.db.QueryRow(`SELECT value FROM app_settings WHERE key = 'chat_lock_secret_code'`).Scan(&b)
	if err == sql.ErrNoRows {
		return nil, nil
	}
	return b, err
}

// backfillAlbumAssociation links photos and videos stored before the album
// association was read to their album header, so an album that showed as a
// pile of single photos groups the way WA Web shows it.
func (acc *Account) backfillAlbumAssociation() {
	rows, err := acc.db.Query(`SELECT id, jid, raw FROM messages
		WHERE media_type IN ('image', 'video') AND COALESCE(album_id, '') = '' AND raw IS NOT NULL AND length(raw) > 0`)
	if err != nil {
		return
	}
	type link struct{ id, jid, album string }
	var links []link
	for rows.Next() {
		var id, jid string
		var raw []byte
		if rows.Scan(&id, &jid, &raw) != nil {
			continue
		}
		msg := &waE2E.Message{}
		if proto.Unmarshal(raw, msg) != nil {
			continue
		}
		if album := albumParentID(msg); album != "" {
			links = append(links, link{id, jid, album})
		}
	}
	rows.Close()
	for _, l := range links {
		acc.db.Exec("UPDATE messages SET album_id = ? WHERE id = ? AND jid = ?", l.album, l.id, l.jid)
	}
}
