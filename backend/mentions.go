package main

import (
	"context"
	"encoding/json"
	"net"
	"regexp"
	"sort"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waCommon"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"google.golang.org/protobuf/proto"
)

type MentionRef struct {
	JID  string `json:"jid"`
	Name string `json:"name"`
}

func applyMentions(text string, mentions []MentionRef) (string, []types.JID) {
	type pick struct {
		token, wire string
		jid         types.JID
	}
	var picks []pick
	for _, m := range mentions {
		if m.JID == mentionAllJID {
			continue
		}
		name := strings.TrimSpace(m.Name)
		jid, err := types.ParseJID(m.JID)
		if name == "" || err != nil || jid.User == "" {
			continue
		}
		picks = append(picks, pick{token: "@" + name, wire: "@" + jid.User, jid: jid.ToNonAD()})
	}
	byLength := make([]pick, len(picks))
	copy(byLength, picks)
	sort.SliceStable(byLength, func(i, j int) bool { return len(byLength[i].token) > len(byLength[j].token) })
	found := map[types.JID]bool{}
	for _, p := range byLength {
		var replaced bool
		text, replaced = replaceWholeToken(text, p.token, p.wire)
		if replaced {
			found[p.jid] = true
		}
	}
	var jids []types.JID
	for _, p := range picks {
		if found[p.jid] {
			jids = append(jids, p.jid)
			delete(found, p.jid)
		}
	}
	return text, jids
}

func replaceWholeToken(text, token, replacement string) (string, bool) {
	var b strings.Builder
	replaced := false
	for {
		i := strings.Index(text, token)
		if i == -1 {
			b.WriteString(text)
			break
		}
		end := i + len(token)
		if next, _ := utf8.DecodeRuneInString(text[end:]); end < len(text) && (unicode.IsLetter(next) || unicode.IsDigit(next)) {
			b.WriteString(text[:end])
			text = text[end:]
			continue
		}
		b.WriteString(text[:i])
		b.WriteString(replacement)
		text = text[end:]
		replaced = true
	}
	return b.String(), replaced
}

func jidStrings(jids []types.JID) []string {
	out := make([]string, len(jids))
	for i, j := range jids {
		out[i] = j.String()
	}
	return out
}

func invokedBot(jids []types.JID) types.JID {
	for _, j := range jids {
		if j.IsBot() {
			return j
		}
	}
	return types.EmptyJID
}

// mentionAllJID is the composer's "Everyone" pick: it puts "@all" in the text
// and no JID, like WA Web's NonJidMentionNode.
const mentionAllJID = "all"

// nonJIDMentionAll is WAWebNonJidMentionType.MENTION_ALL, a bit in
// ContextInfo.nonJidMentions.
const nonJIDMentionAll uint32 = 1

var mentionAllWord = regexp.MustCompile(`@all\b`)

// nonJIDMentions is what WA Web's sendTextMsgToChat stamps: MENTION_ALL when
// the "@all" pick is still in the text of a group message.
func (acc *Account) nonJIDMentions(chat types.JID, text string, mentions []MentionRef) uint32 {
	if chat.Server != types.GroupServer || !acc.serverFlagOn(flagMentionEveryoneSender) || !mentionAllWord.MatchString(text) {
		return 0
	}
	for _, m := range mentions {
		if m.JID == mentionAllJID {
			return nonJIDMentionAll
		}
	}
	return 0
}

// withNonJIDMentions adds nonJidMentions to a text message, turning a plain
// conversation into an extended text so it has a ContextInfo.
func withNonJIDMentions(msg *waE2E.Message, bits uint32) *waE2E.Message {
	if bits == 0 || msg == nil {
		return msg
	}
	if msg.Conversation != nil {
		msg = &waE2E.Message{ExtendedTextMessage: &waE2E.ExtendedTextMessage{Text: msg.Conversation}, MessageContextInfo: msg.MessageContextInfo}
	}
	ext := msg.GetExtendedTextMessage()
	if ext == nil {
		return msg
	}
	if ext.ContextInfo == nil {
		ext.ContextInfo = &waE2E.ContextInfo{}
	}
	ext.ContextInfo.NonJIDMentions = proto.Uint32(bits)
	return msg
}

// mentionAllMuted is WA Web's isMentionAllMuted: the group is muted and its
// "@all" mentions are too (-1 is for good, else until that time in ms).
func (acc *Account) mentionAllMuted(chat types.JID) bool {
	var muted int
	var until int64
	acc.db.QueryRow(`SELECT COALESCE(muted, 0), COALESCE(mention_all_mute_ms, 0) FROM chats WHERE jid = ?`,
		acc.preferPN(chat).String()).Scan(&muted, &until)
	return muted == 1 && (until == -1 || until > time.Now().UnixMilli())
}

// onlyMutedMentionAll is true when a message reaches us only through an
// "@all" the group's mute covers, so it shouldn't break through the mute.
func (acc *Account) onlyMutedMentionAll(chat types.JID, msg *waE2E.Message) bool {
	ctx := getContextInfo(msg)
	if ctx.GetNonJIDMentions()&nonJIDMentionAll == 0 {
		return false
	}
	stripped := proto.Clone(ctx).(*waE2E.ContextInfo)
	stripped.NonJIDMentions = nil
	if acc.addressesMe(&waE2E.Message{ExtendedTextMessage: &waE2E.ExtendedTextMessage{ContextInfo: stripped}}) {
		return false
	}
	return acc.mentionAllMuted(chat)
}

type SetMentionAllMutedData struct {
	JID   string `json:"jid"`
	Muted bool   `json:"muted"`
}

// handleSetMentionAllMuted is WA Web's muteMentionAll/unmuteMentionAll: the
// chat's mute mutation again, with muteEveryoneMentionEndTimestamp -1 or 0.
func (acc *Account) handleSetMentionAllMuted(raw json.RawMessage) {
	var data SetMentionAllMutedData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil || jid.Server != types.GroupServer {
		return
	}
	go func() {
		var muted int
		var endMS int64
		acc.db.QueryRow(`SELECT COALESCE(muted, 0), COALESCE(mute_end_ms, 0) FROM chats WHERE jid = ?`, data.JID).Scan(&muted, &endMS)
		if muted != 1 {
			acc.broadcastEvent("error", map[string]string{"message": "Mute the group first, then you can mute its @all mentions too."})
			return
		}
		if endMS == 0 {
			endMS = -1
		}
		mentionAll := int64(0)
		if data.Muted {
			mentionAll = -1
		}
		patch := appstate.BuildMuteAbs(acc.syncdChatJID(jid), true, &endMS)
		patch.Mutations[0].Value.GetMuteAction().MuteEveryoneMentionEndTimestamp = proto.Int64(mentionAll)
		if err := acc.sendAppStateWithRetry(context.Background(), patch); err != nil {
			acc.broadcastEvent("error", map[string]string{"message": "Couldn't change @all mentions for this group: " + err.Error()})
			return
		}
		acc.db.Exec(`UPDATE chats SET mention_all_mute_ms = ? WHERE jid = ?`, mentionAll, data.JID)
		acc.broadcastChats()
	}()
}

// storedNonJIDMentions reads nonJidMentions back from a pending message.
func (acc *Account) storedNonJIDMentions(id string) uint32 {
	var raw []byte
	acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, id).Scan(&raw)
	msg := &waE2E.Message{}
	if len(raw) == 0 || proto.Unmarshal(raw, msg) != nil {
		return 0
	}
	return unwrapMessage(msg).GetExtendedTextMessage().GetContextInfo().GetNonJIDMentions()
}

func (acc *Account) storedMentionMessage(id string) (string, []types.JID) {
	var raw []byte
	acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, id).Scan(&raw)
	if len(raw) == 0 {
		return "", nil
	}
	msg := &waE2E.Message{}
	if proto.Unmarshal(raw, msg) != nil {
		return "", nil
	}
	return mentionsInMessage(msg)
}

func mentionsInMessage(msg *waE2E.Message) (string, []types.JID) {
	ext := unwrapMessage(msg).GetExtendedTextMessage()
	var jids []types.JID
	for _, raw := range ext.GetContextInfo().GetMentionedJID() {
		if jid, err := types.ParseJID(raw); err == nil && jid.User != "" {
			jids = append(jids, jid)
		}
	}
	if len(jids) == 0 {
		return "", nil
	}
	return ext.GetText(), jids
}

func (acc *Account) editMentions(messageID string, picked []MentionRef) []MentionRef {
	var raw []byte
	acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, messageID).Scan(&raw)
	msg := &waE2E.Message{}
	if len(raw) == 0 || proto.Unmarshal(raw, msg) != nil {
		return picked
	}
	_, jids := mentionsInMessage(msg)
	out := make([]MentionRef, 0, len(jids)+len(picked))
	for _, jid := range jids {
		out = append(out, MentionRef{JID: jid.String(), Name: acc.resolveDisplayName(jid)})
	}
	return append(out, picked...)
}

func (acc *Account) chatLimitSharing(jid string) bool {
	var on int
	acc.db.QueryRow(`SELECT COALESCE(limit_sharing, 0) FROM chats WHERE jid = ?`, jid).Scan(&on)
	return on == 1
}

func (acc *Account) setChatLimitSharing(jid string, enabled bool, ts int64) (changed bool) {
	var res interface{ RowsAffected() (int64, error) }
	var err error
	if ts == 0 {
		res, err = acc.db.Exec(`UPDATE chats SET limit_sharing = ? WHERE jid = ? AND COALESCE(limit_sharing, 0) != ?`,
			boolToInt(enabled), jid, boolToInt(enabled))
	} else {
		res, err = acc.db.Exec(`UPDATE chats SET limit_sharing = ?, limit_sharing_ts = ? WHERE jid = ? AND COALESCE(limit_sharing_ts, 0) < ?`,
			boolToInt(enabled), ts, jid, ts)
	}
	if err != nil {
		return false
	}
	if n, _ := res.RowsAffected(); n > 0 {
		acc.broadcastEvent("chat_limit_sharing", map[string]interface{}{"jid": jid, "enabled": acc.chatSharingLimited(jid)})
		return true
	}
	return false
}

func (acc *Account) chatRestricted(jid string) bool {
	var on int
	acc.db.QueryRow(`SELECT COALESCE(restricted, 0) FROM chats WHERE jid = ?`, jid).Scan(&on)
	return on == 1
}

func (acc *Account) chatSharingLimited(jid string) bool {
	return acc.chatLimitSharing(jid) || acc.chatRestricted(jid)
}

func (acc *Account) setChatRestricted(jid string, enabled bool, ts int64) (changed bool) {
	res, err := acc.db.Exec(`UPDATE chats SET restricted = ?, restricted_ts = ? WHERE jid = ? AND COALESCE(restricted_ts, 0) < ?`,
		boolToInt(enabled), ts, jid, ts)
	if err != nil {
		return false
	}
	if n, _ := res.RowsAffected(); n > 0 {
		acc.broadcastEvent("chat_limit_sharing", map[string]interface{}{"jid": jid, "enabled": acc.chatSharingLimited(jid)})
		// The chat list carries the restriction the composer follows.
		acc.broadcastChats()
		return true
	}
	return false
}

func (acc *Account) chatPrivacyName(jid string) string {
	if acc.chatRestricted(jid) {
		return "Restricted chat"
	}
	return "Advanced chat privacy"
}

func acp2InMessage(msg *waE2E.Message) (setting *waCommon.ACP2Setting, toggle bool) {
	if msg == nil {
		return nil, false
	}
	pm := msg.GetAcp2SettingMessage().GetMessage().GetProtocolMessage()
	if pm.GetAcp2Setting() == nil {
		pm = unwrapMessage(msg).GetProtocolMessage()
	}
	if pm.GetType() == waE2E.ProtocolMessage_ACP2_SETTING && pm.GetAcp2Setting() != nil {
		return pm.GetAcp2Setting(), true
	}
	if stamp := msg.GetMessageContextInfo().GetAcp2Setting(); stamp != nil {
		return stamp, false
	}
	return nil, false
}

func limitSharingInMessage(msg *waE2E.Message) (setting *waCommon.LimitSharing, toggle bool) {
	if msg == nil {
		return nil, false
	}
	pm := msg.GetLimitSharingMessage().GetMessage().GetProtocolMessage()
	if pm.GetLimitSharing() == nil {
		pm = unwrapMessage(msg).GetProtocolMessage()
	}
	if pm.GetType() == waE2E.ProtocolMessage_LIMIT_SHARING && pm.GetLimitSharing() != nil {
		return pm.GetLimitSharing(), true
	}
	if v2 := msg.GetMessageContextInfo().GetLimitSharingV2(); v2 != nil {
		return v2, false
	}
	return nil, false
}

// handleGetMentionCandidates answers the composer's first "@" in a chat: the
// group's members (never us) and whether chat privacy is on.
func (acc *Account) handleGetMentionCandidates(conn net.Conn, raw json.RawMessage) {
	var data JIDData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil {
		return
	}
	go func() {
		members := []map[string]string{}
		// The Meta AI to mention: in a group with private processing, Meta AI
		// is a member under its own ID, and WA Web mentions that member.
		metaAI := types.NewMetaAIJID
		mentionAll := false
		if jid.Server == types.GroupServer {
			info, err := acc.wa().GetGroupInfo(context.Background(), jid)
			if err != nil {
				acc.sendEvent(conn, "error", map[string]string{"message": "Couldn't load the group's members to mention: " + err.Error()})
			} else {
				acc.setChatLimitSharing(jid.String(), info.IsLimitSharingEnabled, 0)
				bots := map[types.JID]bool{}
				iAmAdmin := false
				for _, p := range info.Participants {
					if acc.isParticipantMe(p) && (p.IsAdmin || p.IsSuperAdmin) {
						iAmAdmin = true
					}
				}
				// WA Web's mention_all row: big groups only let admins use it.
				mentionAll = acc.serverFlagOn(flagMentionEveryoneSender) &&
					(len(info.Participants) < acc.serverFlagInt(flagMentionEveryoneAdminOnlySize, 33) || iAmAdmin)
				for _, p := range info.Participants {
					if p.JID.IsBot() {
						bots[p.JID.ToNonAD()] = true
						continue
					}
					if acc.isParticipantMe(p) {
						continue
					}
					name := acc.resolveDisplayName(p.JID)
					if name == "" || strings.HasSuffix(name, "@"+types.HiddenUserServer) {
						name = p.DisplayName
					}
					if name == "" {
						continue
					}
					members = append(members, map[string]string{"jid": p.JID.ToNonAD().String(), "name": name})
				}
				if bots[types.TeeMetaAIJID] && !bots[types.NewMetaAIJID] {
					metaAI = types.TeeMetaAIJID
				}
			}
		}
		acc.sendEvent(conn, "mention_candidates", map[string]interface{}{
			"jid":           jid.String(),
			"members":       members,
			"limit_sharing": acc.chatSharingLimited(jid.String()),
			"meta_ai":       metaAI.String(),
			"mention_all":   mentionAll,
		})
	}()
}
