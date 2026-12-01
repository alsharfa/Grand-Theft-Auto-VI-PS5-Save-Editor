// Package storyslot identifies decoded save slots in both editor and donor inputs.
package storyslot

import (
	"archive/zip"
	"io"
	"path"
	"regexp"
	"strings"
)

const Manual = "Manual save"
const Auto = "Autosave"
const Standalone = "Story file"

var slotPattern = regexp.MustCompile(`^(sarc[0-9]{4}|memory)(?:(?:_bank_edited|_edited)|(?: *\([0-9]+\)))*(\.dat)?$`)

// Name returns the editor slot for a conventional manual save or autosave filename.
func Name(p string) string {
	name := strings.ToLower(path.Base(strings.ReplaceAll(p, "\\", "/")))
	m := slotPattern.FindStringSubmatch(name)
	if m == nil {
		return ""
	}
	if strings.HasPrefix(m[1], "sarc") && m[2] == "" {
		if m[1] == "sarc0000" {
			return Manual
		}
		return Manual + " (" + strings.ToUpper(m[1]) + ")"
	}
	if m[1] == "memory" && m[2] == ".dat" {
		return Auto
	}
	return ""
}

// Archive also recognizes renamed JSAV files by their signature and archive path.
// Callers retain their individual size limits when looking at nonstandard names.
func Archive(f *zip.File, maxStoryBytes uint64) string {
	if f.FileInfo().IsDir() {
		return ""
	}
	if id := Name(f.Name); id != "" {
		return id
	}
	name := strings.ReplaceAll(f.Name, "\\", "/")
	switch strings.ToLower(path.Ext(name)) {
	case "", ".jsav", ".dat":
	default:
		return ""
	}
	if f.UncompressedSize64 < 16 || f.UncompressedSize64 > maxStoryBytes {
		return ""
	}
	r, err := f.Open()
	if err != nil {
		return ""
	}
	defer r.Close()
	var magic [4]byte
	if _, err := io.ReadFull(r, magic[:]); err != nil || string(magic[:]) != "JSAV" {
		return ""
	}
	return Standalone + " (" + name + ")"
}
