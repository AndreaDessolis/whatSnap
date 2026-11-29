package main

import (
	"context"
	"encoding/json"
	"log"
	"net"
	"strconv"
	"strings"
	"time"

	"google.golang.org/protobuf/proto"
	"google.golang.org/protobuf/reflect/protoreflect"

	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waSyncAction"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
)

// Settings sync: WhatsApp Web and its desktop apps share some settings
// between themselves through app state (WAWebSettingsSync, regular_low).
// Each setting is its own mutation, indexed by platform, setting and target
// ("app" or a chat), holding just that one field of SettingsSyncAction.
// WhatsApp for Windows writes HYBRID and takes WEB and HYBRID ones, so
// whatSnap, a Windows app, does the same. Of the per-chat ones only the
// notification tone is used (WhatsApp for Windows' chat tone, applied by
// WA Web's applyPerChatSetting); wallpapers and chat themes don't exist here.
//
// WhatsApp only sends them once the phone lists settings_sync_enabled
// among its features and the server's flag of the same name is on. whatSnap
// doesn't wait for either: the phone's list is synced once at linking, so a
// whatSnap updated later never hears it, and devices with the feature off
// just ignore these mutations.

const (
	settingsSyncTimeKey = "settings_sync_ts:"
	// syncedValueKey keeps each app-wide synced setting's newest value in
	// this account's database, so every account has its own (one phone's
	// theme or tones don't carry over to another account) and the window
	// can take them again when it switches to the account.
	syncedValueKey = "synced_value:"
)

func (acc *Account) storeSyncedValue(name string, value interface{}, keepExisting bool) {
	raw, err := json.Marshal(value)
	if err != nil {
		return
	}
	verb := "INSERT OR REPLACE"
	if keepExisting {
		verb = "INSERT OR IGNORE"
	}
	acc.db.Exec(verb+` INTO app_settings (key, value) VALUES (?, ?)`, syncedValueKey+name, string(raw))
}

// syncedValues is every synced setting this account has a value for, by its
// WhatsApp name (isEnterToSendEnabled, appTheme...).
func (acc *Account) syncedValues() map[string]interface{} {
	out := map[string]interface{}{}
	rows, err := acc.db.Query(`SELECT key, CAST(value AS TEXT) FROM app_settings WHERE substr(key, 1, ?) = ?`, len(syncedValueKey), syncedValueKey)
	if err != nil {
		return out
	}
	defer rows.Close()
	for rows.Next() {
		var key, raw string
		if rows.Scan(&key, &raw) != nil {
			continue
		}
		var value interface{}
		if json.Unmarshal([]byte(raw), &value) == nil {
			out[strings.TrimPrefix(key, syncedValueKey)] = value
		}
	}
	return out
}

func (acc *Account) handleGetSyncedSettings(conn net.Conn) {
	acc.sendEvent(conn, "synced_settings", acc.syncedValues())
}

// handleStoreSyncedSettings keeps values chosen on this computer that
// WhatsApp has no settings sync for (the clock format, which only the phone
// sends), so they stay this account's choice. Nothing is sent anywhere.
func (acc *Account) handleStoreSyncedSettings(raw json.RawMessage) {
	var values map[string]interface{}
	if json.Unmarshal(raw, &values) != nil {
		return
	}
	for name, value := range values {
		acc.storeSyncedValue(name, value, false)
	}
}

// handleSeedSyncedSettings takes the window's current values for the synced
// settings this account has none of yet (an account set up before they were
// kept per account). Nothing is sent to the other devices, and a value the
// account already has stays.
func (acc *Account) handleSeedSyncedSettings(raw json.RawMessage) {
	var values map[string]interface{}
	if json.Unmarshal(raw, &values) != nil {
		return
	}
	for name, value := range values {
		acc.storeSyncedValue(name, value, true)
	}
}

func settingName(fd protoreflect.FieldDescriptor) string {
	name := fd.JSONName()
	if strings.HasSuffix(name, "ID") {
		name = name[:len(name)-2] + "Id"
	}
	return name
}

func settingField(name string) protoreflect.FieldDescriptor {
	fields := (&waSyncAction.SettingsSyncAction{}).ProtoReflect().Descriptor().Fields()
	for i := range fields.Len() {
		if settingName(fields.Get(i)) == name {
			return fields.Get(i)
		}
	}
	return nil
}

// settingTimeKey names where the newest change of a setting is remembered:
// per key for app-wide ones, per key and chat for per-chat ones.
func settingTimeKey(key waSyncAction.SettingsSyncAction_SettingKey, chat string) string {
	name := settingsSyncTimeKey + strconv.Itoa(int(key))
	if chat != "" {
		name += ":" + chat
	}
	return name
}

func (acc *Account) settingSyncedAt(key waSyncAction.SettingsSyncAction_SettingKey, chat string) int64 {
	var ms int64
	acc.db.QueryRow(`SELECT CAST(value AS INTEGER) FROM app_settings WHERE key = ?`, settingTimeKey(key, chat)).Scan(&ms)
	return ms
}

func (acc *Account) noteSettingSyncedAt(key waSyncAction.SettingsSyncAction_SettingKey, chat string, at time.Time) {
	acc.db.Exec(`INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, ?)`, settingTimeKey(key, chat), at.UnixMilli())
}

// noteChatToneSync takes another device's notification tone for one chat.
// The target is that chat's JID as WhatsApp keeps it, often the LID.
func (acc *Account) noteChatToneSync(v *events.SettingsSync) {
	if v.Key != waSyncAction.SettingsSyncAction_NOTIFICATION_TONE_ID || v.Action == nil || v.Action.NotificationToneID == nil {
		return
	}
	chat := acc.appStateChatJID(v.Target)
	if v.Timestamp.UnixMilli() <= acc.settingSyncedAt(v.Key, chat) {
		return
	}
	acc.noteSettingSyncedAt(v.Key, chat, v.Timestamp)
	acc.broadcastEvent("chat_tone", map[string]interface{}{"jid": chat, "tone": v.Action.GetNotificationToneID()})
}

// handleSyncChatTone shares a chat's notification tone the way WhatsApp
// for Windows does (useMappedSettingSync with the chat as target).
func (acc *Account) handleSyncChatTone(raw json.RawMessage) {
	var data struct {
		JID  string `json:"jid"`
		Tone int32  `json:"tone"`
	}
	if json.Unmarshal(raw, &data) != nil {
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil || data.Tone < 0 || data.Tone > 11 {
		return
	}
	key := waSyncAction.SettingsSyncAction_NOTIFICATION_TONE_ID
	action := &waSyncAction.SettingsSyncAction{NotificationToneID: proto.Int32(data.Tone)}
	patch := appstate.BuildSettingsSync(waSyncAction.SettingsSyncAction_HYBRID, key, acc.syncdChatJID(jid).String(), action)
	acc.noteSettingSyncedAt(key, acc.preferPN(jid).String(), time.Now())
	go func() {
		if err := acc.sendAppStateWithRetry(context.Background(), patch); err != nil {
			log.Printf("Syncing the notification tone of %s failed: %v", jid, err)
		}
	}()
}

func (acc *Account) noteSettingsSync(v *events.SettingsSync) {
	if v.Platform != waSyncAction.SettingsSyncAction_WEB && v.Platform != waSyncAction.SettingsSyncAction_HYBRID {
		return
	}
	if v.Target != appstate.SettingsSyncAppTarget {
		acc.noteChatToneSync(v)
		return
	}
	msg := v.Action.ProtoReflect()
	fd := msg.Descriptor().Fields().ByNumber(protoreflect.FieldNumber(v.Key))
	if fd == nil || !msg.Has(fd) {
		log.Printf("Skipping settings sync for key %d: no value", v.Key)
		return
	}
	if v.Timestamp.UnixMilli() <= acc.settingSyncedAt(v.Key, "") {
		return
	}
	acc.noteSettingSyncedAt(v.Key, "", v.Timestamp)
	name := settingName(fd)
	var value interface{}
	switch val := msg.Get(fd); fd.Kind() {
	case protoreflect.BoolKind:
		value = val.Bool()
	case protoreflect.EnumKind:
		value = int(val.Enum())
	case protoreflect.Int32Kind:
		value = val.Int()
	case protoreflect.StringKind:
		value = val.String()
	default:
		return
	}
	if pref, ok := acc.syncedAppPrefs[name]; ok {
		on, isBool := value.(bool)
		if name == "mediaUploadQuality" {
			switch waSyncAction.SettingsSyncAction_MediaQualitySetting(value.(int)) {
			case waSyncAction.SettingsSyncAction_HD:
				on, isBool = true, true
			case waSyncAction.SettingsSyncAction_STANDARD:
				on, isBool = false, true
			}
		}
		if name == "mediaAutoDownloadQuality" {
			// AUTO (pick by connection) isn't offered here; like WhatsApp
			// Web without that option, it counts as standard.
			on, isBool = value.(int) == int(waSyncAction.SettingsSyncAction_MEDIA_AUTO_DOWNLOAD_QUALITY_HD), true
		}
		if !isBool {
			return
		}
		acc.db.Exec(`INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, ?)`, "pref:"+pref, boolToInt(on))
		acc.broadcastEvent("app_prefs", acc.appPrefsPayload())
		return
	}
	acc.storeSyncedValue(name, value, false)
	acc.broadcastEvent("synced_setting", map[string]interface{}{"name": name, "value": value})
}

func (acc *Account) syncSettings(changes map[string]interface{}) {
	if len(changes) == 0 {
		return
	}
	now := time.Now()
	patch := appstate.PatchInfo{Type: appstate.WAPatchRegularLow}
	var keys []waSyncAction.SettingsSyncAction_SettingKey
	for name, value := range changes {
		fd := settingField(name)
		if fd == nil {
			continue
		}
		var val protoreflect.Value
		switch v := value.(type) {
		case bool:
			if fd.Kind() != protoreflect.BoolKind {
				continue
			}
			val = protoreflect.ValueOfBool(v)
		case float64:
			switch fd.Kind() {
			case protoreflect.Int32Kind:
				val = protoreflect.ValueOfInt32(int32(v))
			case protoreflect.EnumKind:
				val = protoreflect.ValueOfEnum(protoreflect.EnumNumber(v))
			default:
				continue
			}
		default:
			continue
		}
		if _, pref := acc.syncedAppPrefs[name]; !pref {
			acc.storeSyncedValue(name, value, false)
		}
		action := &waSyncAction.SettingsSyncAction{}
		action.ProtoReflect().Set(fd, val)
		key := waSyncAction.SettingsSyncAction_SettingKey(fd.Number())
		one := appstate.BuildSettingsSync(waSyncAction.SettingsSyncAction_HYBRID, key, appstate.SettingsSyncAppTarget, action)
		patch.Mutations = append(patch.Mutations, one.Mutations...)
		keys = append(keys, key)
	}
	if len(patch.Mutations) == 0 {
		return
	}
	for _, key := range keys {
		acc.noteSettingSyncedAt(key, "", now)
	}
	go func() {
		if err := acc.sendAppStateWithRetry(context.Background(), patch); err != nil {
			log.Printf("Syncing %d settings to the other devices failed: %v", len(patch.Mutations), err)
		}
	}()
}

func (acc *Account) handleSyncSettings(raw json.RawMessage) {
	var changes map[string]interface{}
	if json.Unmarshal(raw, &changes) == nil {
		acc.syncSettings(changes)
	}
}

func (acc *Account) syncAppPrefs(changed map[string]bool) {
	changes := map[string]interface{}{}
	for name, pref := range acc.syncedAppPrefs {
		v, ok := changed[pref]
		if !ok {
			continue
		}
		if name == "mediaUploadQuality" {
			quality := waSyncAction.SettingsSyncAction_STANDARD
			if v {
				quality = waSyncAction.SettingsSyncAction_HD
			}
			changes[name] = float64(quality)
		} else if name == "mediaAutoDownloadQuality" {
			quality := waSyncAction.SettingsSyncAction_MEDIA_AUTO_DOWNLOAD_QUALITY_STANDARD
			if v {
				quality = waSyncAction.SettingsSyncAction_MEDIA_AUTO_DOWNLOAD_QUALITY_HD
			}
			changes[name] = float64(quality)
		} else {
			changes[name] = v
		}
	}
	acc.syncSettings(changes)
}
