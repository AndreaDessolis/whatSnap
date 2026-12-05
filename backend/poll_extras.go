package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net"
	"strings"
	"time"
	"unicode/utf8"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"google.golang.org/protobuf/proto"
)

// Poll features WhatsApp turns on per account: an end time, hidden voter
// names, the creator editing the question, and others adding options.
const (
	flagPollAddOptionReceiving = 25758 // poll_add_option_receiving_enabled
	flagPollEditReceiving      = 24886 // poll_creator_edit_receiving_version
	// pollEditWindow is WA Web's isParentWithinEditUIWindow for polls, the
	// same 15 minutes as editing a message.
	pollEditWindow = 15 * time.Minute
)

func (acc *Account) ensurePollExtras() error {
	_, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS poll_added_options (
		poll_id TEXT NOT NULL,
		option TEXT NOT NULL,
		added_by TEXT NOT NULL DEFAULT '',
		timestamp INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (poll_id, option)
	)`)
	return err
}

// pollEnded is WA Web's isPollEnded: an end time that has passed.
func (p poll) ended(now time.Time) bool {
	return p.endTime > 0 && now.UnixMilli() >= p.endTime
}

// pollEndText is WA Web's WAWebPollEndTimeLabel, as a sentence.
func pollEndText(p poll, now time.Time) string {
	if p.endTime <= 0 {
		return ""
	}
	if p.ended(now) {
		return " Poll ended."
	}
	end := time.UnixMilli(p.endTime).Local()
	return " Ends " + end.Format("2 January at 15:04") + "."
}

// addedOptionsText names who added options other than the creator, like WA
// Web's "Added by" label under such an option.
func (acc *Account) addedOptionsText(pollID string) string {
	rows, err := acc.db.Query(`SELECT option, added_by FROM poll_added_options WHERE poll_id = ? ORDER BY timestamp`, pollID)
	if err != nil {
		return ""
	}
	type added struct{ option, by string }
	var list []added
	for rows.Next() {
		var a added
		if rows.Scan(&a.option, &a.by) == nil {
			list = append(list, a)
		}
	}
	rows.Close()
	var parts []string
	for _, a := range list {
		name := "someone"
		if a.by == acc.ownVoterKey() {
			name = "you"
		} else if jid, err := types.ParseJID(a.by); err == nil {
			name = acc.resolveDisplayName(jid)
		}
		parts = append(parts, fmt.Sprintf("%s was added by %s", a.option, name))
	}
	if len(parts) == 0 {
		return ""
	}
	return " " + strings.Join(parts, "; ") + "."
}

// pollCreationOf finds the poll inside a stored message and the field that
// holds it, so an edit can change it in place.
func pollCreationOf(msg *waE2E.Message) *waE2E.PollCreationMessage {
	return pollCreation(unwrapMessage(msg))
}

// updateStoredPoll rewrites a stored poll's raw message with change applied,
// and its text to match, returning the new text.
func (acc *Account) updateStoredPoll(pollID string, change func(pc *waE2E.PollCreationMessage) bool) (string, bool) {
	var raw []byte
	if acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, pollID).Scan(&raw) != nil || len(raw) == 0 {
		return "", false
	}
	msg := &waE2E.Message{}
	if proto.Unmarshal(raw, msg) != nil {
		return "", false
	}
	pc := pollCreationOf(msg)
	if pc == nil || !change(pc) {
		return "", false
	}
	newRaw, err := proto.Marshal(msg)
	if err != nil {
		return "", false
	}
	text := acc.extractText(msg)
	acc.db.Exec(`UPDATE messages SET raw = ?, text = ? WHERE id = ?`, newRaw, text, pollID)
	return text, true
}

// handlePollSecretMessage takes a poll edit or an added option, both sent
// sealed with the poll's message secret. It reports whether msg was one.
func (acc *Account) handlePollSecretMessage(v *events.Message, unwrapped *waE2E.Message) bool {
	enc := unwrapped.GetSecretEncryptedMessage()
	if added := unwrapped.GetPollAddOptionMessage(); added != nil {
		// History sync carries the option already decrypted.
		acc.applyPollAddOption(v, added)
		return true
	}
	if enc == nil {
		return false
	}
	switch enc.GetSecretEncType() {
	case waE2E.SecretEncryptedMessage_POLL_EDIT, waE2E.SecretEncryptedMessage_POLL_ADD_OPTION:
	default:
		return false
	}
	evt := *v
	evt.Message = unwrapped
	decrypted, err := acc.wa().DecryptSecretEncryptedMessage(context.Background(), &evt)
	if err != nil {
		log.Printf("Poll %s change couldn't be decrypted: %v", enc.GetTargetMessageKey().GetID(), err)
		return true
	}
	if enc.GetSecretEncType() == waE2E.SecretEncryptedMessage_POLL_ADD_OPTION {
		if added := decrypted.GetPollAddOptionMessage(); added != nil {
			acc.applyPollAddOption(v, added)
		}
		return true
	}
	pm := decrypted.GetProtocolMessage()
	edited := pollCreation(pm.GetEditedMessage())
	if pm.GetType() != waE2E.ProtocolMessage_MESSAGE_EDIT || edited == nil {
		return true
	}
	pollID := enc.GetTargetMessageKey().GetID()
	acc.applyPollEdit(v, pollID, edited)
	return true
}

// applyPollEdit is WA Web's WAWebPollEditAddonMessageProcessor: the creator
// changed the question (and may have set or cleared the end time).
func (acc *Account) applyPollEdit(v *events.Message, pollID string, edited *waE2E.PollCreationMessage) {
	name := strings.TrimSpace(edited.GetName())
	if name == "" {
		return
	}
	text, ok := acc.updateStoredPoll(pollID, func(pc *waE2E.PollCreationMessage) bool {
		pc.Name = proto.String(name)
		pc.EndTime = edited.EndTime
		return true
	})
	if !ok {
		return
	}
	chat, _ := acc.resolveLIDChat(v)
	editTime := v.Info.Timestamp.Unix()
	acc.db.Exec(`UPDATE messages SET is_edited = 1, edited_at = ? WHERE id = ?`, editTime, pollID)
	acc.UpdateChatSnippet(chat.String())
	acc.broadcastEvent("message_edited", map[string]interface{}{
		"jid": chat.String(), "message_id": pollID, "text": text, "edited_at": editTime,
	})
	acc.broadcastPollResults(chat.String(), pollID)
}

// applyPollAddOption is WA Web's WAWebApplyPollAddOptionToParent: a new
// option joins the poll and can then be voted for.
func (acc *Account) applyPollAddOption(v *events.Message, added *waE2E.PollAddOptionMessage) {
	if acc.serverFlagInt(flagPollAddOptionReceiving, 0) <= 0 {
		return
	}
	pollID := added.GetPollCreationMessageKey().GetID()
	option := strings.TrimSpace(added.GetAddOption().GetOptionName())
	if pollID == "" || option == "" || utf8.RuneCountInString(option) > 2500 {
		return
	}
	_, ok := acc.updateStoredPoll(pollID, func(pc *waE2E.PollCreationMessage) bool {
		for _, o := range pc.GetOptions() {
			if o.GetOptionName() == option {
				return false
			}
		}
		pc.Options = append(pc.Options, &waE2E.PollCreationMessage_Option{OptionName: proto.String(option)})
		return true
	})
	if !ok {
		return
	}
	by := acc.pollVoterKey(v.Info.Sender)
	if v.Info.IsFromMe {
		by = acc.ownVoterKey()
	}
	acc.db.Exec(`INSERT OR IGNORE INTO poll_added_options (poll_id, option, added_by, timestamp) VALUES (?, ?, ?, ?)`,
		pollID, option, by, v.Info.Timestamp.Unix())
	chat, _ := acc.resolveLIDChat(v)
	acc.broadcastPollResults(chat.String(), pollID)
}

// pollSendSettings is what the poll dialog may add, if the server allows it.
type pollSendSettings struct {
	endTimeMS  int64
	hideVoters bool
}

// applyPollSettings is WA Web's GeneratePollCreationMessageProto: a poll with
// an end time or hidden voters goes out as pollCreationMessageV6.
func (acc *Account) applyPollSettings(chat types.JID, msg *waE2E.Message, s pollSendSettings) error {
	if s.endTimeMS == 0 && !s.hideVoters {
		return nil
	}
	if chat.Server == types.NewsletterServer {
		return errors.New("channel polls can't have an end time or hidden voters")
	}
	pc := pollCreation(msg)
	if pc == nil || pc.GetPollType() == waE2E.PollType_QUIZ {
		return errors.New("only polls can have an end time or hidden voters")
	}
	if s.endTimeMS != 0 {
		if !acc.serverFlagOn(flagPollEndTimeSender) {
			return errors.New("WhatsApp hasn't turned on poll end times for your account")
		}
		now := time.Now()
		if s.endTimeMS <= now.UnixMilli() {
			return errors.New("the poll's end time has to be in the future")
		}
		// WA Web caps it at the chat's disappearing timer, if there is one.
		if seconds, _ := acc.chatDisappearing(chat.String()); seconds > 0 && s.endTimeMS > now.Add(time.Duration(seconds)*time.Second).UnixMilli() {
			return errors.New("the poll has to end before its messages disappear")
		}
		pc.EndTime = proto.Int64(s.endTimeMS)
	}
	if s.hideVoters {
		if !acc.serverFlagOn(flagPollHideVotersSender) {
			return errors.New("WhatsApp hasn't turned on hiding voter names for your account")
		}
		pc.HideParticipantName = proto.Bool(true)
	}
	msg.PollCreationMessage, msg.PollCreationMessageV3 = nil, nil
	msg.PollCreationMessageV6 = pc
	return nil
}

type EditPollData struct {
	JID       string `json:"jid"`
	MessageID string `json:"message_id"`
	Question  string `json:"question"`
}

// handleEditPoll is WA Web's sendPollEdit: only the creator, only the
// question, within the edit window and before the poll ends.
func (acc *Account) handleEditPoll(conn net.Conn, raw json.RawMessage) {
	var data EditPollData
	if json.Unmarshal(raw, &data) != nil {
		return
	}
	go func() {
		fail := func(msg string) { acc.sendEvent(conn, "error", map[string]string{"message": msg}) }
		chat, err := types.ParseJID(data.JID)
		if err != nil {
			fail("invalid jid")
			return
		}
		if !acc.serverFlagOn(flagPollCreatorEdit) {
			fail("WhatsApp hasn't turned on editing polls for your account.")
			return
		}
		question := strings.TrimSpace(data.Question)
		p, ok := acc.loadPoll(data.MessageID)
		var sentAt int64
		acc.db.QueryRow(`SELECT timestamp FROM messages WHERE id = ?`, data.MessageID).Scan(&sentAt)
		switch {
		case !ok || !p.fromMe:
			fail("Only the person who made a poll can edit it.")
			return
		case question == "":
			fail("The poll needs a question.")
			return
		case utf8.RuneCountInString(question) > pollMaxQuestionLen:
			fail("The poll question is too long.")
			return
		case question == p.question:
			return
		case p.ended(time.Now()):
			fail("This poll has ended, so it can't be edited.")
			return
		case time.Since(time.Unix(sentAt, 0)) > pollEditWindow:
			fail("Polls can only be edited for 15 minutes after they're sent.")
			return
		}
		var original *waE2E.PollCreationMessage
		acc.updateStoredPoll(data.MessageID, func(pc *waE2E.PollCreationMessage) bool {
			original = proto.Clone(pc).(*waE2E.PollCreationMessage)
			return false
		})
		if original == nil {
			fail("This poll can't be edited here.")
			return
		}
		edited := &waE2E.PollCreationMessage{Name: proto.String(question), SelectableOptionsCount: proto.Uint32(original.GetSelectableOptionsCount())}
		for _, o := range original.GetOptions() {
			edited.Options = append(edited.Options, &waE2E.PollCreationMessage_Option{OptionName: proto.String(o.GetOptionName())})
		}
		editedMsg := &waE2E.Message{PollCreationMessageV3: edited}
		if original.EndTime != nil || original.GetHideParticipantName() || original.GetAllowAddOption() {
			edited.EndTime, edited.HideParticipantName, edited.AllowAddOption = original.EndTime, original.HideParticipantName, original.AllowAddOption
			editedMsg = &waE2E.Message{PollCreationMessageV6: edited}
		}
		info := acc.secretMessageInfo(chat, data.MessageID)
		msg, err := acc.wa().EncryptPollEdit(context.Background(), info, editedMsg)
		if err != nil {
			fail("Couldn't edit the poll: " + err.Error())
			return
		}
		if _, err := acc.wa().SendMessage(context.Background(), chat, msg, whatsmeow.SendRequestExtra{}); err != nil {
			fail("Couldn't send the poll edit: " + sendErrorText(err))
			return
		}
		text, _ := acc.updateStoredPoll(data.MessageID, func(pc *waE2E.PollCreationMessage) bool {
			pc.Name = proto.String(question)
			return true
		})
		now := time.Now().Unix()
		acc.db.Exec(`UPDATE messages SET is_edited = 1, edited_at = ? WHERE id = ?`, now, data.MessageID)
		acc.UpdateChatSnippet(data.JID)
		acc.broadcastEvent("message_edited", map[string]interface{}{
			"jid": data.JID, "message_id": data.MessageID, "text": text, "edited_at": now,
		})
		acc.broadcastPollResults(data.JID, data.MessageID)
	}()
}
