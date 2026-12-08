package main

import (
	"cmp"
	"context"
	"slices"
	"strings"
	"unicode"

	"go.mau.fi/whatsmeow/types"
	"golang.org/x/text/unicode/norm"
)

// sortGroupParticipants puts members in WA Web's participant collection
// order (WAWebGroupParticipantComparator -> WAWebContactComparator): people
// with a saved contact name first, by that name; then people with only a
// push name, by it; then the rest by their JID. Names compare like WA Web's
// base-sensitivity collator, ignoring case and accents. The UI builds the
// Group Info list (you, admins, everyone else) and the header from this order.
func (acc *Account) sortGroupParticipants(participants []types.GroupParticipant) []types.GroupParticipant {
	if acc.wa() == nil || acc.wa().Store == nil || acc.wa().Store.Contacts == nil {
		return participants
	}
	contacts, err := acc.wa().Store.Contacts.GetAllContacts(context.Background())
	if err != nil {
		return participants
	}
	type sortKey struct {
		name, push string
		nameKey    string
		pushKey    string
		id         string
	}
	keys := make(map[types.JID]sortKey, len(participants))
	for _, p := range participants {
		jid := p.JID.ToNonAD()
		var k sortKey
		for _, c := range acc.participantContactJIDs(p) {
			info, ok := contacts[c]
			if !ok {
				continue
			}
			k.name = cmp.Or(k.name, info.FullName)
			k.push = cmp.Or(k.push, info.PushName)
		}
		k.push = cmp.Or(k.push, p.DisplayName)
		k.nameKey, k.pushKey, k.id = collationKey(k.name), collationKey(k.push), jid.String()
		keys[jid] = k
	}
	sorted := slices.Clone(participants)
	slices.SortStableFunc(sorted, func(a, b types.GroupParticipant) int {
		ka, kb := keys[a.JID.ToNonAD()], keys[b.JID.ToNonAD()]
		if c := emptyLast(ka.name, kb.name); c != 0 {
			return c
		}
		if ka.name != "" {
			return strings.Compare(ka.nameKey, kb.nameKey)
		}
		if c := emptyLast(ka.push, kb.push); c != 0 {
			return c
		}
		if ka.push != "" {
			if c := strings.Compare(ka.pushKey, kb.pushKey); c != 0 {
				return c
			}
		}
		return strings.Compare(ka.id, kb.id)
	})
	return sorted
}

// participantContactJIDs is the member's JID plus its phone number or LID
// twin, since the address book may have saved either one.
func (acc *Account) participantContactJIDs(p types.GroupParticipant) []types.JID {
	jid := p.JID.ToNonAD()
	out := []types.JID{jid}
	if !p.PhoneNumber.IsEmpty() {
		out = append(out, p.PhoneNumber.ToNonAD())
	}
	if !p.LID.IsEmpty() {
		out = append(out, p.LID.ToNonAD())
	}
	if acc.wa().Store.LIDs == nil {
		return out
	}
	switch jid.Server {
	case types.HiddenUserServer:
		if pn, err := acc.wa().Store.LIDs.GetPNForLID(context.Background(), jid); err == nil && !pn.IsEmpty() {
			out = append(out, pn.ToNonAD())
		}
	case types.DefaultUserServer:
		if lid, err := acc.wa().Store.LIDs.GetLIDForPN(context.Background(), jid); err == nil && !lid.IsEmpty() {
			out = append(out, lid.ToNonAD())
		}
	}
	return out
}

// emptyLast orders a non-empty value before an empty one, and says nothing
// (0) when both or neither are empty.
func emptyLast(a, b string) int {
	switch {
	case a != "" && b == "":
		return -1
	case a == "" && b != "":
		return 1
	}
	return 0
}

// collationKey folds a name for comparison the way Intl.Collator's "base"
// sensitivity does: case and accents don't count.
func collationKey(s string) string {
	var b strings.Builder
	for _, r := range norm.NFD.String(s) {
		if unicode.Is(unicode.Mn, r) {
			continue
		}
		b.WriteRune(unicode.ToLower(r))
	}
	return b.String()
}
