package main

import (
	"context"
	"log"
	"strings"

	"go.mau.fi/whatsmeow"
	waBinary "go.mau.fi/whatsmeow/binary"
	"go.mau.fi/whatsmeow/proto/waCommon"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"google.golang.org/protobuf/proto"
)

const maxStatusMentions = 5

// normalizeStatusMentions keeps at most five distinct contact or group JIDs,
// skipping own addresses, broadcasts, channels, and malformed entries.
func (acc *Account) normalizeStatusMentions(raw []string) []types.JID {
	if len(raw) == 0 {
		return nil
	}
	seen := make(map[string]bool, len(raw))
	out := make([]types.JID, 0, min(len(raw), maxStatusMentions))
	for _, s := range raw {
		s = strings.TrimSpace(s)
		if s == "" {
			continue
		}
		jid, err := types.ParseJID(s)
		if err != nil || jid.User == "" {
			continue
		}
		jid = jid.ToNonAD()
		if jid.Server != types.DefaultUserServer && jid.Server != types.HiddenUserServer && jid.Server != types.GroupServer {
			continue
		}
		if acc != nil && acc.isOwnJID(jid) {
			continue
		}
		key := jid.String()
		if seen[key] {
			continue
		}
		seen[key] = true
		out = append(out, jid)
		if len(out) >= maxStatusMentions {
			break
		}
	}
	return out
}

// statusMentionRecipients ensures everyone mentioned (and members of mentioned
// groups) is included in the status@broadcast fanout, since <mentioned_users>
// alone does not grant delivery.
func (acc *Account) statusMentionRecipients(ctx context.Context, base, mentions []types.JID) []types.JID {
	if len(mentions) == 0 {
		return base
	}
	seen := make(map[types.JID]bool, len(base)+len(mentions))
	out := make([]types.JID, 0, len(base)+len(mentions))
	add := func(jid types.JID) {
		jid = jid.ToNonAD()
		if jid.IsEmpty() || jid.User == "" {
			return
		}
		if jid.Server == types.HiddenUserServer {
			if pn := acc.storeTwin(jid); !pn.IsEmpty() {
				jid = pn.ToNonAD()
			}
		}
		if jid.Server != types.DefaultUserServer && jid.Server != types.HiddenUserServer {
			return
		}
		if acc.isOwnJID(jid) || seen[jid] {
			return
		}
		seen[jid] = true
		out = append(out, jid)
	}
	for _, jid := range base {
		add(jid)
	}
	for _, target := range mentions {
		if target.Server == types.GroupServer {
			cli := acc.wa()
			if cli == nil {
				continue
			}
			info, err := cli.GetGroupInfo(ctx, target)
			if err != nil {
				log.Printf("Status mention: couldn't load members for group %s: %v", target, err)
				continue
			}
			for _, p := range info.Participants {
				if !p.PhoneNumber.IsEmpty() {
					add(p.PhoneNumber)
				} else {
					add(p.JID)
				}
			}
			continue
		}
		add(target)
	}
	return out
}

// buildStatusSendExtra merges status_setting and <mentioned_users> into one
// <meta> node so whatsmeow does not emit two sibling <meta> elements.
func buildStatusSendExtra(id string, recipients []types.JID, mediaHandle, setting string, mentions []types.JID) whatsmeow.SendRequestExtra {
	extra := whatsmeow.SendRequestExtra{
		ID:               id,
		MediaHandle:      mediaHandle,
		StatusRecipients: recipients,
	}
	if len(mentions) == 0 {
		extra.StatusSetting = setting
		return extra
	}
	attrs := waBinary.Attrs{}
	if setting != "" {
		attrs["status_setting"] = setting
	}
	toNodes := make([]waBinary.Node, 0, len(mentions))
	for _, jid := range mentions {
		toNodes = append(toNodes, waBinary.Node{
			Tag:   "to",
			Attrs: waBinary.Attrs{"jid": jid.String()},
		})
	}
	nodes := []waBinary.Node{{
		Tag:   "meta",
		Attrs: attrs,
		Content: []waBinary.Node{{
			Tag:     "mentioned_users",
			Content: toNodes,
		}},
	}}
	extra.AdditionalNodes = &nodes
	return extra
}

func buildStatusMentionNotice(statusID string, target types.JID) (*waE2E.Message, []waBinary.Node) {
	inner := &waE2E.FutureProofMessage{
		Message: &waE2E.Message{
			ProtocolMessage: &waE2E.ProtocolMessage{
				Key: &waCommon.MessageKey{
					RemoteJID: proto.String(types.StatusBroadcastJID.String()),
					FromMe:    proto.Bool(true),
					ID:        proto.String(statusID),
				},
				Type: waE2E.ProtocolMessage_STATUS_MENTION_MESSAGE.Enum(),
			},
		},
	}
	if target.Server == types.GroupServer {
		return &waE2E.Message{GroupStatusMentionMessage: inner}, []waBinary.Node{{
			Tag:   "meta",
			Attrs: waBinary.Attrs{"is_group_status_mention": "true"},
		}}
	}
	return &waE2E.Message{StatusMentionMessage: inner}, []waBinary.Node{{
		Tag:   "meta",
		Attrs: waBinary.Attrs{"is_status_mention": "true"},
	}}
}

func (acc *Account) sendStatusMentionNotices(ctx context.Context, statusID string, mentions []types.JID) {
	if statusID == "" || len(mentions) == 0 {
		return
	}
	for _, target := range mentions {
		notice, metaNodes := buildStatusMentionNotice(statusID, target)
		if _, err := acc.sendMessage(ctx, target, notice, whatsmeow.SendRequestExtra{
			AdditionalNodes: &metaNodes,
		}); err != nil {
			log.Printf("Status mention notice to %s for %s failed: %v", target, statusID, err)
		}
	}
}

func statusMentionFromMessage(msg *waE2E.Message) (statusID string, isGroup bool, ok bool) {
	msg = unwrapMessage(msg)
	if msg == nil {
		return "", false, false
	}
	fp := msg.GetStatusMentionMessage()
	if g := msg.GetGroupStatusMentionMessage(); g != nil {
		fp = g
		isGroup = true
	}
	if fp == nil {
		return "", false, false
	}
	pm := fp.GetMessage().GetProtocolMessage()
	if pm.GetType() != waE2E.ProtocolMessage_STATUS_MENTION_MESSAGE {
		return "", false, false
	}
	id := pm.GetKey().GetID()
	if id == "" {
		return "", false, false
	}
	return id, isGroup, true
}

func recordStatusMentionTx(tx sqlExecer, msg *waE2E.Message, chatJID, msgID string, fromMe bool, ts int64) (string, bool) {
	if fromMe || tx == nil {
		return "", false
	}
	statusID, isGroup, ok := statusMentionFromMessage(msg)
	if !ok {
		return "", false
	}
	groupFlag := 0
	if isGroup {
		groupFlag = 1
	}
	res, err := tx.Exec(`INSERT OR IGNORE INTO status_mentions (status_id, chat_jid, message_id, is_group, timestamp)
		VALUES (?, ?, ?, ?, ?)`, statusID, chatJID, msgID, groupFlag, ts)
	if err != nil {
		return "", false
	}
	n, _ := res.RowsAffected()
	return statusID, n > 0
}

func (acc *Account) noteIncomingStatusMention(msg *waE2E.Message, chatJID, msgID string, fromMe bool, ts int64) {
	if acc.db == nil {
		return
	}
	if statusID, inserted := recordStatusMentionTx(acc.db, msg, chatJID, msgID, fromMe, ts); inserted {
		acc.broadcastEvent("status_mentioned", map[string]interface{}{
			"id":          statusID,
			"mentionKind": acc.statusMentionKind(statusID),
		})
	}
}

func (acc *Account) statusMentionKind(statusID string) string {
	if statusID == "" || acc.db == nil {
		return ""
	}
	var kind string
	acc.db.QueryRow(`SELECT CASE
		WHEN EXISTS(SELECT 1 FROM status_mentions WHERE status_id = ? AND is_group = 0) THEN 'private'
		WHEN EXISTS(SELECT 1 FROM status_mentions WHERE status_id = ? AND is_group = 1) THEN 'group'
		ELSE '' END`, statusID, statusID).Scan(&kind)
	return kind
}
