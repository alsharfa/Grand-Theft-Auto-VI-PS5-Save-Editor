package main

import (
	"archive/zip"
	"bytes"
	"encoding/binary"
	"errors"
	"io"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"gta-character-editor/internal/storyslot"
)

func TestNumberedManualSaveDetection(t *testing.T) {
	cases := map[string]string{
		"SARC0000":                          manualSlot,
		"source/SaRc0015 (2)_edited":        manualSlot + " (SARC0015)",
		"PROFILE\\sarc9999_bank_edited (3)": manualSlot + " (SARC9999)",
		"memory_edited (2).dat":             autoSlot,
		"SARC777":                           "", "SARC0001.dat": "", "SARC00012": "", "__SARC0002": "",
	}
	for name, want := range cases {
		if got := storyslot.Name(name); got != want {
			t.Errorf("%q: got %q, want %q", name, got, want)
		}
	}

	var buf bytes.Buffer
	w := zip.NewWriter(&buf)
	for _, n := range []string{"A/SARC0010", "B/sArc0010_edited"} {
		f, e := w.Create(n)
		if e != nil {
			t.Fatal(e)
		}
		if _, e = f.Write(sampleStory()); e != nil {
			t.Fatal(e)
		}
	}
	if err := w.Close(); err != nil {
		t.Fatal(err)
	}
	if _, err := openBytes("archive.zip", buf.Bytes()); err == nil {
		t.Fatal("duplicate candidates for one numbered slot were accepted")
	}
}

func TestIndependentNumberedArchiveRoundTrip(t *testing.T) {
	src, err := os.ReadFile(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	path := filepath.Join(dir, "original.zip")
	f, err := os.Create(path)
	if err != nil {
		t.Fatal(err)
	}
	w := zip.NewWriter(f)
	names := []string{"some/profiles/SARC0010_edited (3)", "unknown.bin", "another/sArC0003", "flat/MEMORY.DAT", "old/SARC0000"}
	for _, n := range names {
		member, err := w.Create(n)
		if err != nil {
			t.Fatal(err)
		}
		b := src
		if n == "unknown.bin" {
			b = []byte{9, 2, 1}
		}
		if _, err = member.Write(b); err != nil {
			t.Fatal(err)
		}
	}
	if err = w.Close(); err != nil {
		t.Fatal(err)
	}
	if err = f.Close(); err != nil {
		t.Fatal(err)
	}
	d, err := OpenDocument(path)
	if err != nil {
		t.Fatal(err)
	}
	selected := "Manual save (SARC0010)"
	wantSlots := []string{manualSlot, "Manual save (SARC0003)", selected, autoSlot}
	if !reflect.DeepEqual(wantSlots, d.Slots()) {
		t.Fatalf("slots %v expected %v", d.Slots(), wantSlots)
	}
	dest := filepath.Join(dir, "edited.zip")
	re, err := d.ExportCopy(dest, []Change{{selected, "wallet", "Lucia", 475}})
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(re.Slots(), wantSlots) {
		t.Fatal(re.Slots())
	}
	archive, err := zip.OpenReader(dest)
	if err != nil {
		t.Fatal(err)
	}
	defer archive.Close()
	for i, member := range archive.File {
		if member.Name != names[i] {
			t.Fatalf("member %d renamed to %s", i, member.Name)
		}
		r, err := member.Open()
		if err != nil {
			t.Fatal(err)
		}
		b, err := io.ReadAll(r)
		r.Close()
		if err != nil {
			t.Fatal(err)
		}
		if i == 0 {
			idx, err := fieldIndex(re.slots[selected].story)
			if err != nil || *idx["wallet"].Lucia != 475 {
				t.Fatal("wrong targeted wallet", err)
			}
		} else if member.Name == "unknown.bin" {
			if !bytes.Equal(b, []byte{9, 2, 1}) {
				t.Fatal("unknown sidecar changed")
			}
		} else if !bytes.Equal(b, src) {
			t.Fatal("unselected slot changed", member.Name)
		}
	}
}

// Add a small amount of insignificant whitespace *inside* the first block.
// The jsonEnd position is controlled for a test that crosses a 16-byte boundary.
func fixtureFixedFooter(t *testing.T, b []byte, jsonEndResidue int) []byte {
	t.Helper()
	s, err := parseStory(b)
	if err != nil {
		t.Fatal(err)
	}
	padding := (jsonEndResidue - s.jsonEnd%16 + 16) % 16
	first := s.blocks[0]
	outer := first.start + bytes.IndexByte(first.raw, ':') + 1
	at := outer + bytes.IndexByte(b[outer:first.end], ':') + 1
	out := make([]byte, 0, s.jsonEnd+padding+5)
	out = append(out, b[:at]...)
	out = append(out, bytes.Repeat([]byte{' '}, padding)...)
	out = append(out, b[at:s.jsonEnd]...)
	out = append(out, 0, 0, 0, 0, 0)
	binary.LittleEndian.PutUint32(out[32:36], uint32(first.end-first.start+padding))
	for j, bb := range s.blocks[1:] {
		offset := 16 + 20*(j+1) + 12
		binary.LittleEndian.PutUint32(out[offset:], uint32(bb.start+padding))
	}
	result, err := parseStory(out)
	if err != nil || result.jsonEnd%16 != jsonEndResidue {
		t.Fatal("bad test fixture", err)
	}
	return out
}

func TestContinuedExportRetainsKnownFixedFooterAndSlot(t *testing.T) {
	raw, err := os.ReadFile(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	// Measure the edit to avoid assumptions about field storage or decimal length.
	d, err := openBytes("SARC0000", raw)
	if err != nil {
		t.Fatal(err)
	}
	x := []Change{{manualSlot, "wallet", "Lucia", 9999}}
	slots, err := d.editedSlots(x)
	if err != nil {
		t.Fatal(err)
	}
	changed, err := parseStory(slots[manualSlot])
	if err != nil {
		t.Fatal(err)
	}
	delta := changed.jsonEnd - d.slots[manualSlot].story.jsonEnd
	b := fixtureFixedFooter(t, raw, (11-delta%16+16)%16)
	if len(b)%16 == 0 {
		t.Fatal("initial five-byte footer is ambiguous")
	}
	dir := t.TempDir()
	p := filepath.Join(dir, "SARC0000")
	if err = os.WriteFile(p, b, 0600); err != nil {
		t.Fatal(err)
	}
	original, err := OpenDocument(p)
	if err != nil {
		t.Fatal(err)
	}
	p2 := filepath.Join(dir, "Lucia test")
	first, err := original.ExportCopy(p2, x)
	if err != nil {
		t.Fatal(err)
	}
	a := first.slots[manualSlot].story
	if !a.fixedFooter || len(a.source)%16 != 0 || len(a.source)-a.jsonEnd != 5 {
		t.Fatal("aligned output lost known five-byte terminator")
	}
	second, err := first.ExportCopy(filepath.Join(dir, "Lucia next"), []Change{{manualSlot, "wallet", "Lucia", 146}})
	if err != nil {
		t.Fatal(err)
	}
	c := second.slots[manualSlot].story
	if !bytes.Equal(c.source, b) {
		t.Fatalf("reversed edit did not recover the source bytes including the footer: got %d bytes, want %d", len(c.source), len(b))
	}
	cold, err := OpenDocument(p2)
	if err != nil {
		t.Fatal(err)
	}
	if cold.Slots()[0] != standaloneSlot {
		t.Fatal("a generic filename alone cannot identify its historical slot")
	}
}

func buildMixedArchive(t *testing.T, members []struct {
	name string
	data []byte
}, corruptName string) []byte {
	t.Helper()
	var buf bytes.Buffer
	w := zip.NewWriter(&buf)
	for _, m := range members {
		h := &zip.FileHeader{Name: m.name, Method: zip.Store, Comment: "source member"}
		f, e := w.CreateHeader(h)
		if e != nil {
			t.Fatal(e)
		}
		if _, e = f.Write(m.data); e != nil {
			t.Fatal(e)
		}
	}
	if e := w.Close(); e != nil {
		t.Fatal(e)
	}
	b := buf.Bytes()
	if corruptName != "" {
		z, e := zip.NewReader(bytes.NewReader(b), int64(len(b)))
		if e != nil {
			t.Fatal(e)
		}
		for _, f := range z.File {
			if f.Name == corruptName {
				p, e := f.DataOffset()
				if e != nil {
					t.Fatal(e)
				}
				b[p] ^= 1
				return b
			}
		}
		t.Fatal("missing fixture corruption target")
	}
	return b
}

func TestPartialArchiveIsolatesAndPreservesUnreadableStory(t *testing.T) {
	source, err := os.ReadFile(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	type member = struct {
		name string
		data []byte
	}
	cases := []struct {
		valid, bad, selected string
		damage               bool
	}{
		{"a/SARC0000", "b/memory.dat", manualSlot, false},
		{"b/memory.dat", "a/SARC0000", autoSlot, true},
		{"a/SARC0009", "b/SARC0012", "Manual save (SARC0009)", true},
	}
	for _, tc := range cases {
		t.Run(tc.bad, func(t *testing.T) {
			bad := []byte("separately packaged or encoded story")
			corrupt := ""
			if tc.damage {
				bad = source
				corrupt = tc.bad
			}
			b := buildMixedArchive(t, []member{{tc.bad, bad}, {tc.valid, source}}, corrupt)
			dir := t.TempDir()
			path := filepath.Join(dir, "source.zip")
			if e := os.WriteFile(path, b, 0600); e != nil {
				t.Fatal(e)
			}
			d, e := OpenDocument(path)
			if e != nil {
				t.Fatal(e)
			}
			if !reflect.DeepEqual(d.Slots(), []string{tc.selected}) {
				t.Fatal("unexpected selectable slots", d.Slots())
			}
			_, notes, e := d.Fields(tc.selected)
			if e != nil {
				t.Fatal(e)
			}
			text := strings.Join(notes, " ")
			if !strings.Contains(text, tc.bad) || !strings.Contains(text, "cannot be edited") {
				t.Fatal("unreadable member was hidden")
			}
			if tc.damage && !strings.Contains(text, "checksum") {
				t.Fatal("preexisting CRC damage was not reported", text)
			}
			re, e := d.ExportCopy(filepath.Join(dir, "out.zip"), []Change{{tc.selected, "wallet", "Lucia", 514}})
			if e != nil {
				t.Fatal(e)
			}
			if !reflect.DeepEqual(re.archiveNotes, d.archiveNotes) {
				t.Fatal("readback lost partial-archive notice")
			}
			before, after := d.archive.File[0], re.archive.File[0]
			for i, f := range []*zip.File{before, after} {
				raw, e := f.OpenRaw()
				if e != nil {
					t.Fatal(e)
				}
				got, e := io.ReadAll(raw)
				if e != nil {
					t.Fatal(e)
				}
				if i == 0 {
					bad = got
				} else if !bytes.Equal(bad, got) {
					t.Fatal("opaque member was rewritten")
				}
			}
			if before.Name != after.Name || before.Comment != after.Comment || before.CRC32 != after.CRC32 || before.Method != after.Method {
				t.Fatal("opaque member metadata changed")
			}
			if tc.damage {
				r, e := after.Open()
				if e != nil {
					t.Fatal(e)
				}
				_, e = io.Copy(io.Discard, r)
				r.Close()
				if !errors.Is(e, zip.ErrChecksum) {
					t.Fatal("original damage was silently concealed", e)
				}
			}
		})
	}
	b := buildMixedArchive(t, []member{{"m/SARC0000", []byte("encoded")}, {"a/memory.dat", []byte("damaged")}}, "")
	if _, e := openBytes("allbad.zip", b); e == nil || !strings.Contains(e.Error(), "m/SARC0000") || !strings.Contains(e.Error(), "a/memory.dat") {
		t.Fatal("missing no-valid-slot diagnosis", e)
	}
	b = buildMixedArchive(t, []member{{"m/SARC0001", []byte("encoded")}, {"old/SARC0001", source}, {"memory.dat", source}}, "")
	if _, e := openBytes("ambig.zip", b); e == nil || !strings.Contains(e.Error(), "more than one") {
		t.Fatal("allowed ambiguous valid/unreadable candidates", e)
	}
}

func TestExpandedArchiveBudget(t *testing.T) {
	for _, test := range []struct {
		size, retained   uint64
		wantTotal, valid bool
	}{
		{maxStoryBytes, maxDocumentBytes - maxStoryBytes, false, true},
		{maxStoryBytes, maxDocumentBytes - maxStoryBytes + 1, true, false},
		{1, maxDocumentBytes, true, false},
		{maxStoryBytes + 1, 0, false, false},
		{1, ^uint64(0), true, false},
	} {
		e := checkStoryBudget(test.size, test.retained)
		if (e == nil) != test.valid || errors.Is(e, errExpandedArchiveLimit) != test.wantTotal {
			t.Fatalf("size %d, existing %d: %v", test.size, test.retained, e)
		}
	}
}
