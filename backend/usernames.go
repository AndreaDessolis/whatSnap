package main

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"log"
	"net"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
)

// Server flags WA Web's username code reads (WAWebUsernameGatingUtils,
// WAWebUsernameTypes, useWAWebDebouncedUsernameLookup).
const (
	abPropUsernameContactDisplay        = 4746  // usernameDisplayedEnabled, WA Web default on
	abPropUsernameSearch                = 15956 // usernameSearchEnabled
	abPropUsernameCheckDebounceMS       = 18975
	abPropUsernameMaxLength             = 20459
	abPropUsernameMinLength             = 20494
	abPropUsernameKeyUpsellMaxNumbers   = 25789
	abPropUsernameKeyUpsellMaxChars     = 25790
	abPropUsernameKeyUpsellMode         = 26220
	abPropUsernameSearchWithoutAtSign   = 32948
	abPropUsernameKeyDisplayUI          = 34343
	abPropUsernameKeyMinLength          = 34347
	abPropUsernameKeyMaxLength          = 34348
	abPropUsernameKeyRegex              = 34350
	abPropUsernameAntiscrapingCachedUN  = 31261
	abPropUsernameGlobalSearch          = 18251
	abPropUsernamePrivacyAllowUncontact = 20993
)

// Primary features (the phone's primary_feature app state) WA Web's
// WAWebUsernameWorkerCompatibleGatingUtils reads.
const (
	primaryFeatureUsernameSupported       = "username_supported"
	primaryFeatureUsernameReservationOnly = "username_reservation_only_mode"
	primaryFeatureUsernameAccountLinking  = "username_account_linking_enabled"
	primaryFeaturesKey                    = "primary_features"
	// usernameCreateRefusedKey notes that WhatsApp refused (403) creating a
	// username while the phone's feature list was unknown.
	usernameCreateRefusedKey = "username_create_refused"
)

const (
	ownUsernameKey      = "own_username"
	ownUsernameStateKey = "own_username_state"
	ownUsernameKeyKey   = "own_username_key"
)

type usernameCache struct {
	sync.RWMutex
	byJID map[string]string
	// sessionID is the random ID WA Web sends with the availability checks and
	// the save of one app session (UsernameCreationActionLogger).
	sessionID string
}

func (acc *Account) usernameDisplayEnabled() bool {
	acc.serverFlagsMu.RLock()
	defer acc.serverFlagsMu.RUnlock()
	return acc.serverFlags.Bool(abPropUsernameContactDisplay, true)
}

func (acc *Account) usernameSearchEnabled() bool {
	acc.serverFlagsMu.RLock()
	defer acc.serverFlagsMu.RUnlock()
	return acc.serverFlags.Bool(abPropUsernameSearch, false)
}

// usernameContactlessChatEnabled is WA Web's gate for finding people by
// username (New Chat, chat list search).
func (acc *Account) usernameContactlessChatEnabled() bool {
	return acc.usernameDisplayEnabled() && acc.usernameSearchEnabled()
}

func (acc *Account) serverFlagBool(code int, def bool) bool {
	acc.serverFlagsMu.RLock()
	defer acc.serverFlagsMu.RUnlock()
	return acc.serverFlags.Bool(code, def)
}

func (acc *Account) serverFlagString(code int, def string) string {
	acc.serverFlagsMu.RLock()
	defer acc.serverFlagsMu.RUnlock()
	if v, ok := acc.serverFlags[code]; ok {
		return v
	}
	return def
}

func (acc *Account) usernameLengths() (int, int) {
	return acc.serverFlagInt(abPropUsernameMinLength, 3), acc.serverFlagInt(abPropUsernameMaxLength, 35)
}

// isUsernameKey checks a username key like WAWebUsernameTypes.isUsernameKey:
// the username_key_regex flag, or else its length limits.
func (acc *Account) isUsernameKey(key string) bool {
	pattern := acc.serverFlagString(abPropUsernameKeyRegex, `^([0-9]{4}|[A-Z0-9]{6})$`)
	if pattern != "" {
		if re, err := regexp.Compile("^(?:" + pattern + ")$"); err == nil {
			return re.MatchString(key)
		}
	}
	return len(key) >= acc.serverFlagInt(abPropUsernameKeyMinLength, 4) && len(key) <= acc.serverFlagInt(abPropUsernameKeyMaxLength, 6)
}

// usernameKeyUpsell is WA Web's choice after creating a username: offer a key
// right away for short, guessable names (WAWebSetUsernameDrawer).
func (acc *Account) usernameKeyUpsell(username string) bool {
	switch acc.serverFlagInt(abPropUsernameKeyUpsellMode, 0) {
	case 0:
		return false
	case 2:
		return true
	}
	digits := 0
	for _, r := range username {
		if r >= '0' && r <= '9' {
			digits++
		}
	}
	return len(username) <= acc.serverFlagInt(abPropUsernameKeyUpsellMaxChars, 8) && digits <= acc.serverFlagInt(abPropUsernameKeyUpsellMaxNumbers, 1)
}

func (acc *Account) usernameSession() string {
	acc.usernames.Lock()
	defer acc.usernames.Unlock()
	if acc.usernames.sessionID == "" {
		acc.usernames.sessionID = newRandomUUID()
	}
	return acc.usernames.sessionID
}

func newRandomUUID() string {
	b := randomBytes(16)
	b[6] = (b[6] & 0x0f) | 0x40
	b[8] = (b[8] & 0x3f) | 0x80
	const hexdigits = "0123456789abcdef"
	out := make([]byte, 0, 36)
	for i, c := range b {
		if i == 4 || i == 6 || i == 8 || i == 10 {
			out = append(out, '-')
		}
		out = append(out, hexdigits[c>>4], hexdigits[c&0xf])
	}
	return string(out)
}

func (acc *Account) ensureUsernames() error {
	if _, err := acc.db.Exec(`CREATE TABLE IF NOT EXISTS usernames (
		jid TEXT PRIMARY KEY,
		username TEXT NOT NULL DEFAULT '',
		updated_at INTEGER DEFAULT 0
	)`); err != nil {
		return err
	}
	rows, err := acc.db.Query(`SELECT jid, username FROM usernames WHERE username != ''`)
	if err != nil {
		return err
	}
	loaded := make(map[string]string)
	for rows.Next() {
		var jid, name string
		if rows.Scan(&jid, &name) == nil {
			loaded[jid] = name
		}
	}
	rows.Close()
	acc.usernames.Lock()
	acc.usernames.byJID = loaded
	acc.usernames.Unlock()
	return nil
}

// usernameOf is the username stored for a user under either of their
// addresses, or "".
func (acc *Account) usernameOf(jid types.JID) string {
	jid = jid.ToNonAD()
	acc.usernames.RLock()
	name := acc.usernames.byJID[jid.String()]
	acc.usernames.RUnlock()
	if name != "" || acc.wa() == nil || acc.wa().Store == nil || acc.wa().Store.LIDs == nil {
		return name
	}
	var twin types.JID
	switch jid.Server {
	case types.DefaultUserServer:
		twin, _ = acc.wa().Store.LIDs.GetLIDForPN(context.Background(), jid)
	case types.HiddenUserServer:
		twin, _ = acc.wa().Store.LIDs.GetPNForLID(context.Background(), jid)
	}
	if twin.IsEmpty() {
		return ""
	}
	acc.usernames.RLock()
	defer acc.usernames.RUnlock()
	return acc.usernames.byJID[twin.ToNonAD().String()]
}

// shownUsername is a user's username as people see it ("@name"), when WA
// Web would show it.
func (acc *Account) shownUsername(jid types.JID) string {
	if !acc.usernameDisplayEnabled() {
		return ""
	}
	if name := acc.usernameOf(jid); name != "" {
		return "@" + name
	}
	return ""
}

// usernameUpdate is one thing learned about a user's username: a new one,
// or (delete) that they have none.
type usernameUpdate struct {
	jid      types.JID
	username string
	delete   bool
}

// learnUsernames stores usernames, as WA Web's setUsernamesJob does, and
// notes a change in the person's chat as WA Web's
// maybeInsertUsernameChangeSystemMsgs does.
func (acc *Account) learnUsernames(updates []usernameUpdate, source string) {
	if len(updates) == 0 || acc.db == nil {
		return
	}
	changed := 0
	for _, u := range updates {
		jid := u.jid.ToNonAD()
		if jid.IsEmpty() || (jid.Server != types.HiddenUserServer && jid.Server != types.DefaultUserServer) {
			continue
		}
		u.username = whatsmeow.StripUsernameAt(u.username)
		if !u.delete && u.username == "" {
			continue
		}
		key := jid.String()
		old := acc.usernameOf(jid)
		pn, _ := acc.contactFormsSafe(jid)
		phoneKnown := !pn.IsEmpty()
		if u.delete && old == "" {
			continue
		}
		if !u.delete && old == u.username {
			continue
		}
		acc.usernames.Lock()
		if u.delete {
			delete(acc.usernames.byJID, key)
		} else {
			acc.usernames.byJID[key] = u.username
		}
		acc.usernames.Unlock()
		var err error
		if u.delete {
			_, err = acc.db.Exec(`DELETE FROM usernames WHERE jid = ?`, key)
		} else {
			_, err = acc.db.Exec(`INSERT INTO usernames (jid, username, updated_at) VALUES (?, ?, ?)
				ON CONFLICT(jid) DO UPDATE SET username = excluded.username, updated_at = excluded.updated_at`,
				key, u.username, time.Now().Unix())
		}
		if err != nil {
			log.Printf("Couldn't store a username (%s): %v", source, err)
			continue
		}
		changed++
		if jid.Server != types.HiddenUserServer || acc.isOwnJID(jid) {
			continue
		}
		// A username first seen on a message or in a group is not news:
		// only WhatsApp's own change notifications say one was just set or
		// deleted.
		fromNotification := source == "notification"
		if u.delete {
			if phoneKnown && fromNotification {
				acc.noteUsernameChange(jid, old, "")
			}
		} else if old != "" || (phoneKnown && fromNotification) {
			acc.noteUsernameChange(jid, old, u.username)
		}
	}
	if changed > 0 {
		log.Printf("Usernames: %d changed (%s)", changed, source)
		acc.invalidateDisplayNames()
	}
}

func (acc *Account) contactFormsSafe(jid types.JID) (pn, lid types.JID) {
	if acc.wa() == nil || acc.wa().Store == nil || acc.wa().Store.LIDs == nil {
		return
	}
	return acc.contactForms(jid)
}

// noteUsernameChange puts WA Web's username notice in the person's chat, if
// there is one (WAWebFormatChangeUsernameTemplateText).
func (acc *Account) noteUsernameChange(lid types.JID, oldName, newName string) {
	if !acc.usernameDisplayEnabled() || (oldName == "" && newName == "") {
		return
	}
	pn, _ := acc.contactFormsSafe(lid)
	chat := ""
	for _, form := range []types.JID{pn, lid} {
		if form.IsEmpty() {
			continue
		}
		var n int
		if acc.db.QueryRow(`SELECT COUNT(*) FROM chats WHERE jid = ?`, form.String()).Scan(&n) == nil && n > 0 {
			chat = form.String()
			break
		}
	}
	if chat == "" {
		return
	}
	who := acc.nameToken(lid)
	var text string
	switch {
	case newName == "":
		text = who + " deleted their username"
	case oldName == "":
		text = who + " set the username @" + newName
	default:
		text = who + " changed their username to @" + newName
	}
	now := time.Now()
	acc.insertGroupSystemMessage(chat, "system_username_"+strconv.FormatInt(now.UnixMilli(), 10)+"_"+lid.User, text, now, false)
}

// learnUsernamesFromMessage is WA Web's collectUsernameInfoUpdatesFromIncomingMsg.
func (acc *Account) learnUsernamesFromMessage(info *types.MessageInfo) {
	if !acc.usernameDisplayEnabled() {
		return
	}
	var updates []usernameUpdate
	switch {
	case info.Chat.Server == types.BroadcastServer:
		if info.Sender.Server == types.HiddenUserServer && info.SenderUsername != "" {
			updates = append(updates, usernameUpdate{jid: info.Sender, username: info.SenderUsername})
		}
	case info.IsGroup:
		if info.SenderUsername != "" {
			updates = append(updates, usernameUpdate{jid: info.Sender, username: info.SenderUsername})
		}
	case info.IsFromMe:
		if info.RecipientUsername != "" {
			target := info.Chat
			if target.Server != types.HiddenUserServer {
				target = info.RecipientAlt
			}
			if target.Server == types.HiddenUserServer {
				updates = append(updates, usernameUpdate{jid: target, username: info.RecipientUsername})
			}
		}
	default:
		if info.SenderUsername != "" {
			updates = append(updates, usernameUpdate{jid: info.Sender, username: info.SenderUsername})
		} else if info.Sender.Server == types.HiddenUserServer && !info.SenderAlt.IsEmpty() {
			// A message from a LID that comes with the sender's number but no
			// username: they have none.
			updates = append(updates, usernameUpdate{jid: info.Sender, delete: true})
		}
	}
	if len(updates) > 0 {
		go acc.learnUsernames(updates, "message")
	}
}

func (acc *Account) learnUsernamesFromGroup(group *types.GroupInfo) {
	if group == nil || !acc.usernameDisplayEnabled() {
		return
	}
	var updates []usernameUpdate
	for _, p := range group.Participants {
		if p.Username == "" {
			continue
		}
		target := p.LID
		if target.IsEmpty() {
			target = p.JID
		}
		updates = append(updates, usernameUpdate{jid: target, username: p.Username})
	}
	acc.learnUsernames(updates, "group")
}

// primaryFeatures is the feature list the phone last synced, and whether one
// ever arrived.
func (acc *Account) primaryFeatures() (map[string]bool, bool) {
	if acc.db == nil {
		return nil, false
	}
	var raw string
	if acc.db.QueryRow(`SELECT value FROM app_settings WHERE key = ?`, primaryFeaturesKey).Scan(&raw) != nil {
		return nil, false
	}
	var list []string
	if json.Unmarshal([]byte(raw), &list) != nil {
		return nil, false
	}
	out := make(map[string]bool, len(list))
	for _, f := range list {
		out[f] = true
	}
	return out, true
}

func (acc *Account) storePrimaryFeatures(evt *events.PrimaryFeatures) {
	raw, err := json.Marshal(evt.Flags)
	if err != nil {
		return
	}
	if _, err = acc.db.Exec(`INSERT INTO app_settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value=excluded.value`, primaryFeaturesKey, raw); err != nil {
		log.Printf("Couldn't store the phone's feature list: %v", err)
		return
	}
	acc.db.Exec(`DELETE FROM app_settings WHERE key = ?`, usernameCreateRefusedKey)
	features, _ := acc.primaryFeatures()
	log.Printf("Phone features: %d synced, username_supported=%v", len(evt.Flags), features[primaryFeatureUsernameSupported])
	if features[primaryFeatureUsernameSupported] {
		go acc.refreshOwnUsername(nil)
	} else {
		acc.broadcastOwnUsername()
	}
}

// usernameCreationAllowed is WA Web's isUsernameCreationMode. Before the
// phone has ever synced its feature list (linked before whatSnap kept it),
// creating is offered and the server decides.
func (acc *Account) usernameCreationAllowed() (allowed, readOnlyLinked bool) {
	features, known := acc.primaryFeatures()
	if !known {
		var refused string
		acc.db.QueryRow(`SELECT CAST(value AS TEXT) FROM app_settings WHERE key = ?`, usernameCreateRefusedKey).Scan(&refused)
		return refused == "", false
	}
	linked := features[primaryFeatureUsernameAccountLinking]
	return features[primaryFeatureUsernameSupported] && !features[primaryFeatureUsernameReservationOnly] && !linked, linked
}

type ownUsernameInfo struct {
	Username string
	State    string
	Key      string
}

func (acc *Account) loadOwnUsername() ownUsernameInfo {
	var info ownUsernameInfo
	if acc.db == nil {
		return info
	}
	read := func(key string) string {
		var v string
		acc.db.QueryRow(`SELECT CAST(value AS TEXT) FROM app_settings WHERE key = ?`, key).Scan(&v)
		return v
	}
	info.Username = read(ownUsernameKey)
	info.State = read(ownUsernameStateKey)
	info.Key = read(ownUsernameKeyKey)
	return info
}

func (acc *Account) saveOwnUsername(info ownUsernameInfo) {
	for key, value := range map[string]string{ownUsernameKey: info.Username, ownUsernameStateKey: info.State, ownUsernameKeyKey: info.Key} {
		if value == "" {
			acc.db.Exec(`DELETE FROM app_settings WHERE key = ?`, key)
		} else {
			acc.db.Exec(`INSERT INTO app_settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value=excluded.value`, key, value)
		}
	}
	if lid := acc.wa().Store.GetLID(); !lid.IsEmpty() {
		update := usernameUpdate{jid: lid, username: info.Username, delete: info.Username == ""}
		acc.learnUsernames([]usernameUpdate{update}, "own")
	}
}

func (acc *Account) ownUsernamePayload() map[string]interface{} {
	info := acc.loadOwnUsername()
	canCreate, linked := acc.usernameCreationAllowed()
	minLen, maxLen := acc.usernameLengths()
	readOnly := info.State == string(whatsmeow.UsernameStateReserved) || (info.State == string(whatsmeow.UsernameStateActive) && linked)
	return map[string]interface{}{
		"username": info.Username,
		"state":    info.State,
		"key":      info.Key,
		// WAWebProfileDrawerUsername: the section shows with a username, or
		// when the phone lets you create one.
		"show":         info.State != "" && info.Username != "" || (info.State == "" && canCreate),
		"canCreate":    canCreate,
		"readOnly":     readOnly,
		"keyChoice":    !acc.serverFlagBool(abPropUsernameKeyDisplayUI, false),
		"minLength":    minLen,
		"maxLength":    maxLen,
		"search":       acc.usernameContactlessChatEnabled(),
		"requireAt":    !acc.serverFlagBool(abPropUsernameSearchWithoutAtSign, false),
		"debounceMs":   acc.serverFlagInt(abPropUsernameCheckDebounceMS, 600),
		"globalSearch": acc.usernameContactlessChatEnabled() && acc.serverFlagBool(abPropUsernameGlobalSearch, false),
	}
}

func (acc *Account) broadcastOwnUsername() {
	acc.broadcastEvent("own_username", acc.ownUsernamePayload())
}

// refreshOwnUsername asks the server for this account's username, as WA Web
// does when its profile opens (WAWebGetUsernameQueryJob).
func (acc *Account) refreshOwnUsername(conn net.Conn) {
	if acc.wa() == nil || !acc.wa().IsLoggedIn() {
		acc.broadcastOwnUsername()
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	own, err := acc.wa().GetOwnUsername(ctx)
	if err != nil {
		log.Printf("Couldn't fetch own username: %v", err)
		acc.broadcastOwnUsername()
		return
	}
	info := ownUsernameInfo{}
	if own != nil {
		info = ownUsernameInfo{Username: own.Username, State: string(own.State), Key: own.Key}
		if info.Key != "" && !acc.isUsernameKey(info.Key) {
			log.Printf("Own username key from the server doesn't look like a key; ignoring it")
			info.Key = ""
		}
	}
	log.Printf("Own username: present=%v state=%q key=%v", info.Username != "", info.State, info.Key != "")
	acc.saveOwnUsername(info)
	acc.broadcastOwnUsername()
}

func (acc *Account) handleOwnUsernameSync(evt *events.OwnUsernameSync) {
	if lid := acc.wa().Store.GetLID(); !evt.LID.IsEmpty() && evt.LID.User != lid.User {
		log.Printf("Own username sync for another LID; ignoring")
		return
	}
	if evt.Info == nil {
		acc.refreshOwnUsername(nil)
		return
	}
	info := ownUsernameInfo{Username: evt.Info.Username, State: evt.Info.State, Key: evt.Info.Key}
	if info.Key != "" && !acc.isUsernameKey(info.Key) {
		info.Key = ""
	}
	acc.saveOwnUsername(info)
	acc.broadcastOwnUsername()
}

func (acc *Account) handleUsernameChange(evt *events.UsernameChange) {
	if !acc.usernameDisplayEnabled() || acc.isOwnJID(evt.LID) {
		return
	}
	acc.learnUsernames([]usernameUpdate{{jid: evt.LID, username: evt.Username, delete: evt.Deleted}}, "notification")
	acc.broadcastChats()
}

// usernameErrorText is what WA Web says for a failed username change
// (WAWebUsernameErrorUtils, WAWebUsernameStringUtils).
func usernameErrorText(err error) string {
	switch whatsmeow.UsernameErrorCode(err) {
	case whatsmeow.UsernameErrChangeBlocked:
		return "You can't make changes to your username right now. Try again later."
	case whatsmeow.UsernameErrNotAvailable:
		return "This username is not available."
	default:
		return "We couldn't complete your request."
	}
}

func usernameValidationText(err error, minLen, maxLen int) string {
	var verr whatsmeow.UsernameValidationError
	if !errors.As(err, &verr) {
		return ""
	}
	switch verr {
	case whatsmeow.UsernameInvalidCharacter:
		return "Usernames can only have a-z, 0-9, periods and underscores."
	case whatsmeow.UsernameInvalidLength:
		return "Use between " + strconv.Itoa(minLen) + "-" + strconv.Itoa(maxLen) + " characters for your username."
	case whatsmeow.UsernameInvalidNoLetters:
		return "Choose a username with at least one letter."
	case whatsmeow.UsernameInvalidPeriods:
		return "Usernames can't start or end with a period or have 2 periods in a row."
	case whatsmeow.UsernameInvalidDomainSuffix:
		return "Usernames can't end with a domain."
	case whatsmeow.UsernameInvalidWWWPrefix:
		return "Usernames can't start with www."
	default:
		return "This username is not available."
	}
}

func (acc *Account) handleCheckUsername(conn net.Conn, raw json.RawMessage) {
	var data struct {
		Username string `json:"username"`
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		name := whatsmeow.StripUsernameAt(data.Username)
		result := map[string]interface{}{"username": data.Username, "available": false, "error": ""}
		defer acc.sendEvent(conn, "username_check", result)
		minLen, maxLen := acc.usernameLengths()
		if err := whatsmeow.ValidateUsername(name, minLen, maxLen); err != nil {
			result["error"] = usernameValidationText(err, minLen, maxLen)
			return
		}
		ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
		defer cancel()
		available, suggestions, err := acc.wa().CheckUsernameAvailability(ctx, name, acc.usernameSession())
		if err != nil {
			log.Printf("Username availability check failed: %v", err)
		}
		result["available"] = available
		result["suggestions"] = suggestions
		if !available {
			result["error"] = "This username is not available."
		}
	}()
}

func (acc *Account) handleSetUsername(conn net.Conn, raw json.RawMessage) {
	var data struct {
		Username string `json:"username"`
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		name := whatsmeow.StripUsernameAt(data.Username)
		previous := acc.loadOwnUsername()
		result := map[string]interface{}{"username": name, "previous": previous.Username, "ok": false, "error": ""}
		defer acc.sendEvent(conn, "username_saved", result)
		if name != "" {
			minLen, maxLen := acc.usernameLengths()
			if err := whatsmeow.ValidateUsername(name, minLen, maxLen); err != nil {
				result["error"] = usernameValidationText(err, minLen, maxLen)
				return
			}
		}
		ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
		defer cancel()
		reserved := previous.State == string(whatsmeow.UsernameStateReserved)
		if err := acc.wa().SetUsername(ctx, name, reserved, acc.usernameSession()); err != nil {
			code := whatsmeow.UsernameErrorCode(err)
			log.Printf("Setting username failed (code %d): %v", code, err)
			result["error"] = usernameErrorText(err)
			if code == 403 && previous.Username == "" {
				if _, known := acc.primaryFeatures(); !known {
					// WA Web only offers creating one when the phone says
					// usernames are supported; we offered it not knowing.
					acc.db.Exec(`INSERT INTO app_settings (key, value) VALUES (?, '1') ON CONFLICT(key) DO UPDATE SET value=excluded.value`, usernameCreateRefusedKey)
					result["error"] = "WhatsApp doesn't let this account create a username yet. When it does, you can create one on your phone."
					result["refused"] = true
					acc.broadcastOwnUsername()
				}
			}
			return
		}
		info := ownUsernameInfo{Username: name, Key: previous.Key}
		if name != "" {
			info.State = string(whatsmeow.UsernameStateActive)
		} else {
			// WA Web's delete dialog removes the key along with the name.
			if previous.Key != "" {
				if err := acc.wa().SetUsernameKey(ctx, ""); err != nil {
					log.Printf("Removing the username key after deleting the username failed: %v", err)
				}
			}
			info.Key = ""
		}
		acc.saveOwnUsername(info)
		result["ok"] = true
		result["offerKey"] = name != "" && previous.Username == "" && info.Key == "" && acc.usernameKeyUpsell(name)
		acc.broadcastOwnUsername()
	}()
}

func (acc *Account) handleSetUsernameKey(conn net.Conn, raw json.RawMessage) {
	var data struct {
		Key string `json:"key"`
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		previous := acc.loadOwnUsername()
		result := map[string]interface{}{"key": data.Key, "previous": previous.Key, "ok": false, "error": ""}
		defer acc.sendEvent(conn, "username_key_saved", result)
		if data.Key != "" && !acc.isUsernameKey(data.Key) {
			result["error"] = "We couldn't complete your request."
			return
		}
		ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
		defer cancel()
		if err := acc.wa().SetUsernameKey(ctx, data.Key); err != nil {
			log.Printf("Setting username key failed (code %d): %v", whatsmeow.UsernameErrorCode(err), err)
			result["error"] = "We couldn't complete your request."
			return
		}
		previous.Key = data.Key
		acc.saveOwnUsername(previous)
		result["ok"] = true
		acc.broadcastOwnUsername()
	}()
}

// parseUsernameQuery reads what someone typed to find a person by username,
// as WA Web's useDebouncedUsernameLookup does: "@name", or "@name:key" with
// the person's username key. Without requireAt, a bare name works too.
// keyInvalid is set when a key was typed that can't be one.
func (acc *Account) parseUsernameQuery(text string, requireAt bool) (name, key string, keyInvalid, ok bool) {
	text = strings.TrimSpace(text)
	hasAt := strings.HasPrefix(text, "@")
	if requireAt && !hasAt {
		return "", "", false, false
	}
	name = strings.TrimPrefix(text, "@")
	if hasAt {
		if before, after, found := strings.Cut(name, ":"); found {
			name = before
			if acc.isUsernameKey(after) {
				key = after
			} else {
				keyInvalid = true
			}
		}
	}
	minLen, maxLen := acc.usernameLengths()
	if whatsmeow.ValidateUsername(name, minLen, maxLen) != nil {
		return "", "", false, false
	}
	return name, key, keyInvalid, true
}

func (acc *Account) handleLookupUsername(conn net.Conn, raw json.RawMessage) {
	var data struct {
		Query string `json:"query"`
		Key   string `json:"key"`
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		result := map[string]interface{}{"query": data.Query, "status": "none", "jid": "", "username": "", "name": "", "error": ""}
		defer acc.sendEvent(conn, "username_lookup", result)
		if !acc.usernameContactlessChatEnabled() {
			return
		}
		requireAt := !acc.serverFlagBool(abPropUsernameSearchWithoutAtSign, false)
		name, key, keyInvalid, ok := acc.parseUsernameQuery(data.Query, requireAt)
		if !ok {
			return
		}
		result["username"] = name
		if data.Key != "" {
			key = strings.ToUpper(strings.TrimSpace(data.Key))
			keyInvalid = !acc.isUsernameKey(key)
		}
		if keyInvalid {
			result["status"] = "key_required"
			result["error"] = "Wrong key entered. Try again."
			return
		}
		ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
		defer cancel()
		found, err := acc.wa().LookupUsername(ctx, name, key)
		if err != nil {
			log.Printf("Username lookup failed (code %d): %v", whatsmeow.UsernameErrorCode(err), err)
			result["status"] = "error"
			switch whatsmeow.UsernameErrorCode(err) {
			case whatsmeow.UsernameErrKeyRequestorRateLimited:
				result["error"] = "Too many attempts. Try again later."
			case whatsmeow.UsernameErrKeyRequesteeRateLimited:
				result["error"] = "This account can't be reached with their key right now. Please try again later or contact them by phone number."
			default:
				result["error"] = "Couldn't check this username. Try again."
			}
			return
		}
		switch {
		case found.KeyRequired:
			result["status"] = "key_required"
			if found.Username != "" {
				result["username"] = found.Username
			}
			if key != "" {
				result["error"] = "Wrong key entered. Try again."
			}
		case found.Found:
			username := found.Username
			if username == "" {
				username = name
			}
			acc.learnUsernames([]usernameUpdate{{jid: found.JID, username: username}}, "lookup")
			chat := acc.preferPN(found.JID)
			result["status"] = "found"
			result["jid"] = chat.String()
			result["username"] = username
			if found.VerifiedName != nil && found.VerifiedName.Details != nil {
				result["name"] = found.VerifiedName.Details.GetVerifiedName()
			}
			if n := acc.resolveDisplayName(chat); n != "" && !looksLikePhoneLabel(n) && !strings.HasPrefix(n, "@") {
				result["name"] = n
			}
		default:
			result["status"] = "not_found"
		}
	}()
}

func randomBytes(n int) []byte {
	b := make([]byte, n)
	_, _ = rand.Read(b)
	return b
}
