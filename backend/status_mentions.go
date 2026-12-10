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
	"go.mau.fi/whatsmeow/types/events"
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

// flagStatusMentionsReceiver is status_mentions_receiver, WA Web's gate for
// reading <meta status_mentioned> and showing "Mentioned you" on a status.
const flagStatusMentionsReceiver = 7869

// noteStatusMentioned records that an incoming status privately mentions us.
// Like WA Web, this comes from the server's <meta status_mentioned="true"> on
// the status itself, not from the separate mention notice in the chat.
func (acc *Account) noteStatusMentioned(v *events.Message) {
	if v.Info.IsFromMe || !v.Info.MsgMetaInfo.StatusMentioned || acc.db == nil {
		return
	}
	if !acc.serverFlagOn(flagStatusMentionsReceiver) {
		log.Printf("Status %s mentions us, but status_mentions_receiver is off", v.Info.ID)
		return
	}
	acc.db.Exec(`INSERT OR IGNORE INTO status_mentions (status_id, chat_jid, message_id, is_group, timestamp)
		VALUES (?, ?, ?, 0, ?)`, v.Info.ID, v.Info.Sender.ToNonAD().String(), v.Info.ID, v.Info.Timestamp.Unix())
}

func (acc *Account) statusMentionKind(statusID string) string {
	if statusID == "" || acc.db == nil {
		return ""
	}
	var n int
	acc.db.QueryRow(`SELECT COUNT(*) FROM status_mentions WHERE status_id = ?`, statusID).Scan(&n)
	if n > 0 {
		return "private"
	}
	return ""
}

// statusMentionWireJIDs gives the addresses for <mentioned_users>: WhatsApp
// takes group and LID jids there (it adds the phone number itself), and WA
// Web sends every status address as a LID. Someone we have no LID for is
// left out of the list; they still get the status and the mention notice.
func (acc *Account) statusMentionWireJIDs(ctx context.Context, mentions []types.JID) []types.JID {
	out := make([]types.JID, 0, len(mentions))
	var missing []types.JID
	for _, jid := range mentions {
		if jid.Server != types.DefaultUserServer {
			out = append(out, jid)
			continue
		}
		if lid := acc.storeTwin(jid); !lid.IsEmpty() {
			out = append(out, lid.ToNonAD())
			continue
		}
		missing = append(missing, jid)
	}
	if len(missing) > 0 && acc.wa() != nil {
		info, err := acc.wa().GetUserInfo(ctx, missing)
		if err != nil {
			log.Printf("Status mention: couldn't look up LIDs for %d people: %v", len(missing), err)
		}
		for _, jid := range missing {
			if lid := info[jid].LID; !lid.IsEmpty() {
				out = append(out, lid.ToNonAD())
			} else {
				log.Printf("Status mention: no LID for %s, left out of mentioned_users", jid)
			}
		}
	}
	return out
}

// ownStatusMentionText rewords a mention notice we sent (from the phone or
// from here): WA Web says "You mentioned ..." for those, not "Mentioned you".
func ownStatusMentionText(text string, fromMe bool) string {
	if !fromMe {
		return text
	}
	switch text {
	case "[Mentioned you in a status update]":
		return "[You mentioned them in a status update]"
	case "[Mentioned this group in a status update]":
		return "[You mentioned this group in a status update]"
	}
	return text
}
