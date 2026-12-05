package main

import (
	"context"
	"log"
	"sync"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/types"
)

// How many group members are online, the way WA Web shows "N online" under an
// open group's name (WAWebGroupPresenceUtils, WAWebGroupPresencePoller,
// WAWebPresenceModel). Both ways are off unless the server turns them on:
//   - groups of up to 8 members (wa_web_small_group_presence_enabled): each
//     member's own presence is subscribed and the online ones are counted;
//   - groups of 9 to 1024 (wa_web_large_group_presence_enabled): the group
//     itself is subscribed, again every 30 s while it stays open, and the
//     server answers with the count.
const (
	groupPresenceSmallMax    = 8
	groupPresenceLargeMax    = 1024
	groupPresencePollEvery   = 30 * time.Second
	groupPresenceInfoMaxAge  = 5 * time.Minute
	groupPresenceInfoTimeout = 15 * time.Second
)

type groupPresenceState struct {
	sync.Mutex
	open    types.JID          // the group whose count is wanted, if any
	stop    chan struct{}      // ends the large-group poll
	members map[types.JID]bool // small group: members (phone JIDs) to count
	online  map[types.JID]bool // users (phone JIDs) last seen online
	infos   map[types.JID]groupPresenceInfo
	counts  map[types.JID]int // last count sent to the UI per group
}

type groupPresenceInfo struct {
	info *types.GroupInfo
	at   time.Time
}

func (acc *Account) groupPresenceFlag(code int) bool {
	acc.serverFlagsMu.RLock()
	defer acc.serverFlagsMu.RUnlock()
	return abPropOn(acc.serverFlags[code])
}

// openGroupPresence follows the chat the user opened: a group starts its count
// when the server allows it, anything else stops the previous group's.
func (acc *Account) openGroupPresence(jid types.JID) {
	gp := &acc.groupPresence
	gp.Lock()
	if gp.open == jid {
		gp.Unlock()
		return
	}
	acc.stopGroupPresenceLocked()
	if jid.Server != types.GroupServer {
		gp.Unlock()
		return
	}
	small, large := acc.groupPresenceFlag(whatsmeow.ABPropWebSmallGroupPresenceEnabled), acc.groupPresenceFlag(whatsmeow.ABPropWebLargeGroupPresenceEnabled)
	if !small && !large {
		gp.Unlock()
		return
	}
	gp.open = jid
	gp.Unlock()
	go acc.startGroupPresence(jid, small, large)
}

// stopGroupPresence forgets the open group, as when we go unavailable and the
// server drops our subscriptions; opening or refocusing the chat starts again.
func (acc *Account) stopGroupPresence() {
	acc.groupPresence.Lock()
	acc.stopGroupPresenceLocked()
	acc.groupPresence.Unlock()
}

// stopGroupPresenceLocked ends the open group's count and clears it in the
// UI, so a stale number never shows when the group is opened again.
func (acc *Account) stopGroupPresenceLocked() {
	gp := &acc.groupPresence
	if gp.stop != nil {
		close(gp.stop)
		gp.stop = nil
	}
	if old := gp.open; !old.IsEmpty() {
		if gp.counts[old] != 0 {
			go acc.broadcastEvent("group_presence", map[string]interface{}{"jid": old.String(), "count": 0})
		}
		delete(gp.counts, old)
	}
	gp.open = types.EmptyJID
	gp.members = nil
}

func (acc *Account) startGroupPresence(jid types.JID, small, large bool) {
	info := acc.groupPresenceInfo(jid)
	// WAWebGroupPresenceUtils.isGroupEligibleForPresence: not suspended, not a
	// community or its announcement group.
	if info == nil || info.Suspended || info.IsParent || info.IsDefaultSubGroup {
		return
	}
	n := len(info.Participants)
	gp := &acc.groupPresence
	switch {
	case n <= groupPresenceSmallMax && small:
		members := make(map[types.JID]bool, n)
		var toSubscribe []types.JID
		for _, p := range info.Participants {
			// WA Web counts and subscribes LID members only.
			if acc.isOwnJID(p.JID) || p.JID.Server != types.HiddenUserServer {
				continue
			}
			members[acc.groupPresenceKey(p.JID, p.PhoneNumber)] = true
			toSubscribe = append(toSubscribe, p.JID.ToNonAD())
		}
		gp.Lock()
		if gp.open != jid {
			gp.Unlock()
			return
		}
		gp.members = members
		gp.Unlock()
		for _, member := range toSubscribe {
			acc.subscribeUserPresence(member)
		}
		acc.recountSmallGroup()
	case n > groupPresenceSmallMax && n <= groupPresenceLargeMax && large:
		stop := make(chan struct{})
		gp.Lock()
		if gp.open != jid {
			gp.Unlock()
			return
		}
		gp.stop = stop
		gp.Unlock()
		acc.pollGroupPresence(jid, stop)
	default:
		debugf("Group %s has %d members: no online count (small %v, large %v)", jid, n, small, large)
	}
}

func (acc *Account) pollGroupPresence(jid types.JID, stop chan struct{}) {
	ticker := time.NewTicker(groupPresencePollEvery)
	defer ticker.Stop()
	for {
		if c := acc.wa(); c != nil && c.IsLoggedIn() {
			if err := c.SubscribeGroupPresence(context.Background(), jid); err != nil {
				log.Printf("Group presence subscribe for %s failed: %v", jid, err)
			}
		}
		select {
		case <-stop:
			return
		case <-ticker.C:
		}
	}
}

func (acc *Account) groupPresenceInfo(jid types.JID) *types.GroupInfo {
	gp := &acc.groupPresence
	gp.Lock()
	cached, ok := gp.infos[jid]
	gp.Unlock()
	if ok && time.Since(cached.at) < groupPresenceInfoMaxAge {
		return cached.info
	}
	c := acc.wa()
	if c == nil || !c.IsLoggedIn() {
		return nil
	}
	ctx, cancel := context.WithTimeout(context.Background(), groupPresenceInfoTimeout)
	defer cancel()
	info, err := c.GetGroupInfo(ctx, jid)
	if err != nil || info == nil {
		log.Printf("Group presence: couldn't look up %s: %v", jid, err)
		return nil
	}
	gp.Lock()
	if gp.infos == nil {
		gp.infos = make(map[types.JID]groupPresenceInfo)
	}
	gp.infos[jid] = groupPresenceInfo{info: info, at: time.Now()}
	gp.Unlock()
	return info
}

// groupPresenceKey names a user the way presence events reach us (phone JID
// when known), so members and presence updates match.
func (acc *Account) groupPresenceKey(jid, phone types.JID) types.JID {
	if !phone.IsEmpty() {
		return phone.ToNonAD()
	}
	return acc.preferPN(jid)
}

// noteUserPresence records a user's online state and updates the open small
// group's count when they are in it.
func (acc *Account) noteUserPresence(user types.JID, online bool) {
	gp := &acc.groupPresence
	gp.Lock()
	if gp.online == nil {
		gp.online = make(map[types.JID]bool)
	}
	if online {
		gp.online[user] = true
	} else {
		delete(gp.online, user)
	}
	inOpenGroup := gp.members[user]
	gp.Unlock()
	if inOpenGroup {
		acc.recountSmallGroup()
	}
}

// recountSmallGroup counts the open small group's online members. WA Web
// counts you in once anyone else is online (r >= 1 ? r + 1 : 0).
func (acc *Account) recountSmallGroup() {
	gp := &acc.groupPresence
	gp.Lock()
	if gp.open.IsEmpty() || gp.members == nil {
		gp.Unlock()
		return
	}
	online := 0
	for member := range gp.members {
		if gp.online[member] {
			online++
		}
	}
	count := 0
	if online >= 1 {
		count = online + 1
	}
	jid := gp.open
	gp.Unlock()
	acc.sendGroupOnlineCount(jid, count)
}

func (acc *Account) sendGroupOnlineCount(jid types.JID, count int) {
	gp := &acc.groupPresence
	gp.Lock()
	if gp.counts == nil {
		gp.counts = make(map[types.JID]int)
	}
	prev, known := gp.counts[jid]
	gp.counts[jid] = count
	gp.Unlock()
	if known && prev == count {
		return
	}
	acc.broadcastEvent("group_presence", map[string]interface{}{
		"jid":   jid.String(),
		"count": count,
	})
}
