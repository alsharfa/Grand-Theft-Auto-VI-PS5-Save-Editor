package main

import (
	"archive/zip"
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"reflect"
	"testing"
	"time"
)

func sampleStory() []byte {
	const prefix = "{\"CodeSaveBlocks\":[\r\n"
	a := `{"$0x7a47cb05":{"$0x00000001":{"unknown":1.00,"duplicate":1,"duplicate":2,"edit":[1 , 2.00]}}}`
	b := `{"$0x24d043f2":{"$0x00000002":{"int":5}}}`
	table := make([]byte, 64)
	copy(table, "JSAV")
	put := func(at int, v int) { binary.LittleEndian.PutUint32(table[at:], uint32(v)) }
	put(4, 3)
	put(8, 1)
	put(12, 1)
	sep := "],\r\n\"ScriptSaveBlocks\":[\r\n"
	for i, row := range [][3]int{{1, 64 + len(prefix), len(a)}, {2, 64 + len(prefix) + len(a) + len(sep), len(b)}} {
		base := 16 + 20*i
		put(base, row[0])
		put(base+4, 1)
		put(base+12, row[1])
		put(base+16, row[2])
	}
	data := append(table, []byte(prefix+a+sep+b+"]\r\n}")...)
	return append(data, make([]byte, 16-len(data)%16)...)
}
func TestJSAVPreservation(t *testing.T) {
	data := sampleStory()
	s, e := parseStory(data)
	if e != nil {
		t.Fatal(e)
	}
	if _, e = s.Get(1, "duplicate"); e == nil {
		t.Fatal("ambiguous path accepted")
	}
	same, e := s.bytes()
	if e != nil || !bytes.Equal(data, same) {
		t.Fatal("empty round-trip changed bytes", e)
	}
	if e = s.Set(int64(200), 1, "edit", 0); e != nil {
		t.Fatal(e)
	}
	if e = s.Append(int64(3), 1, "edit"); e != nil {
		t.Fatal(e)
	}
	if e = s.Set(int64(4), 1, "edit", 2); e != nil {
		t.Fatal(e)
	}
	output, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	if !bytes.Contains(output, []byte(`"unknown":1.00,"duplicate":1,"duplicate":2,"edit":[200 , 2.00,4]`)) {
		t.Fatal("unrelated JSON changed")
	}
	check, e := parseStory(output)
	if e != nil {
		t.Fatal(e)
	}
	if !bytes.Equal(check.blocks[1].raw, s.blocks[1].raw) {
		t.Fatal("untouched block changed")
	}
	data[16+12]++
	if _, e = parseStory(data); e == nil {
		t.Fatal("accepted damaged block directory")
	}
}
func TestUpgradePlan(t *testing.T) {
	v := func(n int64) *int64 { return &n }
	write := func(*Story, string, int64) error { return nil }
	fs := []Field{
		{ID: "up", Jason: v(9), Lucia: v(1), Max: 20, Write: write},
		{ID: "better", Jason: v(1), Lucia: v(8), Max: 20, Write: write},
		{ID: "unsupported", Jason: v(4), Max: 20, Write: write},
		{ID: "ambiguous", Jason: v(4), Lucia: v(0), Max: 20, Write: write, SkipCopy: true},
		{ID: "owned", Jason: v(4), Lucia: v(0), Max: 20},
	}
	pending := []Change{{manualSlot, "up", "Jason", 18}, {autoSlot, "up", "Lucia", 20}}
	got := UpgradePlan(manualSlot, fs, pending)
	if !reflect.DeepEqual(got, []Change{{manualSlot, "up", "Lucia", 18}}) {
		t.Fatal(got)
	}
}
func fixturePath(t *testing.T) string {
	t.Helper()
	p := os.Getenv("GTA_TEST_SAVE")
	if p == "" {
		t.Skip("Set GTA_TEST_SAVE to the decoded manual-save fixture")
	}
	return p
}
func TestStandaloneAndArchive(t *testing.T) {
	f := fixturePath(t)
	source, e := os.ReadFile(f)
	if e != nil {
		t.Fatal(e)
	}
	d, e := OpenDocument(f)
	if e != nil {
		t.Fatal(e)
	}
	fields, notes, e := d.Fields(manualSlot)
	if e != nil {
		t.Fatal(e)
	}
	changes := UpgradePlan(manualSlot, fields, nil)
	if len(changes) == 0 {
		t.Fatal("no supported upgrades")
	}
	if e = d.Export(f, changes); e == nil {
		t.Fatal("allowed overwriting input")
	}
	dest := filepath.Join(t.TempDir(), "SARC0000")
	if e = d.Export(dest, changes); e != nil {
		t.Fatal(e)
	}
	if e = d.Export(dest, changes); e == nil {
		t.Fatal("allowed overwrite of existing output")
	}
	dup := append(append([]Change{}, changes...), changes[0])
	if _, e = d.editedSlots(dup); e == nil {
		t.Fatal("accepted conflicting queue")
	}
	data, e := os.ReadFile(dest)
	if e != nil {
		t.Fatal(e)
	}
	result, e := OpenDocument(dest)
	if e != nil {
		t.Fatal(e)
	}
	// The graphical review sorts edits by slot, group and field name.
	// Exercise that ordering, including the wallet and a newly registered item.
	model := uiEditor{slot: manualSlot, queue: map[uiChangeKey]uiDraft{}}
	for _, c := range changes {
		for _, f := range fields {
			if f.ID == c.ID {
				model.queueValue(f, c.Who, c.Value, false)
				break
			}
		}
	}
	var uiChanges []Change
	for _, q := range model.orderedDrafts() {
		uiChanges = append(uiChanges, q.Change)
	}
	bySlot, err := d.editedSlots(uiChanges)
	if err != nil || !bytes.Equal(bySlot[manualSlot], data) {
		t.Fatal("UI and bulk export order differ", err)
	}
	resultFields, _, e := result.Fields(manualSlot)
	if e != nil {
		t.Fatal(e)
	}
	if left := UpgradePlan(manualSlot, resultFields, nil); len(left) != 0 {
		t.Fatalf("repeat upgrade still queues %+v", left)
	}
	var z bytes.Buffer
	w := zip.NewWriter(&z)
	w.SetComment("fixture")
	for _, entry := range []struct {
		name string
		b    []byte
	}{{"decoded/manual/SARC0000", source}, {"decoded/auto/memory.dat", source}, {"unknown/companion.bin", []byte{0, 1, 2, 3}}} {
		h, _ := w.Create(entry.name)
		if _, e = h.Write(entry.b); e != nil {
			t.Fatal(e)
		}
	}
	if e = w.Close(); e != nil {
		t.Fatal(e)
	}
	dir := t.TempDir()
	zp := filepath.Join(dir, "original.zip")
	if e = os.WriteFile(zp, z.Bytes(), 0600); e != nil {
		t.Fatal(e)
	}
	doc, e := OpenDocument(zp)
	if e != nil {
		t.Fatal(e)
	}
	zout := filepath.Join(dir, "edited.zip")
	if e = doc.Export(zout, changes); e != nil {
		t.Fatal(e)
	}
	saved, e := zip.OpenReader(zout)
	if e != nil {
		t.Fatal(e)
	}
	defer saved.Close()
	if saved.Comment != "fixture" || len(saved.File) != 3 {
		t.Fatal("archive layout changed")
	}
	for i, expect := range [][]byte{data, source, []byte{0, 1, 2, 3}} {
		r, e := saved.File[i].Open()
		if e != nil {
			t.Fatal(e)
		}
		v, e := io.ReadAll(r)
		r.Close()
		if e != nil || !bytes.Equal(v, expect) {
			t.Fatal("member changed", i, e)
		}
	}
	checkSource, e := os.ReadFile(f)
	if e != nil || !bytes.Equal(source, checkSource) {
		t.Fatal("original modified")
	}
	origBlocks, _ := parseStory(source)
	afterBlocks, _ := parseStory(data)
	var ids []string
	for i, v := range origBlocks.blocks {
		if !bytes.Equal(afterBlocks.blocks[i].raw, v.raw) {
			ids = append(ids, fmt.Sprintf("%08x", v.id))
		}
	}
	type receipt struct {
		Name, Group          string
		Jason, Before, After int64
	}
	var rows []receipt
	read, err := fieldIndex(result.slots[manualSlot].story)
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range changes {
		for _, old := range fields {
			if old.ID == c.ID {
				r := read[c.ID]
				rows = append(rows, receipt{old.Name, old.Group, *old.Jason, *old.Lucia, *r.Lucia})
				break
			}
		}
	}
	groups := map[string]int{}
	for _, f := range fields {
		groups[f.Group]++
	}
	t.Logf("%d comparison fields, upgrades %d; changed blocks %v", len(fields), len(changes), ids)
	for _, r := range rows {
		t.Logf("%s: %d -> %d", r.Name, r.Before, r.After)
	}
	if exp := os.Getenv("GTA_FIXTURE_EXPORT"); exp != "" {
		report := map[string]any{"source_sha256": fmt.Sprintf("%x", sha256.Sum256(source)), "output_sha256": fmt.Sprintf("%x", sha256.Sum256(data)), "compared_fields": len(fields), "field_groups": groups, "changes": rows, "notes": notes, "blocks": len(origBlocks.blocks), "changed_blocks": ids, "second_copy_upgrades": 0}
		rb, _ := json.MarshalIndent(report, "", "  ")
		if e := os.WriteFile(filepath.Join(exp, "SARC0000"), data, 0600); e != nil {
			t.Fatal(e)
		}
		if e := os.WriteFile(filepath.Join(exp, "verification.json"), rb, 0600); e != nil {
			t.Fatal(e)
		}
	}
}

func TestReadbackRejectsUnappliedSameLevelRepair(t *testing.T) {
	data, err := os.ReadFile(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	d, err := openBytes("SARC0000", data)
	if err != nil {
		t.Fatal(err)
	}
	fields, _, err := d.Fields(manualSlot)
	if err != nil {
		t.Fatal(err)
	}
	for _, f := range fields {
		if f.RepairFor("Jason") && f.Jason != nil {
			changes := []Change{{manualSlot, f.ID, "Jason", *f.Jason}}
			if e := d.verify(data, changes); e == nil {
				t.Fatal("an unresolved workout repair passed verification", f.Name)
			}
			result, e := d.editedSlots(changes)
			if e != nil {
				t.Fatal(e)
			}
			if e = d.verify(result[manualSlot], changes); e != nil {
				t.Fatal("correct repair failed verification", e)
			}
			return
		}
	}
	t.Fatal("fixture is missing the expected Jason progression discrepancy")
}

func TestZipEnvelopeAndRepeatedTimestamps(t *testing.T) {
	src := sampleStory()
	build := func(sidecar []byte) []byte {
		var buf bytes.Buffer
		w := zip.NewWriter(&buf)
		if e := w.SetComment("original ZIP"); e != nil {
			t.Fatal(e)
		}
		// DOS timestamps and Info-ZIP extended timestamps are common on real exports.
		header := &zip.FileHeader{Name: "save/SARC0000", Method: zip.Deflate, Modified: time.Unix(1710000400, 0).UTC(), Comment: "story"}
		file, e := w.CreateHeader(header)
		if e != nil {
			t.Fatal(e)
		}
		if _, e = file.Write(src); e != nil {
			t.Fatal(e)
		}
		if sidecar != nil {
			f, e := w.Create("unknown/companion")
			if e != nil {
				t.Fatal(e)
			}
			if _, e = f.Write(sidecar); e != nil {
				t.Fatal(e)
			}
		}
		if e = w.Close(); e != nil {
			t.Fatal(e)
		}
		return buf.Bytes()
	}
	source := build([]byte("abc"))
	d, err := openBytes("save.zip", source)
	if err != nil {
		t.Fatal(err)
	}
	edits := map[string][]byte{manualSlot: src}
	changes := []Change{{Slot: manualSlot}}
	curr := d
	for i := 0; i < 3; i++ {
		b, e := curr.pack(edits)
		if e != nil {
			t.Fatal(e)
		}
		next, e := openBytes("copy.zip", b)
		if e != nil {
			t.Fatal(e)
		}
		if len(next.archive.File[0].Extra) != len(d.archive.File[0].Extra) {
			t.Fatal("extended timestamps accumulate between edits")
		}
		if e = d.verifyArchive(next, changes); e != nil {
			t.Fatal(e)
		}
		curr = next
	}
	for _, missingOrModified := range [][]byte{nil, []byte("xyz")} {
		if e := d.verify(build(missingOrModified), nil); e == nil {
			t.Fatal("changed/dropped companion reached successful verification")
		}
	}
	// Edit raw compressed content without touching the central directory to also
	// exercise the opaque-data branch rather than only CRC or member counts.
	damaged := bytes.Clone(source)
	f := d.archive.File[1]
	off, e := f.DataOffset()
	if e != nil {
		t.Fatal(e)
	}
	damaged[off] ^= 1
	if e = d.verify(damaged, nil); e == nil {
		t.Fatal("changed opaque member data escaped read-back")
	}
}
