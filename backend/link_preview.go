package main

import (
	"bytes"
	"context"
	"encoding/json"
	"html"
	"image"
	"io"
	"net"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"time"

	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/proto/waSyncAction"
	"go.mau.fi/whatsmeow/types/events"
	"google.golang.org/protobuf/proto"
)

const (
	linkPreviewTimeout   = 5 * time.Second
	linkPreviewPageBytes = 512 << 10
	linkPreviewImageMax  = 4 << 20
	linkPreviewCacheSize = 32
	linkPreviewsOffKey   = "link_previews_disabled"
)

type linkPreview struct {
	title, description string
	thumbnail          []byte
}

var (
	// Messages sent with their link preview removed, until the send goes
	// through (retries included).
	noLinkPreviewIDs sync.Map
	linkPreviewMu    sync.Mutex
	linkPreviewCache = map[string]*linkPreview{}
	linkPreviewOrder []string
)

func (acc *Account) noteDisableLinkPreviews(v *events.DisableLinkPreviews) {
	acc.db.Exec(`INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, ?)`, linkPreviewsOffKey, boolToInt(v.Disabled))
}

// protectIPKey keeps "Protect IP address in calls" (setting_relayAllCalls,
// WA Web's disallowAllP2p): on means calls only ever go through relays.
const protectIPKey = "protect_ip_in_calls"

func (acc *Account) noteRelayAllCalls(act *waSyncAction.PrivacySettingRelayAllCalls) {
	if act.IsEnabled == nil {
		return
	}
	acc.db.Exec(`INSERT OR REPLACE INTO app_settings (key, value) VALUES (?, ?)`, protectIPKey, boolToInt(act.GetIsEnabled()))
	acc.applyProtectIP(act.GetIsEnabled())
	acc.broadcastEvent("app_prefs", acc.appPrefsPayload())
}

// applyProtectIP tells the call engine, like WA Web's setHideMyIp.
func (acc *Account) applyProtectIP(on bool) {
	if acc.callClient != nil {
		acc.callClient.SetProtectIP(on)
	}
}

func (acc *Account) protectIPInCalls() bool {
	var on int
	acc.db.QueryRow(`SELECT CAST(value AS INTEGER) FROM app_settings WHERE key = ?`, protectIPKey).Scan(&on)
	return on == 1
}

// buildRelayAllCalls is WAWebVoipRelayAllCallsSettingSync.getMutation.
func buildRelayAllCalls(on bool) appstate.PatchInfo {
	return appstate.PatchInfo{
		Type: appstate.WAPatchRegular,
		Mutations: []appstate.MutationInfo{{
			Index:   []string{appstate.IndexSettingRelayAllCalls},
			Version: 1,
			Value: &waSyncAction.SyncActionValue{
				PrivacySettingRelayAllCalls: &waSyncAction.PrivacySettingRelayAllCalls{IsEnabled: proto.Bool(on)},
			},
		}},
	}
}

func (acc *Account) linkPreviewsDisabled() bool {
	var off int
	acc.db.QueryRow(`SELECT CAST(value AS INTEGER) FROM app_settings WHERE key = ?`, linkPreviewsOffKey).Scan(&off)
	return off == 1
}

func firstWebLink(text string) (matched, fetch string) {
	for _, word := range strings.Fields(text) {
		lower := strings.ToLower(word)
		start := strings.Index(lower, "https://")
		if start < 0 {
			start = strings.Index(lower, "http://")
		}
		if start < 0 {
			start = strings.Index(lower, "www.")
		}
		if start < 0 {
			continue
		}
		word = strings.TrimRight(word[start:], ".,;:!?)]}'\"")
		fetch = word
		if strings.HasPrefix(strings.ToLower(word), "www.") {
			fetch = "https://" + word
		}
		if u, err := url.Parse(fetch); err == nil && u.Host != "" && strings.Contains(u.Host, ".") {
			return word, fetch
		}
	}
	return "", ""
}

func (acc *Account) withLinkPreview(msg *waE2E.Message) *waE2E.Message {
	text := msg.GetConversation()
	if text == "" {
		text = msg.GetExtendedTextMessage().GetText()
	}
	matched, fetch := firstWebLink(text)
	if matched == "" || acc.linkPreviewsDisabled() {
		return msg
	}
	preview := fetchLinkPreview(fetch)
	if preview == nil {
		return msg
	}
	if msg.Conversation != nil {
		msg = &waE2E.Message{ExtendedTextMessage: &waE2E.ExtendedTextMessage{Text: proto.String(text)}}
	}
	ext := msg.GetExtendedTextMessage()
	ext.MatchedText = proto.String(matched)
	ext.Title = proto.String(preview.title)
	if preview.description != "" {
		ext.Description = proto.String(preview.description)
	}
	if len(preview.thumbnail) > 0 {
		ext.JPEGThumbnail = preview.thumbnail
	}
	ext.PreviewType = waE2E.ExtendedTextMessage_NONE.Enum()
	return msg
}

func fetchLinkPreview(pageURL string) *linkPreview {
	linkPreviewMu.Lock()
	if cached, ok := linkPreviewCache[pageURL]; ok {
		linkPreviewMu.Unlock()
		return cached
	}
	linkPreviewMu.Unlock()

	ctx, cancel := context.WithTimeout(context.Background(), linkPreviewTimeout)
	defer cancel()
	page, finalURL := httpGetLimited(ctx, pageURL, linkPreviewPageBytes, "text/html")
	var preview *linkPreview
	if page != nil {
		tags := pageMetaTags(page)
		title := firstNonEmpty(tags["og:title"], tags["twitter:title"], tags["<title>"])
		if title != "" {
			preview = &linkPreview{
				title:       clip(title, 200),
				description: clip(firstNonEmpty(tags["og:description"], tags["twitter:description"], tags["description"]), 300),
			}
			if img := firstNonEmpty(tags["og:image"], tags["og:image:url"], tags["twitter:image"]); img != "" {
				if base, err := url.Parse(finalURL); err == nil {
					if ref, err := base.Parse(img); err == nil && (ref.Scheme == "https" || ref.Scheme == "http") {
						if data, _ := httpGetLimited(ctx, ref.String(), linkPreviewImageMax, "image/"); data != nil {
							if decoded, _, err := image.Decode(bytes.NewReader(data)); err == nil {
								preview.thumbnail = jpegThumbnail(decoded)
							}
						}
					}
				}
			}
		}
	}

	linkPreviewMu.Lock()
	defer linkPreviewMu.Unlock()
	if _, ok := linkPreviewCache[pageURL]; !ok {
		linkPreviewCache[pageURL] = preview
		linkPreviewOrder = append(linkPreviewOrder, pageURL)
		if len(linkPreviewOrder) > linkPreviewCacheSize {
			delete(linkPreviewCache, linkPreviewOrder[0])
			linkPreviewOrder = linkPreviewOrder[1:]
		}
	}
	return preview
}

func httpGetLimited(ctx context.Context, rawURL string, limit int64, wantType string) ([]byte, string) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, rawURL, nil)
	if err != nil {
		return nil, ""
	}
	req.Header.Set("User-Agent", "WhatsApp/2.2412.54 W")
	req.Header.Set("Accept-Language", "en")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return nil, ""
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK || !strings.HasPrefix(strings.ToLower(resp.Header.Get("Content-Type")), wantType) {
		return nil, ""
	}
	data, err := io.ReadAll(io.LimitReader(resp.Body, limit))
	if err != nil && len(data) == 0 {
		return nil, ""
	}
	return data, resp.Request.URL.String()
}

func pageMetaTags(page []byte) map[string]string {
	doc := string(page)
	lower := strings.ToLower(doc)
	if end := strings.Index(lower, "</head>"); end > 0 {
		doc, lower = doc[:end], lower[:end]
	}
	tags := map[string]string{}
	for pos := 0; ; {
		i := strings.Index(lower[pos:], "<meta")
		if i < 0 {
			break
		}
		start := pos + i
		end := strings.IndexByte(lower[start:], '>')
		if end < 0 {
			break
		}
		attrs := tagAttributes(doc[start+5 : start+end])
		key := strings.ToLower(firstNonEmpty(attrs["property"], attrs["name"]))
		if key != "" && attrs["content"] != "" {
			if _, seen := tags[key]; !seen {
				tags[key] = strings.TrimSpace(html.UnescapeString(attrs["content"]))
			}
		}
		pos = start + end
	}
	if i := strings.Index(lower, "<title"); i >= 0 {
		if open := strings.IndexByte(lower[i:], '>'); open >= 0 {
			rest := doc[i+open+1:]
			if close := strings.Index(strings.ToLower(rest), "</title>"); close >= 0 {
				tags["<title>"] = strings.Join(strings.Fields(html.UnescapeString(rest[:close])), " ")
			}
		}
	}
	return tags
}

func tagAttributes(s string) map[string]string {
	attrs := map[string]string{}
	for {
		s = strings.TrimLeft(s, " \t\r\n/")
		eq := strings.IndexByte(s, '=')
		if eq <= 0 {
			return attrs
		}
		name := strings.ToLower(strings.TrimSpace(s[:eq]))
		s = strings.TrimLeft(s[eq+1:], " \t\r\n")
		var value string
		if s != "" && (s[0] == '"' || s[0] == '\'') {
			end := strings.IndexByte(s[1:], s[0])
			if end < 0 {
				return attrs
			}
			value, s = s[1:end+1], s[end+2:]
		} else {
			end := strings.IndexAny(s, " \t\r\n")
			if end < 0 {
				end = len(s)
			}
			value, s = s[:end], s[end:]
		}
		if fields := strings.Fields(name); len(fields) > 0 {
			attrs[fields[len(fields)-1]] = value
		}
	}
}

func firstNonEmpty(values ...string) string {
	for _, v := range values {
		if v = strings.TrimSpace(v); v != "" {
			return v
		}
	}
	return ""
}

func clip(s string, n int) string {
	if r := []rune(s); len(r) > n {
		return strings.TrimSpace(string(r[:n-1])) + "…"
	}
	return s
}

// messageLinkPreview is the preview a text message carries for its link, as
// WA Web's card shows it: the title, the description and the link it is for.
// Empty when the message has none.
func messageLinkPreview(msg *waE2E.Message) (title, description, link string) {
	ext := unwrapMessage(msg).GetExtendedTextMessage()
	title = strings.Join(strings.Fields(ext.GetTitle()), " ")
	description = strings.Join(strings.Fields(ext.GetDescription()), " ")
	if title == "" && description == "" {
		return "", "", ""
	}
	return title, description, strings.TrimSpace(ext.GetMatchedText())
}

// storedLinkPreview is messageLinkPreview for a stored row's raw message.
func storedLinkPreview(text string, raw []byte) (title, description, link string) {
	if len(raw) == 0 || !strings.Contains(text, "http") {
		return "", "", ""
	}
	var msg waE2E.Message
	if proto.Unmarshal(raw, &msg) != nil {
		return "", "", ""
	}
	return messageLinkPreview(&msg)
}

// applyLinkPreviewEdit stores the preview a LINK_PREVIEW_ONLY edit brings
// into the stored message, leaving its text, quote and mentions as they were
// and not marking it edited. It returns the preview as messageLinkPreview
// reads it.
func (acc *Account) applyLinkPreviewEdit(id string, newContent *waE2E.Message) (title, description, link string, ok bool) {
	fresh := unwrapMessage(newContent).GetExtendedTextMessage()
	if fresh == nil {
		return "", "", "", false
	}
	var raw []byte
	if acc.db.QueryRow(`SELECT raw FROM messages WHERE id = ?`, id).Scan(&raw) != nil || len(raw) == 0 {
		return "", "", "", false
	}
	orig := &waE2E.Message{}
	if proto.Unmarshal(raw, orig) != nil {
		return "", "", "", false
	}
	inner := unwrapMessage(orig)
	ext := proto.Clone(fresh).(*waE2E.ExtendedTextMessage)
	switch {
	case inner.GetExtendedTextMessage() != nil:
		old := inner.GetExtendedTextMessage()
		ext.Text = old.Text
		ext.ContextInfo = old.ContextInfo
	case inner.Conversation != nil:
		ext.Text = inner.Conversation
		ext.ContextInfo = nil
		inner.Conversation = nil
	default:
		return "", "", "", false
	}
	inner.ExtendedTextMessage = ext
	updated, err := proto.Marshal(orig)
	if err != nil {
		return "", "", "", false
	}
	acc.db.Exec(`UPDATE messages SET raw = ? WHERE id = ?`, updated, id)
	title, description, link = messageLinkPreview(orig)
	return title, description, link, title != "" || description != ""
}

// handleGetLinkPreview fetches the preview of the first link in the message
// box while it is being typed, as WA Web shows it above the composer. The
// answer names the link it is for, so a stale one can be dropped.
func (acc *Account) handleGetLinkPreview(conn net.Conn, raw json.RawMessage) {
	var data struct {
		Text string `json:"text"`
	}
	if json.Unmarshal(raw, &data) != nil {
		return
	}
	matched, fetch := firstWebLink(data.Text)
	if matched == "" || acc.linkPreviewsDisabled() {
		return
	}
	go func() {
		preview := fetchLinkPreview(fetch)
		if preview == nil {
			return
		}
		acc.sendEvent(conn, "compose_link_preview", map[string]interface{}{
			"link": matched, "title": preview.title, "description": preview.description,
		})
	}()
}
