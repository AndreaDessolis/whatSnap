package main

import (
	"context"
	"log"
	"sort"
	"strings"
	"time"

	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waSyncAction"
	"google.golang.org/protobuf/proto"
)

// WA Web writes a call_log app state record when a call it placed ends, so
// the phone and other linked devices list it (WAWebVoipHandleNativeCallEvent
// CallLogHandlers: fromMe && !isCallLink -> WAWebCallLogSync.getCallLogMutation).
// Calls it only received are left to the device that saw them ring.

const callLogSyncVersion = 1

// syncPlacedCallLog sends the record for a call this device placed. It runs
// in the background: a failure only means the phone misses this one entry.
func (acc *Account) syncPlacedCallLog(callID string, c *liveCall, result string, duration int64) {
	if c.incoming || c.creator == "" || c.creator != acc.ownCallCreator().String() {
		return
	}
	patch := buildPlacedCallLogPatch(callID, c, result, duration)
	go func() {
		ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
		defer cancel()
		wa := acc.wa()
		if wa == nil {
			return
		}
		if err := wa.SendAppState(ctx, patch); err != nil {
			log.Printf("call log sync: sending %s failed: %v", callID, err)
		}
	}()
}

func buildPlacedCallLogPatch(callID string, c *liveCall, result string, duration int64) appstate.PatchInfo {
	rec := &waSyncAction.CallLogRecord{
		CallResult: callLogSyncResult(result).Enum(),
		StartTime:  proto.Int64(c.started.Unix()),
		// WA Web fills isIncoming with fromMe, so a call it placed says true.
		IsIncoming:     proto.Bool(true),
		IsVideo:        proto.Bool(c.video),
		CallID:         proto.String(callID),
		CallCreatorJID: proto.String(c.creator),
		CallType:       waSyncAction.CallLogRecord_REGULAR.Enum(),
	}
	if !c.connected.IsZero() {
		rec.Duration = proto.Int64(duration)
	}
	if c.group && strings.HasSuffix(c.keyChat, "@g.us") {
		rec.GroupJID = proto.String(c.keyChat)
	}
	rec.Participants = callLogSyncParticipants(c, rec.GetCallResult())
	return appstate.PatchInfo{
		Type: appstate.WAPatchRegular,
		Mutations: []appstate.MutationInfo{{
			Index:   []string{appstate.IndexCallLog, c.creator, callID, "1"},
			Version: callLogSyncVersion,
			Value: &waSyncAction.SyncActionValue{
				CallLogAction: &waSyncAction.CallLogAction{CallLogRecord: rec},
			},
		}},
	}
}

// callLogSyncResult maps a live call result onto the record's call result
// the way WA Web's getSyncCallResultFromCallLogResult does.
func callLogSyncResult(result string) waSyncAction.CallLogRecord_CallResult {
	switch result {
	case "connected":
		return waSyncAction.CallLogRecord_CONNECTED
	case "rejected":
		return waSyncAction.CallLogRecord_REJECTED
	case "cancelled":
		return waSyncAction.CallLogRecord_CANCELLED
	case "accepted_elsewhere":
		return waSyncAction.CallLogRecord_ACCEPTEDELSEWHERE
	case "failed":
		return waSyncAction.CallLogRecord_UNAVAILABLE
	case "missed":
		return waSyncAction.CallLogRecord_MISSED
	}
	return waSyncAction.CallLogRecord_INVALID
}

// callLogSyncParticipants lists the other people in the call. A 1:1 call
// carries the peer with the call's own result; a group call carries the
// roster with each person's last state, mapped like WA Web's
// getSyncParticipantCallResultFromParticipantState.
func callLogSyncParticipants(c *liveCall, callResult waSyncAction.CallLogRecord_CallResult) []*waSyncAction.CallLogRecord_ParticipantInfo {
	if !c.group {
		if c.keyChat == "" {
			return nil
		}
		return []*waSyncAction.CallLogRecord_ParticipantInfo{{
			UserJID:    proto.String(c.keyChat),
			CallResult: callResult.Enum(),
		}}
	}
	jids := make([]string, 0, len(c.roster))
	for jid := range c.roster {
		jids = append(jids, jid)
	}
	sort.Strings(jids)
	out := make([]*waSyncAction.CallLogRecord_ParticipantInfo, 0, len(jids))
	for _, jid := range jids {
		out = append(out, &waSyncAction.CallLogRecord_ParticipantInfo{
			UserJID:    proto.String(jid),
			CallResult: callLogParticipantResult(c.roster[jid]).Enum(),
		})
	}
	return out
}

// callLogParticipantResult maps a server participant state. WA Web's engine
// state names differ from the stanza's; the mapping by meaning is an
// assumption: connected (or left after connecting) is CONNECTED, a decline
// is REJECTED, anything still ringing or unanswered is MISSED.
func callLogParticipantResult(state string) waSyncAction.CallLogRecord_CallResult {
	switch state {
	case "connected", "left":
		return waSyncAction.CallLogRecord_CONNECTED
	case "rejected", "rejected_elsewhere":
		return waSyncAction.CallLogRecord_REJECTED
	}
	return waSyncAction.CallLogRecord_MISSED
}
