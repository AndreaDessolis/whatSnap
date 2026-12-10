package main

import (
	"testing"
	"time"

	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waSyncAction"
)

func TestPlacedCallLogPatchOneToOne(t *testing.T) {
	start := time.Unix(1_800_000_000, 0)
	c := &liveCall{
		creator: "100@s.whatsapp.net", keyChat: "200@s.whatsapp.net",
		video: true, started: start, connected: start.Add(3 * time.Second),
	}
	patch := buildPlacedCallLogPatch("CALL1", c, "connected", 42)
	if patch.Type != appstate.WAPatchRegular || len(patch.Mutations) != 1 {
		t.Fatalf("patch = %+v", patch)
	}
	m := patch.Mutations[0]
	want := []string{"call_log", "100@s.whatsapp.net", "CALL1", "1"}
	for i := range want {
		if m.Index[i] != want[i] {
			t.Fatalf("index = %v, want %v", m.Index, want)
		}
	}
	rec := m.Value.GetCallLogAction().GetCallLogRecord()
	if rec.GetCallResult() != waSyncAction.CallLogRecord_CONNECTED || rec.GetDuration() != 42 ||
		rec.GetStartTime() != start.Unix() || !rec.GetIsVideo() || !rec.GetIsIncoming() ||
		rec.GetCallCreatorJID() != "100@s.whatsapp.net" || rec.GetGroupJID() != "" {
		t.Fatalf("record = %v", rec)
	}
	if len(rec.GetParticipants()) != 1 || rec.GetParticipants()[0].GetUserJID() != "200@s.whatsapp.net" {
		t.Fatalf("participants = %v", rec.GetParticipants())
	}
}

func TestPlacedCallLogPatchGroupNoAnswer(t *testing.T) {
	c := &liveCall{
		creator: "100@s.whatsapp.net", keyChat: "300@g.us", group: true, started: time.Unix(1_800_000_000, 0),
		roster: map[string]string{"201@lid": "rejected", "202@lid": "invited"},
	}
	rec := buildPlacedCallLogPatch("CALL2", c, "missed", 0).Mutations[0].Value.GetCallLogAction().GetCallLogRecord()
	if rec.Duration != nil || rec.GetGroupJID() != "300@g.us" || rec.GetCallResult() != waSyncAction.CallLogRecord_MISSED {
		t.Fatalf("record = %v", rec)
	}
	p := rec.GetParticipants()
	if len(p) != 2 || p[0].GetCallResult() != waSyncAction.CallLogRecord_REJECTED || p[1].GetCallResult() != waSyncAction.CallLogRecord_MISSED {
		t.Fatalf("participants = %v", p)
	}
}
