package main

import (
	"bytes"
	"os"
	"path/filepath"
	"testing"
)

// On the supplied story the native wardrobe can grant, equip and later clear
// these four pieces. Compare the actual export of both characters with its
// independent output. The private story fixtures aren't distributed.
func TestWardrobeAdditionalLayersNative(t *testing.T) {
	dir := os.Getenv("GTA_WARDROBE_LAYER_FIXTURES")
	if dir == "" {
		t.Skip("set GTA_WARDROBE_LAYER_FIXTURES to the four-grant native fixtures")
	}
	doc, err := OpenDocument(filepath.Join(dir, "wearing", "SARC0000"))
	if err != nil {
		t.Fatal(err)
	}
	fields, _, err := doc.Fields(manualSlot)
	if err != nil {
		t.Fatal(err)
	}
	ui := uiEditor{slot: manualSlot, queue: map[uiChangeKey]uiDraft{}}
	want := map[[2]string]string{
		{"Lucia", "worn-31ef8d0c"}: "Masks tactical · FR1 000/003",
		{"Jason", "worn-31ef8d0c"}: "Wraps · 0x33E43138",
		{"Jason", "worn-f3c4b861"}: "Shirt casual · MR1 017/018",
		{"Jason", "worn-106d71ba"}: "Sweatshirt crew neck · MR1 003/024",
	}
	var changes []Change
	for _, who := range []string{"Lucia", "Jason"} {
		for _, f := range ui.clothesToRemove(who, fields) {
			if name, found := want[[2]string{who, f.ID}]; found {
				if got := f.WornName[who]; got != name {
					t.Errorf("%s shows %q, want %q", f.ID, got, name)
				}
				changes = append(changes, Change{manualSlot, f.ID, who, 0})
			}
		}
	}
	if len(changes) != 4 {
		t.Fatalf("found %d of 4 equipped pieces", len(changes))
	}
	out := filepath.Join(t.TempDir(), "SARC0000")
	if err = doc.Export(out, changes); err != nil {
		t.Fatal(err)
	}
	got, err := os.ReadFile(out)
	if err != nil {
		t.Fatal(err)
	}
	ref, err := os.ReadFile(filepath.Join(dir, "reverted", "SARC0000"))
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, ref) {
		t.Fatal("export differs from independently generated native wardrobe output")
	}
}

func TestUnavailableCellStillAllowsRowAction(t *testing.T) {
	worn, clear := int64(1), int64(0)
	writable := func(*Story, string, int64) error { return nil }
	onlyLucia := Field{ID: "single-owner", Lucia: &worn, Write: writable}
	coat := Field{ID: "coat", Group: wornClothesGroup, Jason: &clear, Lucia: &worn, Write: writable, WornName: map[string]string{"Lucia": "Jacket"}}
	a := uiEditor{slot: manualSlot, view: []Field{onlyLucia, coat}, queue: map[uiChangeKey]uiDraft{}}
	_, _, ok := a.cellTarget(0, 2)
	if ok {
		t.Error("unavailable character cell should not directly open an editor")
	}
	if target := a.preferredCharacter(onlyLucia); target != "" {
		t.Errorf("the row button retained an unavailable target: %q", target)
	}
	if _, _, ok := a.cellTarget(1, 2); ok {
		t.Error("empty wardrobe cell should not open an empty removal dialog")
	}
	if target := a.preferredCharacter(coat); target != "" {
		t.Errorf("row button retained a clear clothing target: %q", target)
	}
	if _, _, ok := a.cellTarget(1, 3); !ok {
		t.Fatal("the equipped Lucia cell should open")
	}
	a.queueValue(coat, "Lucia", 0, false)
	if _, _, ok := a.cellTarget(1, 3); ok {
		t.Error("the already-queued cell should not open an empty dialog")
	}
	if _, _, ok := a.cellTarget(1, 1); ok {
		t.Error("a row with no additional removal should not open an empty dialog")
	}
}
