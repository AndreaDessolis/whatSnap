package main

import (
	"testing"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"google.golang.org/protobuf/proto"
)

func TestLocationsReadAndOpenLikeWAWeb(t *testing.T) {
	named := &waE2E.Message{LocationMessage: &waE2E.LocationMessage{
		DegreesLatitude: proto.Float64(28.6129), DegreesLongitude: proto.Float64(77.2295),
		Name: proto.String("India  Gate"), Address: proto.String("Kartavya Path,\nNew Delhi"),
	}}
	if got := locationText(named.GetLocationMessage()); got != "[Location] India Gate, Kartavya Path, New Delhi" {
		t.Errorf("text: %q", got)
	}
	if got := mapsURL(named); got != "https://maps.google.com/maps/search/India%20%20Gate/@28.6129,77.2295,17z" {
		t.Errorf("named url: %q", got)
	}
	bare := &waE2E.Message{LocationMessage: &waE2E.LocationMessage{
		DegreesLatitude: proto.Float64(-33.8688), DegreesLongitude: proto.Float64(151.2093),
	}}
	if got := locationText(bare.GetLocationMessage()); got != "[Location]" {
		t.Errorf("bare text: %q", got)
	}
	if got := mapsURL(bare); got != "https://maps.google.com/maps?q=-33.8688%2C151.2093&z=17" {
		t.Errorf("bare url: %q", got)
	}
	live := &waE2E.Message{LiveLocationMessage: &waE2E.LiveLocationMessage{
		DegreesLatitude: proto.Float64(1.5), DegreesLongitude: proto.Float64(2.5),
	}}
	if got := mapsURL(live); got != "https://maps.google.com/maps?q=1.5%2C2.5&z=17" {
		t.Errorf("live url: %q", got)
	}
	if mapsURL(&waE2E.Message{LocationMessage: &waE2E.LocationMessage{}}) != "" {
		t.Error("no coordinates should give no link")
	}
	raw, _ := proto.Marshal(named)
	if text, link := storedLocation("[Location]", raw); text != "[Location] India Gate, Kartavya Path, New Delhi" || link == "" {
		t.Errorf("stored: %q %q", text, link)
	}
}
