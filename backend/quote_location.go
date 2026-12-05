package main

import (
	"encoding/json"
	"net"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"google.golang.org/protobuf/proto"
)

// quotedMessageChat names the chat a reply's quoted message lives in, as WA
// Web's quote click does (getChat of the quoted message): the stored
// message's own chat - the open one first when the id is in both - and
// otherwise the quote's ContextInfo.remoteJid, which a private reply to a
// group message carries. "" when neither says.
func (acc *Account) quotedMessageChat(replyID, quotedID, openChat string) string {
	var chat string
	acc.db.QueryRow(`SELECT COALESCE(jid, '') FROM messages WHERE id = ? ORDER BY (jid = ?) DESC LIMIT 1`, quotedID, openChat).Scan(&chat)
	if chat != "" {
		return chat
	}
	var raw []byte
	if acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, replyID).Scan(&raw) != nil || len(raw) == 0 {
		return ""
	}
	msg := &waE2E.Message{}
	if proto.Unmarshal(raw, msg) != nil {
		return ""
	}
	if ctx := getContextInfo(msg); ctx != nil && ctx.GetStanzaID() == quotedID {
		return ctx.GetRemoteJID()
	}
	return ""
}

func (acc *Account) handleLocateQuoted(conn net.Conn, raw json.RawMessage) {
	var data struct {
		ReplyID  string `json:"replyId"`
		QuotedID string `json:"quotedId"`
		Chat     string `json:"jid"`
	}
	if err := json.Unmarshal(raw, &data); err != nil || data.QuotedID == "" {
		return
	}
	acc.sendEvent(conn, "quoted_location", map[string]string{
		"quotedId": data.QuotedID,
		"from":     data.Chat,
		"jid":      acc.quotedMessageChat(data.ReplyID, data.QuotedID, data.Chat),
	})
}
