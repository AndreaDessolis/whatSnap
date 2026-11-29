package main

import (
	"context"
	"encoding/json"
	"net"

	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/types"
)

func (acc *Account) handleGetOwnProfile(conn net.Conn) {
	go func() {
		if acc.wa().Store.ID == nil {
			acc.sendEvent(conn, "error", map[string]string{"message": "not logged in"})
			return
		}
		myJID := acc.wa().Store.ID.ToNonAD()
		about := ""
		aboutDuration := -1
		aboutLoaded := false
		// GetUserInfo's Status comes from the legacy usync <status/> node,
		// which the server stops keeping in sync with SetStatusMessage's
		// newer mex mutation - GetTextStatus is the read-side counterpart
		// of that mutation and is the only reliable way to get a fresh
		// value.
		if status, err := acc.wa().GetTextStatus(context.Background(), myJID); err == nil {
			aboutLoaded = true
			if status != nil {
				about = status.Text
				if status.EphemeralDurationSec > 0 {
					aboutDuration = status.EphemeralDurationSec
				}
			}
		}
		profile := map[string]interface{}{
			"jid":      myJID.String(),
			"pushName": acc.wa().Store.PushName,
		}
		if aboutLoaded {
			profile["about"] = about
			profile["aboutDuration"] = aboutDuration
		}
		acc.sendEvent(conn, "own_profile", profile)
	}()
}

func (acc *Account) handleSetPushName(raw json.RawMessage) {
	var data SetPushNameData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		ctx := context.Background()
		if err := acc.wa().SendAppState(ctx, appstate.BuildSettingPushName(data.Name)); err != nil {
			acc.broadcastEvent("error", map[string]string{"message": err.Error()})
			return
		}
		acc.wa().Store.PushName = data.Name
		if err := acc.wa().Store.Save(ctx); err != nil {
			acc.broadcastEvent("error", map[string]string{"message": err.Error()})
			return
		}
		acc.broadcastEvent("own_profile", map[string]interface{}{
			"jid":      acc.wa().Store.ID.ToNonAD().String(),
			"pushName": acc.wa().Store.PushName,
		})
	}()
}

func (acc *Account) broadcastPrivacySettings(forceRefresh bool) {
	c := acc.wa()
	if c == nil || !c.IsLoggedIn() {
		return
	}
	settings, err := c.TryFetchPrivacySettings(context.Background(), forceRefresh)
	if err != nil {
		return
	}
	acc.broadcastEvent("privacy_settings", privacySettingsToMap(settings))
}

func (acc *Account) handleGetPrivacySettings(conn net.Conn) {
	go func() {
		settings, err := acc.wa().TryFetchPrivacySettings(context.Background(), true)
		if err != nil {
			acc.sendEvent(conn, "error", map[string]string{"message": err.Error()})
			return
		}
		acc.sendEvent(conn, "privacy_settings", privacySettingsToMap(settings))
	}()
}

func (acc *Account) handleSetPrivacySetting(raw json.RawMessage) {
	var data SetPrivacySettingData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		acc.privacyMu.Lock()
		defer acc.privacyMu.Unlock()

		ctx := context.Background()
		if data.Name == "groupadd" && data.Value == "none" {
			acc.broadcastEvent("error", map[string]string{
				"message": "WhatsApp doesn't allow Nobody for Groups privacy.",
			})
			acc.broadcastPrivacySettings(true)
			return
		}

		settings, err := acc.wa().SetPrivacySetting(
			ctx,
			types.PrivacySettingType(data.Name),
			types.PrivacySetting(data.Value),
		)
		if err != nil {
			acc.broadcastEvent("error", map[string]string{"message": err.Error()})
			acc.broadcastPrivacySettings(true)
			return
		}
		// whatsmeow's SetPrivacySetting copies its cached struct and doesn't inspect
		// <category value="error">; re-fetch from server to verify & merge safely.
		fresh, fetchErr := acc.wa().TryFetchPrivacySettings(ctx, true)
		if fetchErr != nil {
			acc.broadcastEvent("privacy_settings", privacySettingsToMap(&settings))
			return
		}
		mapped := privacySettingsToMap(fresh)
		if got, ok := mapped[data.Name].(string); ok && data.Value != "" && got != data.Value {
			acc.broadcastEvent("error", map[string]string{
				"message": "Couldn't change that privacy setting on WhatsApp.",
			})
		}
		acc.broadcastEvent("privacy_settings", mapped)
	}()
}

func privacySettingsToMap(settings *types.PrivacySettings) map[string]interface{} {
	return map[string]interface{}{
		"groupadd":     string(settings.GroupAdd),
		"last":         string(settings.LastSeen),
		"status":       string(settings.Status),
		"profile":      string(settings.Profile),
		"readreceipts": string(settings.ReadReceipts),
		"online":       string(settings.Online),
		"calladd":      string(settings.CallAdd),
		"messages":     string(settings.Messages),
		"defense":      string(settings.Defense),
	}
}
