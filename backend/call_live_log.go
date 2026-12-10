package main

import (
	"fmt"
	"log"
	"strings"
	"time"

	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
)

// Live call history. Synced call_log records (call_log.go) only arrive once
// the phone writes them, which can be well after the call - or never, for a
// call only this device saw. So every call this device rings for or places is
// also written straight into its chat as soon as it ends, as the same kind of
// "call:<callID>" row. When the phone's own record for the call syncs in, it
// lands on the same row and replaces ours. A call this device placed is also
// written to app state like WA Web does (call_log_sync_out.go), since only
// the placing device knows about it.

type liveCall struct {
	chatJID       string
	creator       string // Who placed the call, empty when not known (calls joined later).
	keyChat       string // The chat WA Web keys the call log message under; see callLogKeyChat.
	incoming      bool
	video         bool
	group         bool
	started       time.Time
	connected     time.Time
	localReject   bool
	localHangup   bool
	rejectedByOwn bool
	// roster is every group call participant seen, by JID, with the last
	// state the server gave; it fills the synced call log record.
	roster map[string]string
}

// trackLiveCall starts tracking a call this device rings for or places.
// creator is whoever placed it; leave it empty when that isn't known, and a
// delete of the call then stays on this device.
func (acc *Account) trackLiveCall(callID string, chatJID, creator types.JID, incoming, video, group bool) {
	if callID == "" || chatJID.IsEmpty() {
		return
	}
	creatorStr, keyChat := liveCallKey(chatJID, creator)
	acc.liveCallsMu.Lock()
	acc.liveCalls[callID] = &liveCall{
		chatJID:  acc.preferPN(chatJID).String(),
		creator:  creatorStr,
		keyChat:  keyChat,
		incoming: incoming,
		video:    video,
		group:    group,
		started:  time.Now(),
	}
	acc.liveCallsMu.Unlock()
}

// liveCallKey is the creator and key chat of a call log message for a call
// this device saw, matching what WA Web writes for its own live calls: the
// group for a group call, otherwise the other person.
func liveCallKey(chatJID, creator types.JID) (string, string) {
	if creator.IsEmpty() {
		return "", ""
	}
	return creator.ToNonAD().String(), chatJID.ToNonAD().String()
}

func (acc *Account) updateLiveCall(callID string, fn func(*liveCall)) {
	acc.liveCallsMu.Lock()
	if c := acc.liveCalls[callID]; c != nil {
		fn(c)
	}
	acc.liveCallsMu.Unlock()
}

func (acc *Account) noteOwnDeviceReject(evt interface{}) {
	rej, ok := evt.(*events.CallReject)
	if !ok || !acc.isOwnJID(rej.From) {
		return
	}
	acc.updateLiveCall(rej.CallID, func(c *liveCall) {
		if c.incoming {
			c.rejectedByOwn = true
		}
	})
}

func (acc *Account) noteOfflineMissedCall(evt interface{}) {
	offer, ok := evt.(*events.CallOffer)
	if !ok || offer.CallID == "" {
		return
	}
	silent := isSilentLightweightOffer(offer)
	// An offer held past WA's expiry is not rung either; it is a missed call.
	expired := offer.OfferExpired(offer.Group != nil)
	if !offer.Offline && !silent && !expired {
		return
	}
	chatJID := offer.CallCreator
	if chatJID.IsEmpty() {
		chatJID = offer.From
	}
	if offer.Group != nil && !offer.Group.GroupJID.IsEmpty() {
		chatJID = offer.Group.GroupJID
	} else if !offer.GroupJID.IsEmpty() {
		chatJID = offer.GroupJID
	}
	if chatJID.IsEmpty() {
		return
	}
	started := offer.Timestamp
	if started.IsZero() {
		started = time.Now()
	}
	creatorStr, keyChat := liveCallKey(chatJID, offer.CallCreator)
	c := &liveCall{
		chatJID:  acc.preferPN(chatJID).String(),
		creator:  creatorStr,
		keyChat:  keyChat,
		incoming: true,
		video:    offer.Video,
		group:    offer.Group != nil,
		started:  started,
	}
	text := liveCallText(c, "", started)
	if silent {
		log.Printf("Call %s started silently (lightweight offer); logging it as missed", offer.CallID)
	} else {
		log.Printf("Call %s rang while offline; logging it as missed", offer.CallID)
	}
	acc.storeLiveCallRow(offer.CallID, c, text, liveCallResult(c, ""), 0)
}

// isSilentLightweightOffer reports a lightweight group offer with <silence>
// (e.g. vc_wave_all): WhatsApp's notice that a group call started without
// ringing us, which WA's engine logs as a missed call.
func isSilentLightweightOffer(offer *events.CallOffer) bool {
	if offer.Data == nil || offer.Data.AttrGetter().OptionalString("lightweight") != "1" {
		return false
	}
	_, ok := offer.Data.GetOptionalChildByTag("silence")
	return ok
}

func (acc *Account) finishLiveCall(callID, reason string) string {
	acc.liveCallsMu.Lock()
	c := acc.liveCalls[callID]
	delete(acc.liveCalls, callID)
	acc.liveCallsMu.Unlock()
	if c == nil {
		return ""
	}
	now := time.Now()
	text := liveCallText(c, reason, now)
	result := liveCallResult(c, reason)
	duration := liveCallDuration(c, now)
	acc.storeLiveCallRow(callID, c, text, result, duration)
	acc.syncPlacedCallLog(callID, c, result, duration)
	return text
}

func liveCallText(c *liveCall, reason string, now time.Time) string {
	kind := "Voice call"
	if c.video {
		kind = "Video call"
	}
	if c.group {
		kind = "Group " + strings.ToLower(kind)
	}
	lower := strings.ToLower(kind)

	if !c.connected.IsZero() {
		direction := "Outgoing"
		if c.incoming {
			direction = "Incoming"
		}
		if d := callDurationText(int64(now.Sub(c.connected).Seconds())); d != "" {
			return fmt.Sprintf("%s %s, %s", direction, lower, d)
		}
		return fmt.Sprintf("%s %s", direction, lower)
	}

	if c.incoming {
		switch {
		case reason == "accepted_elsewhere":
			return fmt.Sprintf("%s, answered on another device", kind)
		case c.rejectedByOwn:
			return fmt.Sprintf("%s, declined on another device", kind)
		case c.localReject:
			return fmt.Sprintf("%s, you declined", kind)
		}
		return fmt.Sprintf("Missed %s", lower)
	}

	switch {
	case c.localHangup:
		return fmt.Sprintf("%s, cancelled", kind)
	case reason == "rejected" || reason == "busy":
		return fmt.Sprintf("%s, declined", kind)
	case strings.HasPrefix(reason, "server:") || reason == "offer_failed" || reason == "connection_lost":
		return fmt.Sprintf("%s, failed", kind)
	}
	return fmt.Sprintf("%s, no answer", kind)
}

func liveCallResult(c *liveCall, reason string) string {
	if !c.connected.IsZero() {
		return "connected"
	}
	if c.incoming {
		switch {
		case reason == "accepted_elsewhere":
			return "accepted_elsewhere"
		case c.rejectedByOwn || c.localReject:
			return "rejected"
		}
		return "missed"
	}
	switch {
	case c.localHangup:
		return "cancelled"
	case reason == "rejected" || reason == "busy":
		return "rejected"
	case strings.HasPrefix(reason, "server:") || reason == "offer_failed" || reason == "connection_lost":
		return "failed"
	}
	return "missed"
}

func liveCallDuration(c *liveCall, now time.Time) int64 {
	if c.connected.IsZero() {
		return 0
	}
	return int64(now.Sub(c.connected).Seconds())
}

func (acc *Account) storeLiveCallRow(callID string, c *liveCall, text, result string, duration int64) {
	if acc.callDeleted(callID) {
		return
	}
	id := "call:" + callID
	ts := c.started.Unix()
	fromMe := !c.incoming
	res, err := acc.db.Exec(`INSERT INTO messages (id, jid, from_me, text, timestamp, sender_jid, status, media_type)
		VALUES (?, ?, ?, ?, ?, '', 'sent', 'call') ON CONFLICT(id) DO NOTHING`,
		id, c.chatJID, fromMe, text, ts)
	if err != nil {
		log.Printf("live call log: storing %s failed: %v", callID, err)
		return
	}
	if n, _ := res.RowsAffected(); n == 0 {
		return
	}
	acc.storeCallRecord(callRecord{
		CallID: callID, JID: c.chatJID, FromMe: fromMe, IsVideo: c.video, IsGroup: c.group,
		Result: result, Duration: duration, Timestamp: ts, Text: text,
		Creator: c.creator, KeyChat: c.keyChat,
	})
	acc.db.Exec(`INSERT INTO chats (jid, timestamp, unread_count, preview_snippet, preview_sender, preview_from_me) VALUES (?, ?, 0, ?, '', ?)
		ON CONFLICT(jid) DO UPDATE SET
			timestamp=MAX(timestamp, excluded.timestamp),
			preview_snippet=excluded.preview_snippet,
			preview_sender='',
			preview_from_me=excluded.preview_from_me,
			preview_is_reaction=0,
			preview_reaction_emoji=''`,
		c.chatJID, ts, text, boolToInt(fromMe))
	var chatName string
	acc.db.QueryRow(`SELECT COALESCE(name, '') FROM chats WHERE jid = ?`, c.chatJID).Scan(&chatName)
	acc.broadcastChats()
	acc.broadcastEvent("message", map[string]interface{}{
		"jid":       c.chatJID,
		"from":      "",
		"id":        id,
		"text":      text,
		"from_me":   fromMe,
		"timestamp": ts,
		"has_media": false,
		"mediaType": "call",
		"chatName":  chatName,
		"call_id":   callID,
		"is_video":  c.video,
	})
}
