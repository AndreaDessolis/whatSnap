package main

import (
	"bufio"
	"bytes"
	"compress/gzip"
	_ "embed"
	"encoding/json"
	"fmt"
	"log"
	"os"
	"sort"
	"strconv"
	"strings"
	"time"
)

// WA Web's feature flag names, types and defaults (WAWebABPropsConfigs), made
// by tools/abprop_names.py: "code\tname\ttype\tdefault" per line.
//
//go:embed abprop_names.tsv.gz
var abPropNamesGz []byte

type abPropInfo struct {
	name, kind, def string
}

func loadABPropNames() map[int]abPropInfo {
	zr, err := gzip.NewReader(bytes.NewReader(abPropNamesGz))
	if err != nil {
		log.Printf("abprop_names.tsv.gz is unreadable: %v", err)
		return nil
	}
	defer zr.Close()
	names := make(map[int]abPropInfo, 3200)
	sc := bufio.NewScanner(zr)
	for sc.Scan() {
		parts := strings.SplitN(sc.Text(), "\t", 4)
		if len(parts) != 4 {
			continue
		}
		if code, err := strconv.Atoi(parts[0]); err == nil {
			names[code] = abPropInfo{name: parts[1], kind: parts[2], def: parts[3]}
		}
	}
	return names
}

// sameAsDefault compares a server value with WA Web's default the way WA Web
// reads it (WAWebABPropsParseConfigValue): bools by on/off, numbers by value.
func sameAsDefault(info abPropInfo, value string) bool {
	switch info.kind {
	case "bool":
		return abPropOn(value) == abPropOn(info.def)
	case "int", "float":
		a, errA := strconv.ParseFloat(value, 64)
		b, errB := strconv.ParseFloat(info.def, 64)
		if errA == nil && errB == nil {
			return a == b
		}
	}
	return value == info.def
}

func shownFlagValue(info abPropInfo, value string) string {
	if info.kind == "bool" {
		if abPropOn(value) {
			return "on"
		}
		return "off"
	}
	if value == "" {
		return "(empty)"
	}
	return value
}

// handleExportServerFlags writes every feature flag the server sent this
// account to a text file, those that differ from WA Web's defaults first, so
// features turned on early for this account stand out.
func (acc *Account) handleExportServerFlags(raw json.RawMessage) {
	var data struct {
		DestPath string `json:"dest_path"`
	}
	if err := json.Unmarshal(raw, &data); err != nil || data.DestPath == "" {
		return
	}
	props := acc.wa().CachedABProps()
	if len(props) == 0 {
		acc.broadcastEvent("error", map[string]string{"message": "WhatsApp hasn't sent the server flags yet. Try again once you're connected."})
		return
	}
	names := loadABPropNames()
	codes := make([]int, 0, len(props))
	for code := range props {
		codes = append(codes, code)
	}
	sort.Slice(codes, func(i, j int) bool {
		a, b := names[codes[i]].name, names[codes[j]].name
		if a == b {
			return codes[i] < codes[j]
		}
		if a == "" || b == "" {
			return b == ""
		}
		return a < b
	})

	var changed, same, unknown []string
	for _, code := range codes {
		value := props[code]
		info, known := names[code]
		switch {
		case !known:
			unknown = append(unknown, fmt.Sprintf("%d: %s", code, value))
		case sameAsDefault(info, value):
			same = append(same, fmt.Sprintf("%s (%d): %s", info.name, code, shownFlagValue(info, value)))
		default:
			changed = append(changed, fmt.Sprintf("%s (%d): %s. WA Web default: %s", info.name, code, shownFlagValue(info, value), shownFlagValue(info, info.def)))
		}
	}

	var b strings.Builder
	fmt.Fprintf(&b, "WhatsApp server flags, exported %s\n", time.Now().Format("2006-01-02 15:04"))
	fmt.Fprintf(&b, "The server sent %d flags. Names and defaults come from WA Web's own list of %d flags.\n", len(props), len(names))
	section := func(title string, lines []string) {
		fmt.Fprintf(&b, "\n%s (%d)\n\n", title, len(lines))
		for _, line := range lines {
			b.WriteString(line)
			b.WriteString("\n")
		}
	}
	section("Different from WA Web's default", changed)
	section("Not in WA Web's list", unknown)
	section("Same as WA Web's default", same)

	if err := os.WriteFile(data.DestPath, []byte(b.String()), 0o644); err != nil {
		acc.broadcastEvent("error", map[string]string{"message": "Couldn't save the server flags: " + err.Error()})
		return
	}
	acc.broadcastEvent("server_flags_exported", map[string]interface{}{
		"path":    data.DestPath,
		"total":   len(props),
		"changed": len(changed),
		"unknown": len(unknown),
	})
}
