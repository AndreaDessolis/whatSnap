package main

import (
	"archive/zip"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net"
	"os"
	"strings"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/types"
)

type ExportChatData struct {
	JID      string `json:"jid"`
	DestPath string `json:"dest_path"`
}

func (acc *Account) downloadMediaForExportSync(messageID string) (path string, ok bool) {
	// View once media is never exported, opened or not, as on the phone.
	if acc.viewOnceState(messageID) != 0 {
		return "", false
	}
	var cached string
	acc.db.QueryRow("SELECT COALESCE(media_path, '') FROM messages WHERE id = ?", messageID).Scan(&cached)
	if cached != "" {
		if _, statErr := os.Stat(cached); statErr == nil {
			return cached, true
		}
	}

	ctx := whatsmeow.WithMediaDownloadMode(acc.ctx, true)
	for attempt := 0; attempt < 2; attempt++ {
		p, _, _, _, err := acc.downloadMessageMediaToFile(ctx, messageID, nil)
		if err == nil {
			return p, true
		}

		expired := whatsmeow.IsMediaExpired(err)
		if attempt != 0 || !expired {
			return "", false
		}

		ch, removeWaiter := acc.addMediaRetryWaiter(messageID)
		defer removeWaiter()
		if retryErr := acc.requestMediaRetry(ctx, messageID); retryErr != nil {
			return "", false
		}
		select {
		case success := <-ch:
			if !success {
				acc.takeMediaRetryFailure(messageID)
				return "", false
			}
		case <-time.After(45 * time.Second):
			return "", false
		case <-ctx.Done():
			return "", false
		}
	}
	return "", false
}

func (acc *Account) handleExportChat(conn net.Conn, raw json.RawMessage) {
	var data ExportChatData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil {
		return
	}

	if acc.chatSharingLimited(jid.String()) {
		acc.broadcastEvent("error", map[string]string{"message": acc.chatPrivacyName(jid.String()) + " is on in this chat, so it can't be exported."})
		return
	}
	go func() {
		var chatName string
		acc.db.QueryRow("SELECT COALESCE(name, '') FROM chats WHERE jid = ?", data.JID).Scan(&chatName)
		if chatName == "" {
			chatName = acc.resolveDisplayName(jid)
		}

		rows, queryErr := acc.db.Query(`SELECT id, COALESCE(text, ''), timestamp, from_me, COALESCE(sender_jid, ''),
				COALESCE(media_type, ''), COALESCE(is_deleted, 0)
			FROM messages WHERE jid = ? ORDER BY timestamp ASC, id ASC`, data.JID)
		if queryErr != nil {
			acc.broadcastEvent("error", map[string]string{"message": "Export failed: " + queryErr.Error()})
			return
		}
		type row struct {
			id, text, senderJID, mediaType string
			ts                             int64
			fromMe, deleted                bool
		}
		var msgRows []row
		for rows.Next() {
			var r row
			var deletedInt int
			if scanErr := rows.Scan(&r.id, &r.text, &r.ts, &r.fromMe, &r.senderJID, &r.mediaType, &deletedInt); scanErr == nil {
				r.deleted = deletedInt == 1
				msgRows = append(msgRows, r)
			}
		}
		rows.Close()

		total := len(msgRows)
		zipFile, err := os.Create(data.DestPath)
		if err != nil {
			acc.broadcastEvent("error", map[string]string{"message": "Export failed: " + err.Error()})
			return
		}
		defer zipFile.Close()
		zw := zip.NewWriter(zipFile)

		var transcript strings.Builder
		fmt.Fprintf(&transcript, "Chat export: %s\n", chatName)
		fmt.Fprintf(&transcript, "Exported: %s\n\n", time.Now().Format("2006-01-02 15:04:05"))

		mediaExported, mediaSkipped := 0, 0
		for i, r := range msgRows {
			if i%25 == 0 || i == total-1 {
				acc.broadcastEvent("export_progress", map[string]interface{}{
					"jid": data.JID, "current": i + 1, "total": total,
				})
			}

			tsStr := time.Unix(r.ts, 0).Format("2006-01-02 15:04")
			sender := "You"
			if !r.fromMe {
				if r.senderJID != "" {
					if parsed, perr := types.ParseJID(r.senderJID); perr == nil {
						sender = acc.resolveDisplayName(parsed)
					} else {
						sender = chatName
					}
				} else {
					sender = chatName
				}
			}

			if r.deleted {
				fmt.Fprintf(&transcript, "[%s] %s: This message was deleted\n", tsStr, sender)
				continue
			}

			body := acc.renderNames(r.text, nil)
			if body == "" {
				body = "[Media]"
			}

			if r.mediaType != "" {
				if path, ok := acc.downloadMediaForExportSync(r.id); ok {
					if f, openErr := os.Open(path); openErr == nil {
						entryName := "media/" + sanitizeFilenameComponent(r.id) + extForFilePath(path)
						if w, zerr := zw.Create(entryName); zerr == nil {
							if _, werr := io.Copy(w, f); werr == nil {
								body = fmt.Sprintf("%s (%s)", body, entryName)
								mediaExported++
							}
						}
						f.Close()
					} else {
						mediaSkipped++
					}
				} else {
					mediaSkipped++
					body = fmt.Sprintf("%s (media unavailable)", body)
				}
			}

			fmt.Fprintf(&transcript, "[%s] %s: %s\n", tsStr, sender, body)
		}

		if w, zerr := zw.Create("transcript.txt"); zerr == nil {
			io.WriteString(w, transcript.String())
		}
		if err := zw.Close(); err != nil {
			log.Println("Error finalizing export zip:", err)
			acc.broadcastEvent("error", map[string]string{"message": "Export failed while finalizing archive: " + err.Error()})
			return
		}

		acc.broadcastEvent("chat_exported", map[string]interface{}{
			"jid": data.JID, "path": data.DestPath, "message_count": total,
			"media_exported": mediaExported, "media_skipped": mediaSkipped,
		})
	}()
}

type ExportChatTextData struct {
	JID      string `json:"jid"`
	DestPath string `json:"dest_path"`
}

func (acc *Account) handleExportChatText(conn net.Conn, raw json.RawMessage) {
	var data ExportChatTextData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil {
		return
	}

	if acc.chatSharingLimited(jid.String()) {
		acc.broadcastEvent("error", map[string]string{"message": acc.chatPrivacyName(jid.String()) + " is on in this chat, so it can't be exported."})
		return
	}
	go func() {
		var chatName string
		acc.db.QueryRow("SELECT COALESCE(name, '') FROM chats WHERE jid = ?", data.JID).Scan(&chatName)
		if chatName == "" {
			chatName = acc.resolveDisplayName(jid)
		}

		rows, queryErr := acc.db.Query(`SELECT COALESCE(text, ''), timestamp, from_me, COALESCE(sender_jid, ''),
				COALESCE(media_type, ''), COALESCE(is_deleted, 0)
			FROM messages WHERE jid = ? ORDER BY timestamp ASC, id ASC`, data.JID)
		if queryErr != nil {
			acc.broadcastEvent("error", map[string]string{"message": "Export failed: " + queryErr.Error()})
			return
		}

		var md strings.Builder

		// Every row is read before any name is looked up: that runs queries
		// of its own, which with the rows still open held one pooled
		// connection while waiting for another.
		type exportRow struct {
			text, senderJID, mediaType string
			ts                         int64
			fromMe                     bool
			deletedInt                 int
		}
		var exportRows []exportRow
		for rows.Next() {
			var r exportRow
			if rows.Scan(&r.text, &r.ts, &r.fromMe, &r.senderJID, &r.mediaType, &r.deletedInt) == nil {
				exportRows = append(exportRows, r)
			}
		}
		rows.Close()

		lastDate := ""
		total := 0
		for _, r := range exportRows {
			text, senderJID, mediaType, ts, fromMe, deletedInt := r.text, r.senderJID, r.mediaType, r.ts, r.fromMe, r.deletedInt

			t := time.Unix(ts, 0)
			text = acc.renderNames(text, nil)

			var content string
			switch {
			case deletedInt == 1:
				content = "This message was deleted"
			case mediaType == "system":
				content = text
			case mediaType != "":
				placeholder := "[media]"
				switch mediaType {
				case "voice":
					placeholder = "[ptt]"
				case "document":
					placeholder = "[file]"
				}
				if strings.TrimSpace(text) != "" {
					content = placeholder + " " + text
				} else {
					content = placeholder
				}
			default:
				content = text
			}

			if strings.TrimSpace(content) == "" {
				continue
			}
			content = strings.ReplaceAll(content, "\r\n", " ")
			content = strings.ReplaceAll(content, "\n", " ")

			if date := t.Format("01/02/06"); date != lastDate {
				if lastDate == "" {
					fmt.Fprintf(&md, "# %s\n\n", date)
				} else {
					fmt.Fprintf(&md, "\n# %s\n\n", date)
				}
				lastDate = date
			}

			sender := "You"
			if !fromMe {
				if senderJID != "" {
					if parsed, perr := types.ParseJID(senderJID); perr == nil {
						sender = acc.resolveDisplayName(parsed)
					} else {
						sender = chatName
					}
				} else {
					sender = chatName
				}
			}

			fmt.Fprintf(&md, "%s, %s — %s\n", sender, t.Format("15:04"), content)
			total++
		}

		if err := os.WriteFile(data.DestPath, []byte(md.String()), 0644); err != nil {
			acc.broadcastEvent("error", map[string]string{"message": "Export failed: " + err.Error()})
			return
		}

		acc.broadcastEvent("chat_exported", map[string]interface{}{
			"jid": data.JID, "path": data.DestPath, "message_count": total, "text_only": true,
		})
	}()
}

func extForFilePath(path string) string {
	for i := len(path) - 1; i >= 0; i-- {
		if path[i] == '.' {
			return path[i:]
		}
		if path[i] == '/' || path[i] == '\\' {
			break
		}
	}
	return ""
}
