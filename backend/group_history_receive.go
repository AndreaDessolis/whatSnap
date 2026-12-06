package main

import (
	"bytes"
	"compress/zlib"
	"context"
	"io"
	"log"
	"time"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/proto/waGroupHistory"
	"go.mau.fi/whatsmeow/proto/waHistorySync"
	"go.mau.fi/whatsmeow/proto/waWeb"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"google.golang.org/protobuf/proto"
)

// maxGroupHistoryBytes caps the decompressed bundle; WA Web sends at most
// 100 messages, so anything near this is not a real bundle.
const maxGroupHistoryBytes = 32 << 20

// receiveGroupHistory saves the recent messages another member sent us when
// they added us to a group (WA Web's "Send message history"): the
// messageHistoryBundle names its receivers and points at a zlib-compressed
// GroupHistory upload. The messages go in like on-demand history, so they
// add no unread count and make no sound.
func (acc *Account) receiveGroupHistory(v *events.Message, bundle *waE2E.MessageHistoryBundle) {
	if v.Info.IsFromMe || !acc.groupHistoryForMe(bundle.GetMessageHistoryMetadata()) {
		return
	}
	group := v.Info.Chat.ToNonAD()
	go func() {
		ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
		defer cancel()
		data, err := acc.wa().Download(ctx, bundle)
		if err != nil {
			log.Printf("Group history %s for %s didn't download: %v", v.Info.ID, group, err)
			return
		}
		zr, err := zlib.NewReader(bytes.NewReader(data))
		if err != nil {
			log.Printf("Group history %s isn't zlib data: %v", v.Info.ID, err)
			return
		}
		plain, err := io.ReadAll(io.LimitReader(zr, maxGroupHistoryBytes))
		zr.Close()
		if err != nil {
			log.Printf("Group history %s didn't decompress: %v", v.Info.ID, err)
			return
		}
		var history waGroupHistory.GroupHistory
		if err := proto.Unmarshal(plain, &history); err != nil {
			log.Printf("Group history %s didn't decode: %v", v.Info.ID, err)
			return
		}
		var msgs []*waWeb.WebMessageInfo
		msgs = append(msgs, history.GetMessages()...)
		for _, list := range history.GetUncountedAssociatedMessageLists() {
			msgs = append(msgs, list.GetMessages()...)
		}
		msgs = append(msgs, history.GetOutOfWindowPinnedMessages()...)
		if len(msgs) == 0 {
			return
		}
		conv := &waHistorySync.Conversation{ID: proto.String(group.String())}
		for _, m := range msgs {
			if m != nil {
				conv.Messages = append(conv.Messages, &waHistorySync.HistorySyncMsg{Message: m})
			}
		}
		log.Printf("Group history %s for %s: saving %d messages", v.Info.ID, group, len(conv.Messages))
		acc.eventHandler(&events.HistorySync{Data: &waHistorySync.HistorySync{
			SyncType:      waHistorySync.HistorySync_ON_DEMAND.Enum(),
			Conversations: []*waHistorySync.Conversation{conv},
		}})
	}()
}

// groupHistoryForMe reports whether this account is one of the bundle's
// historyReceivers.
func (acc *Account) groupHistoryForMe(meta *waE2E.MessageHistoryMetadata) bool {
	for _, r := range meta.GetHistoryReceivers() {
		if jid, err := types.ParseJID(r); err == nil && acc.isOwnJID(jid) {
			return true
		}
	}
	return false
}
