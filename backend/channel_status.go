package main

import (
	"context"
	"log"
	"strings"
	"sync"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/types"
)

// channelStatusCache keeps followed channels' statuses for a few minutes, so
// opening the Status tab again doesn't ask the server for every channel.
type channelStatusCache struct {
	mu      sync.Mutex
	fetched time.Time
	groups  []map[string]interface{}
}

var channelStatuses sync.Map // *Account -> *channelStatusCache

const channelStatusTTL = 5 * time.Minute

// channelStatusGroups is WA Web's channel status row in Updates
// (channel_status_consumption): each followed channel's statuses from the
// last 24 hours, as Status tab groups. Text and captions only.
func (acc *Account) channelStatusGroups() []map[string]interface{} {
	if !acc.serverFlagOn(flagChannelStatusView) {
		return nil
	}
	v, _ := channelStatuses.LoadOrStore(acc, &channelStatusCache{})
	cache := v.(*channelStatusCache)
	cache.mu.Lock()
	defer cache.mu.Unlock()
	if time.Since(cache.fetched) < channelStatusTTL {
		return cache.groups
	}
	type channel struct{ jid, name string }
	var channels []channel
	rows, err := acc.db.Query(`SELECT jid, COALESCE(name, '') FROM chats WHERE COALESCE(is_channel, 0) = 1 AND jid LIKE '%@newsletter'`)
	if err == nil {
		for rows.Next() {
			var c channel
			if rows.Scan(&c.jid, &c.name) == nil {
				channels = append(channels, c)
			}
		}
		rows.Close()
	}
	cutoff := time.Now().Add(-24 * time.Hour)
	var groups []map[string]interface{}
	for _, c := range channels {
		jid, err := types.ParseJID(c.jid)
		if err != nil {
			continue
		}
		ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
		statuses, err := acc.wa().GetNewsletterStatuses(ctx, jid, &whatsmeow.GetNewsletterMessagesParams{Count: 30})
		cancel()
		if err != nil {
			log.Printf("Channel statuses for %s didn't load: %v", jid, err)
			continue
		}
		var items []map[string]interface{}
		for _, st := range statuses {
			if st.Message == nil || st.Timestamp.Before(cutoff) {
				continue
			}
			text := strings.TrimSpace(acc.extractText(st.Message))
			if text == "" || text == "[Protocol Message]" {
				continue
			}
			items = append(items, map[string]interface{}{
				"id": "channelstatus_" + c.jid + "_" + st.MessageID, "text": text, "mediaType": "", "mediaMimetype": "",
				"mediaFilename": "", "mediaPath": "", "timestamp": st.Timestamp.Unix(), "viewed": true,
				"viewers": 0, "myReaction": "", "background": uint32(0), "textColor": uint32(0), "font": int32(0),
				"channel": true,
			})
		}
		if len(items) == 0 {
			continue
		}
		name := c.name
		if name == "" {
			name = c.jid
		}
		groups = append(groups, map[string]interface{}{
			"posterJid": c.jid, "posterName": name + " (channel)", "fromMe": false,
			"allViewed": true, "muted": false, "statuses": items, "channel": true,
		})
	}
	cache.fetched, cache.groups = time.Now(), groups
	return groups
}
