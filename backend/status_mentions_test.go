package main

import (
	"testing"

	waBinary "go.mau.fi/whatsmeow/binary"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
)

func TestNormalizeStatusMentions(t *testing.T) {
	var acc *Account
	got := acc.normalizeStatusMentions([]string{
		"628111111111@s.whatsapp.net",
		"628111111111:4@s.whatsapp.net", // duplicate with device suffix
		"120363000000000000@g.us",
		"status@broadcast",
		"12345@newsletter",
		"not-a-jid",
		"628222222222@s.whatsapp.net",
		"628333333333@s.whatsapp.net",
		"628444444444@s.whatsapp.net",
		"628555555555@s.whatsapp.net", // exceeds max 5
	})
	if len(got) != maxStatusMentions {
		t.Fatalf("expected %d mentions, got %d (%v)", maxStatusMentions, len(got), got)
	}
	if got[0].String() != "628111111111@s.whatsapp.net" || got[1].String() != "120363000000000000@g.us" {
		t.Fatalf("unexpected normalized JIDs: %v", got)
	}
}

func TestBuildStatusSendExtraMergesMetaNode(t *testing.T) {
	u, _ := types.ParseJID("628111111111@s.whatsapp.net")
	g, _ := types.ParseJID("120363000000000000@g.us")

	extra := buildStatusSendExtra("ST1", []types.JID{u}, "", "contacts", []types.JID{u, g})
	if extra.StatusSetting != "" {
		t.Fatalf("expected StatusSetting cleared to avoid duplicate <meta>, got %q", extra.StatusSetting)
	}
	if extra.AdditionalNodes == nil || len(*extra.AdditionalNodes) != 1 {
		t.Fatalf("expected one <meta> node, got %v", extra.AdditionalNodes)
	}
	meta := (*extra.AdditionalNodes)[0]
	if meta.Tag != "meta" || meta.Attrs["status_setting"] != "contacts" {
		t.Fatalf("unexpected meta node: %+v", meta)
	}
	children, ok := meta.Content.([]waBinary.Node)
	if !ok || len(children) != 1 || children[0].Tag != "mentioned_users" {
		t.Fatalf("expected <mentioned_users> child, got %#v", meta.Content)
	}
	tos, ok := children[0].Content.([]waBinary.Node)
	if !ok || len(tos) != 2 || tos[0].Attrs["jid"] != u.String() || tos[1].Attrs["jid"] != g.String() {
		t.Fatalf("unexpected <to> nodes: %#v", children[0].Content)
	}
}

func TestStatusMentionNoticeRoundTrip(t *testing.T) {
	u, _ := types.ParseJID("628111111111@s.whatsapp.net")
	g, _ := types.ParseJID("120363000000000000@g.us")

	userMsg, userMeta := buildStatusMentionNotice("STATUS_42", u)
	if len(userMeta) != 1 || userMeta[0].Attrs["is_status_mention"] != "true" {
		t.Fatalf("unexpected user meta: %+v", userMeta)
	}
	pm := userMsg.GetStatusMentionMessage().GetMessage().GetProtocolMessage()
	if pm.GetType() != waE2E.ProtocolMessage_STATUS_MENTION_MESSAGE || pm.GetKey().GetID() != "STATUS_42" {
		t.Fatalf("unexpected user mention notice: %+v", userMsg)
	}

	groupMsg, groupMeta := buildStatusMentionNotice("STATUS_99", g)
	if len(groupMeta) != 1 || groupMeta[0].Attrs["is_group_status_mention"] != "true" {
		t.Fatalf("unexpected group meta: %+v", groupMeta)
	}
	pm = groupMsg.GetGroupStatusMentionMessage().GetMessage().GetProtocolMessage()
	if pm.GetType() != waE2E.ProtocolMessage_STATUS_MENTION_MESSAGE || pm.GetKey().GetID() != "STATUS_99" {
		t.Fatalf("unexpected group mention notice: %+v", groupMsg)
	}
}

func TestDescribeOtherMessageDistinguishesStatusMentions(t *testing.T) {
	u, _ := types.ParseJID("628111111111@s.whatsapp.net")
	g, _ := types.ParseJID("120363000000000000@g.us")
	userMsg, _ := buildStatusMentionNotice("S1", u)
	groupMsg, _ := buildStatusMentionNotice("S2", g)

	if got := describeOtherMessage(userMsg); got != "[Mentioned you in a status update]" {
		t.Fatalf("unexpected user mention label: %q", got)
	}
	if got := describeOtherMessage(groupMsg); got != "[Mentioned this group in a status update]" {
		t.Fatalf("unexpected group mention label: %q", got)
	}
	if got := ownStatusMentionText(describeOtherMessage(userMsg), true); got != "[You mentioned them in a status update]" {
		t.Fatalf("unexpected own user mention label: %q", got)
	}
	if got := ownStatusMentionText(describeOtherMessage(groupMsg), true); got != "[You mentioned this group in a status update]" {
		t.Fatalf("unexpected own group mention label: %q", got)
	}
	if got := ownStatusMentionText("hi", true); got != "hi" {
		t.Fatalf("plain text changed: %q", got)
	}
}
