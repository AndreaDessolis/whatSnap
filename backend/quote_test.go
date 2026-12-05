package main

import (
	"testing"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"google.golang.org/protobuf/proto"
)

// WA Web's privateReplyToMsg: a group message quoted in a private chat names
// the group (ContextInfo.remoteJid); a reply inside the group doesn't, and a
// quoted status names status@broadcast.
func TestQuoteRemoteChatMatchesWhatsAppWeb(t *testing.T) {
	openDisappearingTestDB(t)
	acc.db.Exec(`INSERT INTO messages (id, jid, sender_jid, from_me, text, timestamp) VALUES ('G1', '123-456@g.us', '9@s.whatsapp.net', 0, 'hi', 1)`)
	acc.db.Exec(`INSERT INTO messages (id, jid, sender_jid, from_me, text, timestamp) VALUES ('S1', 'status@broadcast', '9@s.whatsapp.net', 0, 'st', 1)`)
	acc.db.Exec(`INSERT INTO messages (id, jid, sender_jid, from_me, text, timestamp) VALUES ('D1', '9@s.whatsapp.net', '9@s.whatsapp.net', 0, 'dm', 1)`)
	person := types.NewJID("9", types.DefaultUserServer)
	group := types.NewJID("123-456", types.GroupServer)

	for _, c := range []struct {
		quoted string
		dest   types.JID
		want   string
	}{
		{"G1", person, "123-456@g.us"},
		{"G1", group, ""},
		{"S1", person, "status@broadcast"},
		{"D1", person, ""},
		{"missing", person, ""},
	} {
		ctx := &waE2E.ContextInfo{}
		acc.quoteRemoteChat(ctx, c.quoted, c.dest)
		if ctx.GetRemoteJID() != c.want {
			t.Errorf("quote %s sent to %s: remoteJid %q, want %q", c.quoted, c.dest, ctx.GetRemoteJID(), c.want)
		}
	}
}

func TestPrepareForQuoteMatchesWhatsAppWeb(t *testing.T) {
	stored := &waE2E.Message{
		MessageContextInfo: &waE2E.MessageContextInfo{MessageSecret: []byte("secret")},
		ExtendedTextMessage: &waE2E.ExtendedTextMessage{
			Text: proto.String("hi @123"),
			ContextInfo: &waE2E.ContextInfo{
				StanzaID:      proto.String("OLDER"),
				Participant:   proto.String("1@s.whatsapp.net"),
				QuotedMessage: &waE2E.Message{Conversation: proto.String("older")},
				MentionedJID:  []string{"123@s.whatsapp.net"},
				Expiration:    proto.Uint32(86400),
			},
		},
	}
	got := prepareForQuote(&waE2E.Message{EphemeralMessage: &waE2E.FutureProofMessage{Message: stored}})

	if got.GetEphemeralMessage() != nil || got.GetMessageContextInfo() != nil {
		t.Fatalf("wrapper or messageContextInfo kept: %v", got)
	}
	ctx := got.GetExtendedTextMessage().GetContextInfo()
	if ctx.GetQuotedMessage() != nil || ctx.GetStanzaID() != "" || ctx.GetParticipant() != "" || ctx.GetExpiration() != 0 {
		t.Fatalf("nested context kept: %v", ctx)
	}
	if len(ctx.GetMentionedJID()) != 1 || got.GetExtendedTextMessage().GetText() != "hi @123" {
		t.Fatalf("content or mentions lost: %v", got)
	}
	if stored.GetMessageContextInfo() == nil || stored.GetExtendedTextMessage().GetContextInfo().GetStanzaID() != "OLDER" {
		t.Fatal("stored message was modified")
	}
}

// WA Web opens a quote in the quoted message's own chat; a private reply to
// a group message we don't have still names the group in its remoteJid.
func TestQuotedMessageChat(t *testing.T) {
	openDisappearingTestDB(t)
	reply, _ := proto.Marshal(&waE2E.Message{ExtendedTextMessage: &waE2E.ExtendedTextMessage{
		Text:        proto.String("re"),
		ContextInfo: &waE2E.ContextInfo{StanzaID: proto.String("GONE"), RemoteJID: proto.String("777-1@g.us")},
	}})
	acc.db.Exec(`INSERT INTO messages (id, jid, sender_jid, from_me, text, timestamp) VALUES ('G1', '123-456@g.us', '9@s.whatsapp.net', 0, 'hi', 1)`)
	acc.db.Exec(`INSERT INTO messages (id, jid, sender_jid, from_me, text, timestamp, raw) VALUES ('R1', '9@s.whatsapp.net', '9@s.whatsapp.net', 0, 're', 2, ?)`, reply)
	if got := acc.quotedMessageChat("R0", "G1", "9@s.whatsapp.net"); got != "123-456@g.us" {
		t.Errorf("stored quote: got %q", got)
	}
	if got := acc.quotedMessageChat("R1", "GONE", "9@s.whatsapp.net"); got != "777-1@g.us" {
		t.Errorf("remoteJid fallback: got %q", got)
	}
	if got := acc.quotedMessageChat("R1", "OTHER", "9@s.whatsapp.net"); got != "" {
		t.Errorf("unrelated quote: got %q", got)
	}
}
