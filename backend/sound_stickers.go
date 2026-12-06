package main

import (
	"context"
	"encoding/json"
	"log"
	"net"
	"os"
	"path/filepath"
	"time"
)

// soundStickerMark follows "[Sticker]" in a sound sticker's text; the app
// reads it as "Sound sticker".
const soundStickerMark = "(sound)"

// soundStickerLoops is how many times WA Web plays a sound sticker's audio
// (sound_stickers_audio_loop_count).
func (acc *Account) soundStickerLoops() int {
	loops := acc.serverFlagInt(flagSoundStickerLoops, 3)
	if loops < 1 {
		loops = 1
	}
	return loops
}

// handlePlaySoundSticker downloads a sound sticker's audio (kept next to its
// picture) and hands the file to the app to play, as WA Web does when the
// sticker is opened.
func (acc *Account) handlePlaySoundSticker(conn net.Conn, raw json.RawMessage) {
	var data struct {
		MessageID string `json:"message_id"`
	}
	if json.Unmarshal(raw, &data) != nil || data.MessageID == "" {
		return
	}
	fail := func(msg string) { acc.sendEvent(conn, "error", map[string]string{"message": msg}) }
	if !acc.serverFlagOn(flagSoundStickers) || !acc.serverFlagOn(flagSoundStickerPlayback) {
		fail("Sound stickers can't be played on this account yet.")
		return
	}
	audio := acc.storedSticker(data.MessageID).GetAudioMessage()
	if audio == nil {
		fail("This sticker has no sound.")
		return
	}
	path := filepath.Join(acc.mediaDir(), sanitizeFilenameComponent(data.MessageID)+".sound"+extForMime(audio.GetMimetype()))
	go func() {
		if _, err := os.Stat(path); err != nil {
			ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
			defer cancel()
			if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
				fail("Couldn't play the sticker's sound.")
				return
			}
			f, err := os.CreateTemp(filepath.Dir(path), filepath.Base(path)+".*.part")
			if err != nil {
				fail("Couldn't play the sticker's sound.")
				return
			}
			part := f.Name()
			err = acc.wa().DownloadToFile(ctx, audio, f)
			f.Close()
			if err == nil {
				err = os.Rename(part, path)
			}
			if err != nil {
				os.Remove(part)
				log.Printf("Sound sticker %s download failed: %v", data.MessageID, err)
				fail("Couldn't download the sticker's sound.")
				return
			}
		}
		acc.sendEvent(conn, "sound_sticker", map[string]any{
			"message_id": data.MessageID,
			"path":       path,
			"loops":      acc.soundStickerLoops(),
		})
	}()
}
