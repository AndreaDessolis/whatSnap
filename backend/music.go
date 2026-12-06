package main

import (
	"strings"

	"go.mau.fi/whatsmeow/proto/waE2E"
)

// musicText is a shared song (MusicMessage, WA Web's MUSIC type) as text:
// title and artist, then the lyrics lines it carries. WA Web plays the song
// through Meta's music service, which a linked client can't reach, so only
// the card is shown.
func musicText(music *waE2E.MusicMessage) string {
	song := music.GetEmbeddedMusic()
	text := "[Music]"
	title := strings.TrimSpace(song.GetTitle())
	author := strings.TrimSpace(song.GetAuthor())
	if author == "" {
		author = strings.TrimSpace(song.GetArtistAttribution())
	}
	switch {
	case title != "" && author != "":
		text += " " + title + " - " + author
	case title != "":
		text += " " + title
	case author != "":
		text += " " + author
	}
	var lines []string
	for _, line := range music.GetLyrics().GetLines() {
		if l := strings.TrimSpace(line.GetText()); l != "" {
			lines = append(lines, l)
		}
	}
	if len(lines) > 0 {
		text += "\n" + strings.Join(lines, "\n")
	}
	return text
}
