package main

import (
	"context"
	"errors"
	"log"
	"strings"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
)

// Restricted chat (WA's ACP2) as WA Web handles it: WAWebLimitSharingGatingUtils,
// WAWebLimitSharingAcp2HideReceivedMsgs and the send block in msg createRecord.
const (
	flagAcp2           = 36091 // acp2_enabled
	flagAcp2GroupChats = 36763 // acp2_group_chats_enabled
)

var errRestrictedChat = errors.New("Your message couldn't be sent because this is a restricted chat. To send messages here, use your primary phone.")

// acp2EnabledFor is WA Web's isAcp2EnabledForWid.
func (acc *Account) acp2EnabledFor(jid string) bool {
	if !acc.serverFlagOn(flagAcp2) {
		return false
	}
	if strings.HasSuffix(jid, "@"+types.GroupServer) {
		return acc.serverFlagOn(flagAcp2GroupChats)
	}
	return true
}

// chatAcp2Restricted is WA Web's isChatAcp2Restricted: restricted chat is on
// and the server lets this account apply it.
func (acc *Account) chatAcp2Restricted(jid string) bool {
	return acc.acp2EnabledFor(jid) && acc.chatRestricted(jid)
}

// restrictedChatFor finds the chat row for a wire address (LID or phone).
func (acc *Account) restrictedChatFor(to types.JID) bool {
	to = to.ToNonAD()
	switch to.Server {
	case types.DefaultUserServer, types.HiddenUserServer, types.GroupServer:
	default:
		return false
	}
	if acc.chatAcp2Restricted(to.String()) {
		return true
	}
	if pn := acc.preferPN(to); pn != to {
		return acc.chatAcp2Restricted(pn.String())
	}
	return false
}

// acp2KeptTypes are the protocol messages WA Web still takes in a restricted
// chat.
var acp2KeptTypes = map[waE2E.ProtocolMessage_Type]bool{
	waE2E.ProtocolMessage_ACP2_SETTING:            true,
	waE2E.ProtocolMessage_LIMIT_SHARING:           true,
	waE2E.ProtocolMessage_REVOKE:                  true,
	waE2E.ProtocolMessage_EPHEMERAL_SETTING:       true,
	waE2E.ProtocolMessage_EPHEMERAL_SYNC_RESPONSE: true,
}

// hideInRestrictedChat drops a message received in a restricted chat, as
// WA Web's hideMsgsReceivedInAcp2RestrictedChat does: nothing is stored or
// shown, the chat only moves up to the message's time.
func (acc *Account) hideInRestrictedChat(v *events.Message) bool {
	switch v.Info.Chat.Server {
	case types.DefaultUserServer, types.HiddenUserServer, types.GroupServer:
	default:
		return false
	}
	if !acc.serverFlagOn(flagAcp2) {
		return false
	}
	msg := v.Message
	if inner := msg.GetDeviceSentMessage().GetMessage(); inner != nil {
		msg = inner
	}
	if pm := msg.GetProtocolMessage(); pm != nil && acp2KeptTypes[pm.GetType()] {
		return false
	}
	if _, toggle := acp2InMessage(msg); toggle {
		return false
	}
	if _, toggle := limitSharingInMessage(msg); toggle {
		return false
	}
	chat, _ := acc.resolveLIDChat(v)
	jid := chat.String()
	if !acc.chatAcp2Restricted(jid) {
		return false
	}
	log.Printf("Restricted chat: hid a message received in %s", jid)
	unwrapped := unwrapMessage(v.Message)
	if unwrapped.GetReactionMessage() != nil || unwrapped.GetEncReactionMessage() != nil || unwrapped.GetPollUpdateMessage() != nil {
		return true
	}
	ts := v.Info.Timestamp.Unix()
	res, err := acc.db.Exec(`UPDATE chats SET timestamp = ? WHERE jid = ? AND COALESCE(timestamp, 0) < ?`, ts, jid, ts)
	if err != nil {
		log.Println("Restricted chat: moving the chat up failed:", err)
		return true
	}
	if n, _ := res.RowsAffected(); n > 0 {
		acc.broadcastChats()
	}
	return true
}

// sendMessage is the client's SendMessage with WA Web's restricted chat
// rule: nothing goes to a restricted chat but deleting your own message.
func (acc *Account) sendMessage(ctx context.Context, to types.JID, msg *waE2E.Message, extra ...whatsmeow.SendRequestExtra) (whatsmeow.SendResponse, error) {
	if acc.restrictedChatFor(to) {
		pm := msg.GetProtocolMessage()
		senderRevoke := pm != nil && pm.GetType() == waE2E.ProtocolMessage_REVOKE && pm.GetKey().GetFromMe()
		if !senderRevoke {
			log.Printf("Restricted chat: blocked a send to %s", to.ToNonAD())
			return whatsmeow.SendResponse{}, errRestrictedChat
		}
	}
	return acc.wa().SendMessage(ctx, to, msg, extra...)
}
