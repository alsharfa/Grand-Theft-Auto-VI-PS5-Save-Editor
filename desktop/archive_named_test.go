package main

import (
	"archive/zip"
	"bytes"
	"os"
	"path/filepath"
	"slices"
	"testing"
)

// A save often acquires a descriptive name when saved as a new copy, or
// downloaded through a browser. Its contents survive a normal ZIP operation.
func TestNamedSaveArchiveRoundTrip(t *testing.T) {
	save, err := os.ReadFile(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	type member = struct {
		name string
		data []byte
	}
	filename := filepath.Join(t.TempDir(), "my backups.zip")
	files := []member{
		{"Monday/custom.jsav", save}, {"Tuesday/custom.jsav", save},
		{"Lucia clothes", save}, {"Saturday/renamed.dat", save}, {"profile/memory.dat", save},
		{"PARAM.SFO", []byte("metadata")}, {"extra/notes.dat", []byte("some unrelated data")},
	}
	if err := os.WriteFile(filename, buildMixedArchive(t, files, ""), 0600); err != nil {
		t.Fatal(err)
	}
	doc, err := OpenDocument(filename)
	if err != nil {
		t.Fatal(err)
	}
	slot := "Story file (Tuesday/custom.jsav)"
	expectedSlots := []string{"Story file (Lucia clothes)", "Story file (Monday/custom.jsav)", slot, "Story file (Saturday/renamed.dat)", autoSlot}
	slices.Sort(expectedSlots[:4])
	if !slices.Equal(doc.Slots(), expectedSlots) {
		t.Fatalf("opened %v, want %v", doc.Slots(), expectedSlots)
	}
	var expected int64 = 513
	export := filepath.Join(t.TempDir(), "edited.zip")
	re, err := doc.ExportCopy(export, []Change{{slot, "wallet", "Lucia", expected}})
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(doc.Slots(), re.Slots()) {
		t.Fatalf("lost a save slot: %v", re.Slots())
	}
	for i, f := range re.archive.File {
		if f.Name != files[i].name {
			t.Fatal("changed member path", f.Name)
		}
		if f.Name == files[1].name {
			continue
		}
		src, err := doc.archive.File[i].OpenRaw()
		if err != nil {
			t.Fatal(err)
		}
		dst, err := f.OpenRaw()
		if err != nil {
			t.Fatal(err)
		}
		var a, b bytes.Buffer
		if _, err = a.ReadFrom(src); err != nil {
			t.Fatal(err)
		}
		if _, err = b.ReadFrom(dst); err != nil {
			t.Fatal(err)
		}
		if !bytes.Equal(a.Bytes(), b.Bytes()) {
			t.Fatalf("changed other member %s", f.Name)
		}
	}
	for _, id := range expectedSlots {
		fields, err := fieldIndex(re.slots[id].story)
		if err != nil {
			t.Fatal(err)
		}
		n := int64(146)
		if id == slot {
			n = expected
		}
		if *fields["wallet"].Lucia != n {
			t.Fatalf("Lucia's wallet in %s = %d, want %d", id, *fields["wallet"].Lucia, n)
		}
	}
	// Independently reopening the file from disk must retain the same identity.
	again, err := OpenDocument(export)
	if err != nil || !slices.Equal(again.Slots(), expectedSlots) {
		t.Fatal("cold reopen lost source paths", err)
	}
}

func TestArchiveContainingOnlyRenamedSave(t *testing.T) {
	src := sampleStory()
	var b bytes.Buffer
	w := zip.NewWriter(&b)
	entry, err := w.Create("my exported save.jsav")
	if err != nil {
		t.Fatal(err)
	}
	if _, err = entry.Write(src); err != nil {
		t.Fatal(err)
	}
	if err = w.Close(); err != nil {
		t.Fatal(err)
	}
	d, err := openBytes("download.zip", b.Bytes())
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(d.Slots(), []string{"Story file (my exported save.jsav)"}) {
		t.Fatal(d.Slots())
	}
}

func TestSaveDialogDefaultMatchesOpenedFormat(t *testing.T) {
	save, err := os.ReadFile(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	type entry = struct {
		name string
		data []byte
	}
	container := buildMixedArchive(t, []entry{{"source/SARC0000", save}}, "")
	cases := []struct {
		name, want string
		data       []byte
		zipped     bool
	}{
		{"backup", "backup_edited.zip", container, true},
		{"backup.dat", "backup_edited.zip", container, true},
		{"normal.zip", "normal_edited.zip", container, true},
		{"SARC0000.zip", "SARC0000_edited", save, false},
		{"SARC0000.zip.zip", "SARC0000_edited", save, false},
		{"memory.dat.zip", "memory_edited.dat", save, false},
		{"memory.dat", "memory_edited.dat", save, false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			input := filepath.Join(dir, tc.name)
			if err := os.WriteFile(input, tc.data, 0600); err != nil {
				t.Fatal(err)
			}
			doc, err := OpenDocument(input)
			if err != nil {
				t.Fatal(err)
			}
			suggested := doc.suggestedCopyName()
			output := filepath.Join(dir, suggested)
			_, err = doc.ExportCopy(output, []Change{{doc.Slots()[0], "wallet", "Lucia", 513}})
			if err != nil {
				t.Fatalf("default %q rejected: %v", suggested, err)
			}
			if suggested != tc.want {
				t.Fatalf("default filename %q want %q", suggested, tc.want)
			}
			confirmed, err := OpenDocument(output)
			if err != nil {
				t.Fatal(err)
			}
			if (confirmed.archive != nil) != tc.zipped {
				t.Fatal("default changed output format")
			}
			fs, err := fieldIndex(confirmed.slots[confirmed.Slots()[0]].story)
			if err != nil || *fs["wallet"].Lucia != 513 {
				t.Fatalf("reopened wrong wallet: %v", err)
			}
		})
	}
}

func TestRenamedArchiveAmbiguity(t *testing.T) {
	type entry = struct {
		name string
		data []byte
	}
	for _, members := range [][]entry{
		{{"backup/Mine.dat", sampleStory()}, {"backup/Mine.dat", sampleStory()}},
		{{"backup/Mine.dat", sampleStory()}, {"BACKUP\\MINE.DAT", []byte("unrelated")}},
		{{"backup/Mine.dat", []byte("unrelated")}, {"BACKUP\\MINE.DAT", sampleStory()}},
	} {
		if d, err := openBytes("download.zip", buildMixedArchive(t, members, "")); err == nil {
			t.Fatalf("opened ambiguous members %s and %s: %v", members[0].name, members[1].name, d.Slots())
		}
	}
}
