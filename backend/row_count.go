package main

import (
	"sort"
	"strings"
	"sync"
	"time"
)

// The open chat's message list is numbered as a whole ("12 of 5000"), so
// every page sent to the UI carries how many list rows come before and after
// it. Counting them means walking the whole chat (day dividers and albums
// fold several messages into one row), which used to be two full scans of
// the chat per page. Now one scan builds rowShapes for the chat and later
// pages count from memory, until the chat's messages change.
//
// message_row_versions is bumped by triggers on every insert/delete and on
// updates of the columns the count reads, so a cached chat is rebuilt
// exactly when its rows could count differently.

type rowShape struct {
	ts      int64
	day     int32
	id      string
	sender  string
	albumID string
	fromMe  bool
	media   bool
	legacy  bool
}

type rowShapeCache struct {
	mu      sync.Mutex
	key     string
	version int64
	rows    []rowShape
}

func (acc *Account) migrateRowVersions() {
	acc.db.Exec(`CREATE TABLE IF NOT EXISTS message_row_versions (jid TEXT PRIMARY KEY, version INTEGER NOT NULL DEFAULT 0)`)
	bump := func(which string) string {
		return `INSERT INTO message_row_versions (jid, version) VALUES (COALESCE(` + which + `.jid, ''), 1)
			ON CONFLICT(jid) DO UPDATE SET version = version + 1;`
	}
	acc.db.Exec(`CREATE TRIGGER IF NOT EXISTS messages_row_version_insert AFTER INSERT ON messages BEGIN ` + bump("NEW") + ` END`)
	acc.db.Exec(`CREATE TRIGGER IF NOT EXISTS messages_row_version_delete AFTER DELETE ON messages BEGIN ` + bump("OLD") + ` END`)
	acc.db.Exec(`CREATE TRIGGER IF NOT EXISTS messages_row_version_update
		AFTER UPDATE OF id, jid, timestamp, from_me, sender_jid, album_id, media_type, text, is_deleted, quoted_id ON messages
		BEGIN ` + bump("OLD") + bump("NEW") + ` END`)
}

func (acc *Account) countAround(jid string, page []MessageJSON) (older, newer int) {
	if len(page) == 0 {
		return 0, 0
	}
	rows := acc.chatRowShapes(jid)
	first, last := page[0], page[len(page)-1]
	before := sort.Search(len(rows), func(i int) bool { return !shapeBefore(rows[i], first.Timestamp, first.ID) })
	after := sort.Search(len(rows), func(i int) bool { return shapeAfter(rows[i], last.Timestamp, last.ID) })
	older = countListRows(rows[:before], localDay(first.Timestamp))
	newer = countListRows(rows[max(after, before):], localDay(last.Timestamp))
	return older, newer
}

func shapeBefore(r rowShape, ts int64, id string) bool {
	return r.ts < ts || (r.ts == ts && r.id < id)
}

func shapeAfter(r rowShape, ts int64, id string) bool {
	return r.ts > ts || (r.ts == ts && r.id > id)
}

func localDay(ts int64) int32 {
	y, m, d := time.Unix(ts, 0).Local().Date()
	return int32(y*10000 + int(m)*100 + d)
}

// chatRowShapes is every message of the chat (all its addresses) in list
// order, from the cache when the chat hasn't changed since it was built.
func (acc *Account) chatRowShapes(jid string) []rowShape {
	inClause, jidArgs := acc.chatJIDInClause(jid)
	var key strings.Builder
	for _, a := range jidArgs {
		key.WriteString(a.(string))
		key.WriteByte('\n')
	}
	var version int64
	acc.db.QueryRow(`SELECT COALESCE(SUM(version), 0) FROM message_row_versions WHERE jid IN (`+inClause+`)`, jidArgs...).Scan(&version)

	c := &acc.rowShapes
	c.mu.Lock()
	if c.key == key.String() && c.version == version && c.rows != nil {
		rows := c.rows
		c.mu.Unlock()
		return rows
	}
	c.mu.Unlock()

	rows := acc.loadRowShapes(inClause, jidArgs)
	c.mu.Lock()
	c.key, c.version, c.rows = key.String(), version, rows
	c.mu.Unlock()
	return rows
}

func (acc *Account) loadRowShapes(inClause string, jidArgs []any) []rowShape {
	rows, err := acc.db.Query(`SELECT id, timestamp, COALESCE(from_me, 0), COALESCE(sender_jid, ''), COALESCE(album_id, ''),
			COALESCE(media_type, ''), substr(COALESCE(text, ''), 1, 7), COALESCE(is_deleted, 0),
			COALESCE(length(text), 0), COALESCE(quoted_id, '')
		FROM messages WHERE jid IN (`+inClause+`) ORDER BY timestamp ASC, id ASC`, jidArgs...)
	if err != nil {
		return []rowShape{}
	}
	defer rows.Close()
	out := []rowShape{}
	senders := map[string]string{}
	for rows.Next() {
		var r rowShape
		var mediaType, prefix, quotedID string
		var deleted, textLen int
		if rows.Scan(&r.id, &r.ts, &r.fromMe, &r.sender, &r.albumID, &mediaType, &prefix, &deleted, &textLen, &quotedID) != nil {
			continue
		}
		r.day = localDay(r.ts)
		if s, ok := senders[r.sender]; ok {
			r.sender = s
		} else {
			senders[r.sender] = r.sender
		}
		r.media = deleted == 0 && (mediaType == "image" || mediaType == "video" ||
			strings.HasPrefix(prefix, "[Photo]") || strings.HasPrefix(prefix, "[Image]") || strings.HasPrefix(prefix, "[Video]"))
		r.legacy = r.media && r.albumID == "" && quotedID == "" && textLen == 7 &&
			(prefix == "[Photo]" || prefix == "[Image]" || prefix == "[Video]")
		out = append(out, r)
	}
	return out
}

// countListRows is how many rows the UI shows for these messages: a divider
// per day (except skipDay, the day the loaded page already shows), one row
// per message, but one per album and per run of four or more captionless
// photos (see whatsnap::cluster_legacy_albums).
func countListRows(rows []rowShape, skipDay int32) int {
	count := 0
	day := int32(-1)
	var prev *rowShape
	var run *rowShape
	runLen := 0
	flushRun := func() {
		if runLen >= 4 {
			count += runLen / 102
			if rest := runLen % 102; rest >= 4 {
				count++
			} else {
				count += rest
			}
		} else {
			count += runLen
		}
		run, runLen = nil, 0
	}
	for i := range rows {
		m := &rows[i]
		if d := m.day; d != day {
			day = d
			prev = nil
			if d != skipDay {
				count++
			}
		}
		if !m.media {
			flushRun()
			prev = nil
			count++
			continue
		}
		if m.legacy {
			if run != nil && !(run.fromMe == m.fromMe && run.sender == m.sender && m.ts-run.ts <= 600) {
				flushRun()
			}
			run = m
			runLen++
			prev = nil
			continue
		}
		flushRun()
		sameAlbum := prev != nil && prev.fromMe == m.fromMe && prev.sender == m.sender && m.albumID != "" && prev.albumID == m.albumID
		if !sameAlbum {
			count++
		}
		prev = m
	}
	flushRun()
	return count
}
