package main

import (
	"log"
	"time"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
)

// Chat themes (wa_web_chat_themes): a chat's colour scheme and wallpaper,
// set from a phone with a CHAT_THEME_SETTING protocol message, newest
// settingTimestampMS wins. whatSnap only tints the drawn message list with
// them; the chat's text for screen readers doesn't change.

func (acc *Account) ensureChatThemeColumns() {
	colCache := map[string]map[string]bool{}
	acc.addColumnIfMissing(colCache, "chats", "chat_theme", "TEXT DEFAULT ''")
	acc.addColumnIfMissing(colCache, "chats", "chat_theme_ms", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "chat_wallpaper_light", "INTEGER DEFAULT 0")
	acc.addColumnIfMissing(colCache, "chats", "chat_wallpaper_dark", "INTEGER DEFAULT 0")
}

// applyChatTheme stores a chat's theme and notes the change in the chat.
func (acc *Account) applyChatTheme(chat types.JID, sender types.JID, fromMe bool, setting *waE2E.ChatThemeSetting, msgID string, at time.Time) {
	if setting == nil {
		return
	}
	ms := setting.GetSettingTimestampMS()
	if ms == 0 {
		ms = at.UnixMilli()
	}
	theme := setting.GetColorSchemeID()
	var light, dark uint32
	if solid := setting.GetSolidColor(); solid != nil {
		light, dark = solid.GetBackgroundLightArgb(), solid.GetBackgroundDarkArgb()
	}
	if setting.GetClearTheme() {
		theme, light, dark = "", 0, 0
	}
	res, err := acc.db.Exec(`UPDATE chats SET chat_theme = ?, chat_wallpaper_light = ?, chat_wallpaper_dark = ?, chat_theme_ms = ?
		WHERE jid = ? AND COALESCE(chat_theme_ms, 0) <= ?`, theme, light, dark, ms, chat.String(), ms)
	if err != nil {
		log.Printf("Couldn't store chat theme for %s: %v", chat, err)
		return
	}
	if n, _ := res.RowsAffected(); n == 0 {
		return
	}
	who := "You"
	if !fromMe {
		who = acc.resolveDisplayName(sender)
	}
	text := who + " changed the chat theme"
	if theme == "" && light == 0 {
		text = who + " reset the chat theme"
	}
	acc.insertGroupSystemMessage(chat.String(), msgID, text, at, false)
	acc.broadcastChats()
}
