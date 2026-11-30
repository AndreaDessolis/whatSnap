package main

import (
	"math"
	"net/url"
	"strconv"
	"strings"

	"go.mau.fi/whatsmeow/proto/waE2E"
	"google.golang.org/protobuf/proto"
)

// Received locations, as WA Web shows them (WAWebParseLocationMessageProto):
// the place name and address over the coordinates, opening Google Maps at
// maps.google.com/maps/search/<name>/@lat,lng,17z, or ?q=lat,lng&z=17 when
// there's no name. Live location can't be followed on a linked device (WA
// Web says to view it on the phone), so it opens where the sharing started.
// Sending locations isn't offered: WA Web only sends a business's address.

const mapsZoom = 17

// locationText is the stored text of a location: "[Location] name, address".
func locationText(loc *waE2E.LocationMessage) string {
	parts := make([]string, 0, 2)
	for _, p := range []string{loc.GetName(), loc.GetAddress()} {
		if p = strings.Join(strings.Fields(p), " "); p != "" {
			parts = append(parts, p)
		}
	}
	if len(parts) == 0 {
		return "[Location]"
	}
	return "[Location] " + strings.Join(parts, ", ")
}

func validCoordinates(lat, lng float64) bool {
	return !math.IsNaN(lat) && !math.IsNaN(lng) && !math.IsInf(lat, 0) && !math.IsInf(lng, 0) &&
		math.Abs(lat) <= 90 && math.Abs(lng) <= 180 && (lat != 0 || lng != 0)
}

// mapsURL is where a location or live location message opens, or "" when it
// isn't one or has no usable coordinates.
func mapsURL(msg *waE2E.Message) string {
	msg = unwrapMessage(msg)
	var lat, lng float64
	var name string
	switch {
	case msg.GetLocationMessage() != nil:
		loc := msg.GetLocationMessage()
		if loc.DegreesLatitude == nil || loc.DegreesLongitude == nil {
			return ""
		}
		lat, lng, name = loc.GetDegreesLatitude(), loc.GetDegreesLongitude(), strings.TrimSpace(loc.GetName())
	case msg.GetLiveLocationMessage() != nil:
		live := msg.GetLiveLocationMessage()
		if live.DegreesLatitude == nil || live.DegreesLongitude == nil {
			return ""
		}
		lat, lng = live.GetDegreesLatitude(), live.GetDegreesLongitude()
	default:
		return ""
	}
	if !validCoordinates(lat, lng) {
		return ""
	}
	at := strconv.FormatFloat(lat, 'f', -1, 64) + "," + strconv.FormatFloat(lng, 'f', -1, 64)
	if name != "" {
		return "https://maps.google.com/maps/search/" + url.PathEscape(name) + "/@" + at + "," + strconv.Itoa(mapsZoom) + "z"
	}
	return "https://maps.google.com/maps?" + url.Values{"q": {at}, "z": {strconv.Itoa(mapsZoom)}}.Encode()
}

// storedLocation fills in a stored location message's maps link, and its
// name and address for rows saved before the text kept them.
func storedLocation(text string, raw []byte) (string, string) {
	if len(raw) == 0 || !(strings.HasPrefix(text, "[Location]") || strings.HasPrefix(text, "[Live Location]")) {
		return text, ""
	}
	var msg waE2E.Message
	if proto.Unmarshal(raw, &msg) != nil {
		return text, ""
	}
	if loc := unwrapMessage(&msg).GetLocationMessage(); loc != nil && text == "[Location]" {
		text = locationText(loc)
	}
	return text, mapsURL(&msg)
}
