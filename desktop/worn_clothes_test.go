package main

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestWornClothesSelectionAndUndo(t *testing.T) {
	d, err := OpenDocument(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	fs, _, err := d.Fields(manualSlot)
	if err != nil {
		t.Fatal(err)
	}
	ui := uiEditor{slot: manualSlot, queue: map[uiChangeKey]uiDraft{}}
	ls := ui.clothesToRemove("Lucia", fs)
	want := map[string]bool{"worn-022bd537": true, "worn-025dd593": true, "worn-7b3af719": true, "worn-85fc2386": true}
	if len(ls) != len(want) || len(ui.clothesToRemove("Jason", fs)) != 0 {
		t.Fatal("unexpected equipped clothing", ls)
	}
	for _, f := range ls {
		if !want[f.ID] || !f.SkipCopy || f.WornName["Lucia"] == "" {
			t.Fatal("unrecognized wardrobe field", f.ID)
		}
		delete(want, f.ID)
	}
	chosen := ls[0]
	ui.queueValue(chosen, "Lucia", 0, false)
	if len(ui.clothesToRemove("Lucia", fs)) != 3 || ui.display(chosen, "Lucia") != "Queued to unequip" {
		t.Fatal("repeat selection should exclude pending change")
	}
	ui.slot = autoSlot
	if len(ui.clothesToRemove("Lucia", fs)) != 4 {
		t.Fatal("manual draft leaked into autosave")
	}
	ui.slot = manualSlot
	ui.queueValue(chosen, "Lucia", *chosen.Lucia, false)
	if len(ui.queue) != 0 || ui.display(chosen, "Lucia") != chosen.WornName["Lucia"] {
		t.Fatal("undo did not restore display")
	}
	for _, bad := range []Change{{manualSlot, chosen.ID, "Lucia", 1}, {manualSlot, chosen.ID, "other", 0}} {
		if _, err := d.editedSlots([]Change{bad}); err == nil {
			t.Fatal("unexpected write", bad)
		}
	}
}

func TestWornClothesAmbiguousAndIllTypedLayers(t *testing.T) {
	d, err := OpenDocument(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	for name, second := range map[string]any{"simultaneous worn shirts": true, "numeric flag": int64(1)} {
		t.Run(name, func(t *testing.T) {
			s, err := parseStory(d.slots[manualSlot].original)
			if err != nil {
				t.Fatal(err)
			}
			p, err := readInvPair(s)
			if err != nil {
				t.Fatal(err)
			}
			o := p.owners["Jason"]
			var shirts []invRow
			for _, r := range o.rows {
				if r.table == 3 && r.slot == 0x025dd593 {
					shirts = append(shirts, r)
				}
			}
			if len(shirts) < 2 {
				t.Fatal("fixture needs two owned Jason shirts")
			}
			set := func(i int, v any) {
				if err := s.Set(v, invBlock, invGroups, o.group, invTables[3], equippedFlags, shirts[i].idx); err != nil {
					t.Fatal(err)
				}
			}
			set(0, true)
			set(1, second)
			fs, _, err := fieldsFor(s)
			if err != nil {
				t.Fatal(err)
			}
			f := findInventoryField(t, fs, "worn-025dd593")
			if f.Jason != nil || f.Lucia == nil || *f.Lucia != 1 {
				t.Fatal("ambiguous Jason shirt should be isolated")
			}
			if f.Write(s, "Jason", 0) == nil {
				t.Fatal("ambiguous write accepted")
			}
		})
	}
}

// Optional independent full-editor outputs. Prepare using native full-editor
// exports of a fixture with both actors, including a second file with swapped
// physical inventory groups. All outputs must match byte-for-byte.
func TestWornClothesNativeExports(t *testing.T) {
	dir := os.Getenv("GTA_WARDROBE_ORACLES")
	if dir == "" {
		t.Skip("set GTA_WARDROBE_ORACLES to the native wardrobe fixture directory")
	}
	fixtures := []struct {
		src, ref string
		people   []string
		count    int
	}{
		{"base", "lucia", []string{"Lucia"}, 4},
		{"seed", "jason", []string{"Jason"}, 3},
		{"seed", "both", []string{"Jason", "Lucia"}, 7},
		{"reordered", "reordered_lucia", []string{"Lucia"}, 4},
	}
	for _, c := range fixtures {
		t.Run(c.ref, func(t *testing.T) {
			d, err := OpenDocument(filepath.Join(dir, c.src, "SARC0000"))
			if err != nil {
				t.Fatal(err)
			}
			fs, _, err := d.Fields(manualSlot)
			if err != nil {
				t.Fatal(err)
			}
			ui := uiEditor{slot: manualSlot, queue: map[uiChangeKey]uiDraft{}}
			var queue []Change
			for _, who := range c.people {
				for _, f := range ui.clothesToRemove(who, fs) {
					ui.queueValue(f, who, 0, false)
				}
			}
			for _, draft := range ui.orderedDrafts() {
				queue = append(queue, draft.Change)
			}
			if len(queue) != c.count {
				t.Fatalf("expected %d changes, got %v", c.count, queue)
			}
			dest := filepath.Join(t.TempDir(), "SARC0000")
			if err = d.Export(dest, queue); err != nil {
				t.Fatal(err)
			}
			want, err := os.ReadFile(filepath.Join(dir, c.ref, "SARC0000"))
			if err != nil {
				t.Fatal(err)
			}
			got, err := os.ReadFile(dest)
			if err != nil {
				t.Fatal(err)
			}
			if !bytes.Equal(want, got) {
				t.Fatalf("%d actual bytes differ from %d native reference bytes", len(got), len(want))
			}
			reopened, err := OpenDocument(dest)
			if err != nil {
				t.Fatal(err)
			}
			fs, _, err = reopened.Fields(manualSlot)
			if err != nil {
				t.Fatal(err)
			}
			ui.queue = map[uiChangeKey]uiDraft{}
			for _, who := range c.people {
				if len(ui.clothesToRemove(who, fs)) != 0 {
					t.Fatalf("repeat on %s should do nothing", who)
				}
			}
			for _, change := range UpgradePlan(manualSlot, fs, nil) {
				if strings.HasPrefix(change.ID, "worn-") {
					t.Fatal("clothes included in character copy")
				}
			}
		})
	}
}
