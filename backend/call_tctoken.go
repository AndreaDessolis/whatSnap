package main

import (
	"context"
	"log"
	"time"

	"github.com/purpshell/meowcaller"
	"go.mau.fi/whatsmeow/types"
)

// WA Web hands its trusted-contact privacy token to the people it calls when
// one is due (WAWebVoipStartCall -> WAWebSendTcTokenChatAction.sendTcToken),
// as it does on a message send, but only to someone it already has a chat with.

func (acc *Account) issueCallTCTokens(call *meowcaller.Call, peer types.JID) {
	if call == nil || acc.wa() == nil {
		return
	}
	targets := []types.JID{peer}
	if state, ok := call.GroupState(); ok && len(state.Participants) > 0 {
		targets = targets[:0]
		for _, p := range state.Participants {
			if acc.isOwnJID(p.JID) || acc.isOwnJID(p.PN) {
				continue
			}
			targets = append(targets, p.JID)
		}
	}
	for _, jid := range targets {
		acc.issueCallTCToken(jid)
	}
}

func (acc *Account) issueCallTCToken(jid types.JID) {
	jid = jid.ToNonAD()
	if (jid.Server != types.DefaultUserServer && jid.Server != types.HiddenUserServer) ||
		jid.User == types.PSAJID.User || jid.IsBot() || !acc.hasChatWith(jid) {
		return
	}
	di := acc.wa().DangerousInternals()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	storage := di.ResolveTCTokenStorageLID(ctx, jid)
	cancel()
	go di.IssuePrivacyTokenAndSave(storage, time.Now(), true)
}

func (acc *Account) hasChatWith(jid types.JID) bool {
	if acc.db == nil {
		return false
	}
	pn := acc.preferPN(jid)
	var n int
	if err := acc.db.QueryRow(`SELECT COUNT(*) FROM chats WHERE jid = ? OR jid = ?`, jid.String(), pn.String()).Scan(&n); err != nil {
		log.Printf("call tc token: chat lookup for %s failed: %v", jid, err)
		return false
	}
	return n > 0
}
