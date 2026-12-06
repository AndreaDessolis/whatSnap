package main

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"log"
	"net"
	"sort"
	"strings"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"google.golang.org/protobuf/proto"
)

const channelPageSize = 50

func isChannelJID(jid string) bool {
	return strings.HasSuffix(jid, "@"+types.NewsletterServer)
}

func (acc *Account) syncFollowedChannels() {
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	channels, err := acc.wa().GetSubscribedNewsletters(ctx)
	if err != nil {
		log.Printf("Couldn't list followed channels: %v", err)
		return
	}
	followed := make([]string, 0, len(channels))
	var writes []func(tx sqlExecer)
	for _, ch := range channels {
		if ch == nil {
			continue
		}
		jid := ch.ID.String()
		followed = append(followed, jid)
		name := ch.ThreadMeta.Name.Text
		role := ""
		muted := false
		if ch.ViewerMeta != nil {
			role = string(ch.ViewerMeta.Role)
			muted = ch.ViewerMeta.IsMuted()
		}
		writes = append(writes, func(tx sqlExecer) {
			tx.Exec(`INSERT INTO chats (jid, name, timestamp, is_channel, channel_role, muted) VALUES (?, ?, 0, 1, ?, ?)
				ON CONFLICT(jid) DO UPDATE SET
					name = COALESCE(NULLIF(excluded.name, ''), chats.name),
					is_channel = 1,
					channel_role = excluded.channel_role,
					muted = excluded.muted`,
				jid, name, role, boolToInt(muted))
		})
	}
	acc.writeBatch(writes)
	acc.markChannelsFollowed(followed)
	acc.broadcastChats()
}

func (acc *Account) markChannelsFollowed(followed []string) {
	keep := make(map[string]bool, len(followed))
	for _, jid := range followed {
		keep[jid] = true
	}
	rows, err := acc.db.Query(`SELECT jid FROM chats WHERE COALESCE(is_channel, 0) = 1`)
	if err != nil {
		return
	}
	var gone []string
	for rows.Next() {
		var jid string
		if rows.Scan(&jid) == nil && !keep[jid] {
			gone = append(gone, jid)
		}
	}
	rows.Close()
	for _, jid := range gone {
		acc.purgeMessages("jid = ?", jid)
		acc.db.Exec(`DELETE FROM chats WHERE jid = ?`, jid)
	}
}

// channelRole is our role in a channel ("owner", "admin", "subscriber",
// "guest"), or "" if we don't follow it.
func (acc *Account) channelRole(jid string) string {
	var role string
	acc.db.QueryRow(`SELECT COALESCE(channel_role, '') FROM chats WHERE jid = ?`, jid).Scan(&role)
	return strings.ToLower(role)
}

func (acc *Account) canPostInChannel(jid string) bool {
	role := acc.channelRole(jid)
	return role == "owner" || role == "admin"
}

func channelPostID(jid string, msg *types.NewsletterMessage) string {
	if msg.MessageID != "" {
		return msg.MessageID
	}
	return fmt.Sprintf("nl_%s_%d", strings.TrimSuffix(jid, "@"+types.NewsletterServer), msg.MessageServerID)
}

func formatChannelStats(views int, reactions map[string]int) string {
	var parts []string
	switch {
	case views == 1:
		parts = append(parts, "1 view")
	case views > 1:
		parts = append(parts, groupThousands(views)+" views")
	}
	type count struct {
		emoji string
		n     int
	}
	var counts []count
	for emoji, n := range reactions {
		if n > 0 {
			counts = append(counts, count{emoji, n})
		}
	}
	sort.Slice(counts, func(i, j int) bool {
		if counts[i].n != counts[j].n {
			return counts[i].n > counts[j].n
		}
		return counts[i].emoji < counts[j].emoji
	})
	for _, c := range counts {
		parts = append(parts, fmt.Sprintf("%s %s", c.emoji, groupThousands(c.n)))
	}
	return strings.Join(parts, ", ")
}

func channelStatsFromColumns(views int, reactionsJSON string, pinned bool) string {
	var reactions map[string]int
	if reactionsJSON != "" {
		json.Unmarshal([]byte(reactionsJSON), &reactions)
	}
	stats := formatChannelStats(views, reactions)
	if pinned {
		if stats == "" {
			return "Pinned"
		}
		return "Pinned, " + stats
	}
	return stats
}

func groupThousands(n int) string {
	s := fmt.Sprint(n)
	for i := len(s) - 3; i > 0; i -= 3 {
		s = s[:i] + "," + s[i:]
	}
	return s
}

func storeChannelCounts(ex sqlExecer, jid string, msg *types.NewsletterMessage) {
	reactions, _ := json.Marshal(msg.ReactionCounts)
	ex.Exec(`UPDATE messages SET channel_views = CASE WHEN ? > 0 THEN ? ELSE channel_views END,
			channel_reactions = CASE WHEN ? != 'null' THEN ? ELSE channel_reactions END
		WHERE jid = ? AND server_id = ?`,
		msg.ViewsCount, msg.ViewsCount, string(reactions), string(reactions), jid, msg.MessageServerID)
	if msg.PollVotes != nil {
		ex.Exec(`UPDATE messages SET channel_poll_votes = ? WHERE jid = ? AND server_id = ?`,
			channelPollVotesJSON(msg.PollVotes), jid, msg.MessageServerID)
	}
}

func channelPollVotesJSON(votes map[[32]byte]int) string {
	byHash := make(map[string]int, len(votes))
	for hash, n := range votes {
		byHash[hex.EncodeToString(hash[:])] = n
	}
	out, _ := json.Marshal(byHash)
	return string(out)
}

func (acc *Account) storeChannelPins(jid string, pins []types.NewsletterPinnedMessage) {
	ids := make([]any, 0, len(pins))
	marks := make([]string, 0, len(pins))
	for _, pin := range pins {
		if expiry := pin.Expiry(); !expiry.IsZero() && expiry.Before(time.Now()) {
			continue
		}
		ids = append(ids, pin.MessageID())
		marks = append(marks, "?")
	}
	if len(ids) == 0 {
		acc.db.Exec(`UPDATE messages SET channel_pinned = 0 WHERE jid = ? AND channel_pinned = 1`, jid)
		return
	}
	acc.db.Exec(`UPDATE messages SET channel_pinned = CASE WHEN CAST(server_id AS TEXT) IN (`+strings.Join(marks, ",")+`) THEN 1 ELSE 0 END
		WHERE jid = ? AND server_id > 0`, append(ids, jid)...)
}

const channelRefreshMinGap = 5 * time.Minute

func (acc *Account) forgetChannelRefreshes() {
	acc.channelFetchMu.Lock()
	clear(acc.channelFreshUntil)
	acc.channelFetchMu.Unlock()
}

func (acc *Account) refreshChannel(jid string) {
	acc.channelFetchMu.Lock()
	if acc.channelFetchRunning[jid] || time.Now().Before(acc.channelFreshUntil[jid]) {
		acc.channelFetchMu.Unlock()
		return
	}
	acc.channelFetchRunning[jid] = true
	acc.channelFetchMu.Unlock()
	defer func() {
		acc.channelFetchMu.Lock()
		delete(acc.channelFetchRunning, jid)
		acc.channelFetchMu.Unlock()
	}()

	parsed, err := types.ParseJID(jid)
	if err != nil {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	posts, err := acc.wa().GetNewsletterMessages(ctx, parsed, &whatsmeow.GetNewsletterMessagesParams{Count: channelPageSize})
	if err != nil {
		log.Printf("Couldn't fetch posts for channel %s: %v", jid, err)
		acc.broadcastEvent("error", map[string]string{"message": "Couldn't load this channel's posts: " + err.Error()})
		return
	}
	fresh := channelRefreshMinGap
	if dur, err := acc.wa().NewsletterSubscribeLiveUpdates(ctx, parsed); err != nil {
		log.Printf("Couldn't subscribe to live updates for channel %s: %v", jid, err)
	} else if dur > fresh {
		fresh = dur
	}
	acc.channelFetchMu.Lock()
	acc.channelFreshUntil[jid] = time.Now().Add(fresh)
	acc.channelFetchMu.Unlock()

	changed, newest, serverIDs := acc.storeChannelPosts(jid, posts)
	changed += acc.fillChannelGaps(ctx, parsed, jid, 0, channelGapRows)
	acc.syncOwnChannelAddOns(ctx, parsed, jid)
	if newest > 0 {
		acc.db.Exec(`UPDATE chats SET timestamp = MAX(timestamp, ?) WHERE jid = ?`, newest, jid)
		acc.UpdateChatSnippet(jid)
	}
	if len(serverIDs) > 0 {
		if err := acc.wa().NewsletterMarkViewed(ctx, parsed, serverIDs); err != nil {
			log.Printf("Couldn't mark channel %s posts viewed: %v", jid, err)
		}
	}
	acc.refreshChannelPins(ctx, parsed)
	acc.broadcastChats()
	acc.broadcastEvent("channel_messages_updated", map[string]interface{}{"jid": jid, "newPosts": changed})
}

func (acc *Account) storeChannelPosts(jid string, posts []*types.NewsletterMessage) (changed int, newest int64, serverIDs []types.MessageServerID) {
	var writes []func(tx sqlExecer)
	for _, post := range posts {
		if post == nil {
			continue
		}
		serverIDs = append(serverIDs, post.MessageServerID)
		id := channelPostID(jid, post)
		ts := post.Timestamp.Unix()
		newest = max(newest, ts)
		var exists, deleted int
		var storedText string
		acc.db.QueryRow(`SELECT COUNT(*), COALESCE(MAX(is_deleted), 0), COALESCE(MAX(text), '') FROM messages WHERE id = ?`, id).Scan(&exists, &deleted, &storedText)
		if exists > 0 && deleted == 0 {
			switch {
			case post.Edit == types.EditAttributeAdminRevoke:
				changed++
				acc.markMessageDeleted(id, jid)
			case post.Edit == types.EditAttributeAdminEdit && post.Message != nil:
				if text := acc.extractText(post.Message); text != storedText {
					changed++
					acc.markMessageEdited(id, jid, post.Message, text, ts)
				}
			}
		}
		if exists > 0 && post.IsSender {
			acc.db.Exec(`UPDATE messages SET from_me = 1 WHERE id = ? AND from_me = 0`, id)
		}
		if exists > 0 {
			acc.db.Exec(`UPDATE messages SET server_id = ? WHERE id = ? AND COALESCE(server_id, 0) = 0`, post.MessageServerID, id)
		}
		if exists == 0 && post.Message != nil {
			changed++
			text := acc.extractText(post.Message)
			mediaType, mimetype, filename, size := mediaInfoFromMessage(post.Message)
			raw, _ := proto.Marshal(post.Message)
			sm := StoredMessage{
				ID: id, JID: jid, SenderJID: jid, FromMe: post.IsSender, Text: text, Timestamp: ts, Raw: raw, Status: "read",
				MediaType: mediaType, MediaMimetype: mimetype, MediaFilename: filename, MediaSize: size,
				ServerID: int64(post.MessageServerID),
			}
			if err := acc.saveMessage(sm); err != nil {
				log.Printf("Couldn't store channel post %s: %v", id, err)
				continue
			}
		}
		writes = append(writes, func(tx sqlExecer) { storeChannelCounts(tx, jid, post) })
	}
	acc.writeBatch(writes)
	return changed, newest, serverIDs
}

// syncOwnChannelAddOns takes our own poll votes and reactions on a channel's
// recent posts from the server, as WhatsApp Web does when a channel opens.
// Poll counts are totals across every follower and can't say what we picked,
// so without this a vote cast on the phone never showed as ours, and voting
// again here counted it twice. Only posts we have something on come back, so
// a missing post says nothing and nothing is cleared.
func (acc *Account) syncOwnChannelAddOns(ctx context.Context, parsed types.JID, jid string) {
	addOns, err := acc.wa().GetNewsletterMyAddOns(ctx, parsed, channelMyAddOnsLimit)
	if err != nil {
		log.Printf("Couldn't fetch our own votes and reactions for channel %s: %v", jid, err)
		return
	}
	me := acc.ownVoterKey()
	var writes []func(tx sqlExecer)
	for _, addOn := range addOns {
		var id string
		acc.db.QueryRow(`SELECT id FROM messages WHERE jid = ? AND server_id = ?`, jid, addOn.MessageServerID).Scan(&id)
		if id == "" {
			continue
		}
		if vote := addOn.PollVote; vote != nil {
			selected := make([][]byte, len(vote.OptionHashes))
			for i := range vote.OptionHashes {
				selected[i] = vote.OptionHashes[i][:]
			}
			ts := vote.Timestamp.Unix()
			writes = append(writes, func(tx sqlExecer) { storePollVote(tx, id, me, selected, ts) })
		}
		if reaction := addOn.Reaction; reaction != nil && reaction.Code != "" {
			acc.upsertReaction(id, jid, "me", reaction.Code, reaction.Timestamp.Unix())
		}
	}
	acc.writeBatch(writes)
}

func (acc *Account) noteChannelPostSent(jid types.JID, id string, resp whatsmeow.SendResponse) {
	if jid.Server == types.NewsletterServer && resp.ServerID != 0 {
		acc.db.Exec(`UPDATE messages SET server_id = ? WHERE id = ?`, resp.ServerID, id)
	}
}

// channelMyAddOnsLimit is how many of our own reactions and votes are asked
// for, the 5000 WA Web asks for, so ones on older posts come back too.
const channelMyAddOnsLimit = 5000

// channelGapRows is how many stored posts a gap check looks through, and
// channelGapFetchesMax how many requests one check may send (each for up to
// channelMaxBatch posts, the server's limit, AB prop 5494).
const (
	channelGapRows       = 500
	channelGapFetchesMax = 5
	channelMaxBatch      = 100
)

// fillChannelGaps fetches posts missing between stored ones, as WA Web's
// fillMsgHistoryGaps does. A channel's server IDs run one after another, so
// a jump between two stored posts means the ones in between were never
// fetched: more came in while the channel was closed than one refresh gets.
// It looks at the rows stored posts at or below belowID (0: the newest),
// fills from the newer end down, since that's the way the reader pages, and
// returns how many posts it stored. IDs it asked about that came back empty
// (removed posts) aren't asked about again.
func (acc *Account) fillChannelGaps(ctx context.Context, parsed types.JID, jid string, belowID int64, rows int) int {
	ids := make([]int64, 0, rows)
	dbRows, err := acc.db.Query(`SELECT server_id FROM messages WHERE jid = ? AND server_id > 0 AND (? = 0 OR server_id <= ?)
		ORDER BY server_id DESC LIMIT ?`, jid, belowID, belowID, rows)
	if err != nil {
		return 0
	}
	for dbRows.Next() {
		var id int64
		if dbRows.Scan(&id) == nil {
			ids = append(ids, id)
		}
	}
	dbRows.Close()
	acc.channelFetchMu.Lock()
	checked := acc.channelGapChecked[jid]
	if checked == nil {
		checked = map[int64]bool{}
		acc.channelGapChecked[jid] = checked
	}
	acc.channelFetchMu.Unlock()
	isChecked := func(id int64) bool {
		acc.channelFetchMu.Lock()
		defer acc.channelFetchMu.Unlock()
		return checked[id]
	}
	stored, fetches := 0, 0
	for i := 1; i < len(ids) && fetches < channelGapFetchesMax; i++ {
		newer, older := ids[i-1], ids[i]
		end := newer - 1
		for end > older && fetches < channelGapFetchesMax {
			if isChecked(end) {
				end--
				continue
			}
			start := max(older+1, end-channelMaxBatch+1)
			posts, err := acc.wa().GetNewsletterMessages(ctx, parsed, &whatsmeow.GetNewsletterMessagesParams{
				Count: int(end - start + 1),
				After: types.MessageServerID(start - 1),
			})
			fetches++
			if err != nil {
				log.Printf("Couldn't fill the gap in channel %s after %d: %v", jid, start-1, err)
				return stored
			}
			changed, _, _ := acc.storeChannelPosts(jid, posts)
			stored += changed
			log.Printf("Filled channel %s from %d to %d: %d posts (%d new)", jid, start, end, len(posts), changed)
			acc.channelFetchMu.Lock()
			for id := start; id <= end; id++ {
				checked[id] = true
			}
			acc.channelFetchMu.Unlock()
			end = start - 1
		}
	}
	return stored
}

// fillChannelGapsBelow fills gaps in the page of a channel the app is about to
// read older than the post with this ID, so paging back doesn't skip posts.
func (acc *Account) fillChannelGapsBelow(jid, id string, limit int) {
	parsed, err := types.ParseJID(jid)
	if err != nil || acc.wa() == nil || !acc.wa().IsConnected() {
		return
	}
	var below int64
	acc.db.QueryRow(`SELECT COALESCE(server_id, 0) FROM messages WHERE id = ?`, id).Scan(&below)
	if below <= 0 {
		return
	}
	if limit <= 0 || limit > channelGapRows {
		limit = channelGapRows
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	if acc.fillChannelGaps(ctx, parsed, jid, below, limit+1) > 0 {
		acc.syncOwnChannelAddOns(ctx, parsed, jid)
	}
}

// channelOlderPagesMax is how many pages back one request for older posts may
// walk past posts already stored before giving up for now.
const channelOlderPagesMax = 4

func (acc *Account) loadOlderChannelPosts(jid string) {
	parsed, err := types.ParseJID(jid)
	if err != nil {
		return
	}
	var before int64
	acc.db.QueryRow(`SELECT COALESCE(MIN(server_id), 0) FROM messages WHERE jid = ? AND server_id > 0`, jid).Scan(&before)
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	// Like WA Web, a page shorter than asked for means the channel's first
	// post has been reached. A page holding only posts already stored (ones
	// that came in live, say) says nothing about what's older, so step on
	// past it instead of stopping there.
	for range channelOlderPagesMax {
		params := &whatsmeow.GetNewsletterMessagesParams{Count: channelPageSize}
		if before > 0 {
			params.Before = types.MessageServerID(before)
		}
		posts, err := acc.wa().GetNewsletterMessages(ctx, parsed, params)
		if err != nil {
			log.Printf("Couldn't fetch older posts for channel %s: %v", jid, err)
			acc.broadcastEvent("no_more_history", map[string]string{"jid": jid})
			return
		}
		changed, _, _ := acc.storeChannelPosts(jid, posts)
		log.Printf("Fetched %d older posts for channel %s before %d (%d new)", len(posts), jid, before, changed)
		if changed > 0 {
			acc.syncOwnChannelAddOns(ctx, parsed, jid)
			acc.broadcastEvent("history_chats_synced", map[string]interface{}{"jids": []string{jid}, "onDemand": true})
			return
		}
		if len(posts) < channelPageSize {
			acc.broadcastEvent("history_start_reached", map[string]string{"jid": jid})
			return
		}
		oldest := before
		for _, post := range posts {
			if id := int64(post.MessageServerID); id > 0 && (oldest == 0 || id < oldest) {
				oldest = id
			}
		}
		if oldest == before {
			break
		}
		before = oldest
	}
	acc.broadcastEvent("no_more_history", map[string]string{"jid": jid})
}

func (acc *Account) handleChannelDirectory(conn net.Conn, raw json.RawMessage) {
	var data struct {
		Query    string `json:"query"`
		View     string `json:"view"`
		Cursor   string `json:"cursor"`
		Country  string `json:"country"`
		Category string `json:"category"`
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
		defer cancel()
		const pageSize = 50
		var page *whatsmeow.NewsletterDirectoryPage
		var err error
		query := strings.TrimSpace(data.Query)
		country := strings.ToUpper(strings.TrimSpace(data.Country))
		if country == "" {
			country = acc.ownCountryCode()
		}
		log.Printf("Channel directory: query=%q country=%s category=%q next page=%v", query, country, data.Category, data.Cursor != "")
		switch {
		case query != "":
			page, err = acc.wa().SearchNewsletterDirectory(ctx, query, data.Cursor, pageSize)
		case data.Category != "":
			page, err = acc.wa().GetNewsletterDirectoryInCategories(ctx, whatsmeow.NewsletterDirectoryFeatured,
				nonEmpty(country), []string{strings.ToUpper(data.Category)}, data.Cursor, pageSize)
		default:
			page, err = acc.browseChannelDirectory(ctx, country, data.Cursor, pageSize)
		}
		if err != nil {
			acc.sendEvent(conn, "error", map[string]string{"message": "Couldn't load channels: " + err.Error()})
			return
		}
		channels := make([]map[string]interface{}, 0, len(page.Channels))
		for _, ch := range page.Channels {
			role := acc.channelRole(ch.ID.String())
			channels = append(channels, map[string]interface{}{
				"jid":         ch.ID.String(),
				"name":        ch.Name,
				"description": ch.Description,
				"followers":   ch.Subscribers,
				"verified":    ch.Verified,
				"following":   role != "" && role != "guest",
				"code":        ch.InviteCode,
			})
		}
		acc.sendEvent(conn, "channel_directory", map[string]interface{}{
			"query":      query,
			"country":    country,
			"category":   data.Category,
			"view":       data.View,
			"append":     data.Cursor != "",
			"nextCursor": page.NextCursor,
			"channels":   channels,
		})
	}()
}

func (acc *Account) handleChannelReaction(data ReactMessageData) {
	var serverID int64
	acc.db.QueryRow(`SELECT COALESCE(server_id, 0) FROM messages WHERE id = ?`, data.MessageID).Scan(&serverID)
	if serverID == 0 {
		acc.broadcastEvent("error", map[string]string{"message": "Can't react to this post: it hasn't finished loading from the channel."})
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil {
		return
	}
	if err := acc.wa().NewsletterSendReaction(context.Background(), jid, types.MessageServerID(serverID), data.Emoji, ""); err != nil {
		acc.broadcastEvent("error", map[string]string{"message": "Couldn't react: " + err.Error()})
		return
	}
	acc.upsertReaction(data.MessageID, data.JID, "me", data.Emoji, time.Now().Unix())
	acc.broadcastEvent("message_reaction", map[string]interface{}{
		"jid": data.JID, "message_id": data.MessageID, "reactor": "me", "reactor_name": "You", "emoji": data.Emoji,
	})
}

func (acc *Account) handleChannelMute(jidStr string, muted bool) {
	jid, err := types.ParseJID(jidStr)
	if err != nil {
		return
	}
	if err := acc.wa().NewsletterToggleMute(context.Background(), jid, muted); err != nil {
		acc.broadcastEvent("error", map[string]string{"message": "Couldn't change this channel's mute setting: " + err.Error()})
		acc.broadcastChats()
		return
	}
	acc.db.Exec(`UPDATE chats SET muted = ? WHERE jid = ?`, boolToInt(muted), jidStr)
	acc.broadcastChats()
}

func (acc *Account) channelInfoPayload(meta *types.NewsletterMetadata, code string) map[string]interface{} {
	role, muted := "", false
	if meta.ViewerMeta != nil {
		role = strings.ToLower(string(meta.ViewerMeta.Role))
		muted = meta.ViewerMeta.IsMuted()
	}
	following := role == "subscriber" || role == "admin" || role == "owner"
	if !following {
		r := acc.channelRole(meta.ID.String())
		following = r != "" && r != "guest"
		if following {
			role = r
		}
	}
	link := ""
	if meta.ThreadMeta.InviteCode != "" {
		link = whatsmeow.NewsletterLinkPrefix + meta.ThreadMeta.InviteCode
	}
	return map[string]interface{}{
		"jid":         meta.ID.String(),
		"code":        code,
		"name":        meta.ThreadMeta.Name.Text,
		"description": meta.ThreadMeta.Description.Text,
		"followers":   meta.ThreadMeta.SubscriberCount,
		"verified":    meta.ThreadMeta.VerificationState == types.NewsletterVerificationStateVerified,
		"role":        role,
		"following":   following,
		"muted":       muted,
		"link":        link,
		"state":       string(meta.State.Type),
	}
}

func (acc *Account) handleGetChannelInfo(conn net.Conn, raw json.RawMessage) {
	var data struct {
		JID  string `json:"jid"`
		Code string `json:"code"`
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	go func() {
		ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
		defer cancel()
		var meta *types.NewsletterMetadata
		var err error
		if data.Code != "" {
			meta, err = acc.wa().GetNewsletterInfoWithInvite(ctx, data.Code)
		} else if jid, perr := types.ParseJID(data.JID); perr == nil {
			meta, err = acc.wa().GetNewsletterInfo(ctx, jid)
		} else {
			return
		}
		if err != nil || meta == nil {
			msg := "Couldn't find this channel."
			if err != nil {
				msg = "Couldn't load this channel: " + err.Error()
			}
			acc.sendEvent(conn, "error", map[string]string{"message": msg})
			return
		}
		acc.sendEvent(conn, "channel_info", acc.channelInfoPayload(meta, data.Code))
	}()
}

func (acc *Account) handleFollowChannel(raw json.RawMessage, follow bool) {
	var data JIDData
	if err := json.Unmarshal(raw, &data); err != nil {
		return
	}
	jid, err := types.ParseJID(data.JID)
	if err != nil {
		return
	}
	go func() {
		if follow {
			err = acc.wa().FollowNewsletter(context.Background(), jid)
		} else {
			err = acc.wa().UnfollowNewsletter(context.Background(), jid)
		}
		if err != nil {
			verb := "follow"
			if !follow {
				verb = "unfollow"
			}
			acc.broadcastEvent("error", map[string]string{"message": fmt.Sprintf("Couldn't %s this channel: %v", verb, err)})
			return
		}
		if !follow {
			acc.purgeMessages("jid = ?", data.JID)
			acc.db.Exec(`DELETE FROM chats WHERE jid = ?`, data.JID)
		}
		acc.syncFollowedChannels()
		acc.broadcastEvent("channel_follow_changed", map[string]interface{}{"jid": data.JID, "following": follow})
	}()
}

func (acc *Account) handleChannelEvent(evt any) {
	switch v := evt.(type) {
	case *events.NewsletterJoin, *events.NewsletterLeave:
		go acc.syncFollowedChannels()
	case *events.NewsletterMuteChange:
		muted := v.Mute == types.NewsletterMuteOn
		acc.db.Exec(`UPDATE chats SET muted = ? WHERE jid = ?`, boolToInt(muted), v.ID.String())
		acc.broadcastChats()
	case *events.NewsletterLiveUpdate:
		jid := v.JID.String()
		var writes []func(tx sqlExecer)
		for _, post := range v.Messages {
			if post != nil {
				writes = append(writes, func(tx sqlExecer) { storeChannelCounts(tx, jid, post) })
			}
		}
		acc.writeBatch(writes)
		acc.broadcastChannelStats(jid, v.Messages)
	}
}

// broadcastChannelStats sends the changed view and reaction counts (and poll
// results) of loaded posts for the app to change in place. Reloading the
// chat for them, as before, swapped the list for the newest page and lost
// older posts the reader had scrolled back to.
func (acc *Account) broadcastChannelStats(jid string, posts []*types.NewsletterMessage) {
	stats := make([]map[string]string, 0, len(posts))
	var polls []string
	for _, post := range posts {
		if post == nil {
			continue
		}
		var id, reactions string
		var views int
		var pinned bool
		if acc.db.QueryRow(`SELECT id, COALESCE(channel_views, 0), COALESCE(channel_reactions, ''), COALESCE(channel_pinned, 0)
			FROM messages WHERE jid = ? AND server_id = ?`, jid, post.MessageServerID).Scan(&id, &views, &reactions, &pinned) != nil {
			continue
		}
		stats = append(stats, map[string]string{"id": id, "stats": channelStatsFromColumns(views, reactions, pinned)})
		if post.PollVotes != nil {
			polls = append(polls, id)
		}
	}
	if len(stats) > 0 {
		acc.broadcastEvent("channel_stats_updated", map[string]interface{}{"jid": jid, "posts": stats})
	}
	for _, id := range polls {
		acc.broadcastPollResults(jid, id)
	}
}

func (acc *Account) isFollowedChannelPost(jid string) bool {
	if !isChannelJID(jid) {
		return false
	}
	var n int
	acc.db.QueryRow(`SELECT COUNT(*) FROM chats WHERE jid = ? AND COALESCE(is_channel, 0) = 1`, jid).Scan(&n)
	return n > 0
}

func (acc *Account) ownCountryCode() string {
	if acc.wa() == nil || acc.wa().Store == nil || acc.wa().Store.ID == nil {
		return ""
	}
	return regionForPhone("+" + acc.wa().Store.ID.User)
}

func regionForPhone(number string) string {
	digits := strings.TrimPrefix(number, "+")
	for n := min(len(digits), 6); n > 0; n-- {
		if region, ok := numberPrefixRegions[digits[:n]]; ok {
			return region
		}
	}
	for n := min(len(digits), 3); n > 0; n-- {
		if region, ok := callingCodeRegions[digits[:n]]; ok {
			return region
		}
	}
	return ""
}

func nonEmpty(s string) []string {
	if s == "" {
		return nil
	}
	return []string{s}
}

func (acc *Account) browseChannelDirectory(ctx context.Context, country, cursor string, limit int) (*whatsmeow.NewsletterDirectoryPage, error) {
	countries := nonEmpty(country)
	page, err := acc.wa().GetNewsletterDirectory(ctx, whatsmeow.NewsletterDirectoryRecommended, countries, cursor, limit)
	if err == nil {
		return page, nil
	}
	log.Printf("Channel directory list failed (countries %v): %v; trying recommended channels", countries, err)
	if cursor != "" {
		return nil, err
	}
	page, fallbackErr := acc.wa().GetRecommendedNewsletters(ctx, countries, limit)
	if fallbackErr != nil {
		log.Printf("Recommended channels failed too: %v", fallbackErr)
		return nil, err
	}
	return page, nil
}
