package main

import (
	"archive/zip"
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestEditTargetsClickedCharacterAndRow(t *testing.T) {
	j, l := int64(9999), int64(146)
	writable := func(*Story, string, int64) error { return nil }
	wallet := Field{ID: "wallet", Jason: &j, Lucia: &l, Write: writable}
	exclusive := Field{ID: "exclusive", Lucia: &l, Write: writable}
	a := uiEditor{slot: manualSlot, view: []Field{exclusive, wallet}}
	got, who, ok := a.cellTarget(1, 3)
	if !ok || got.ID != "wallet" || uiFocusCharacter(got, who) != "Lucia" || a.preferredCharacter(wallet) != "Lucia" {
		t.Fatalf("Lucia cell targeted %v %q", got, who)
	}
	_, who, ok = a.cellTarget(1, 2)
	if !ok || uiFocusCharacter(wallet, who) != "Jason" {
		t.Fatal("Jason cell targets wrong input")
	}
	if _, _, ok = a.cellTarget(0, 2); ok {
		t.Fatal("unavailable Jason cell switched to another owner")
	}
	_, who, ok = a.cellTarget(0, 1)
	if !ok || uiFocusCharacter(exclusive, who) != "Lucia" {
		t.Fatal("field-name activation missed available owner")
	}
	if _, _, ok = a.cellTarget(-1, -1); ok || a.cell.field != "" {
		t.Fatal("blank-space activation reused an old selection")
	}
	a.cellTarget(1, 3)
	a.slot = autoSlot
	if a.preferredCharacter(wallet) != "" {
		t.Fatal("other slot inherited old hit")
	}
}
func TestEntryGroupsAndCharacterLimits(t *testing.T) {
	j, l := int64(3), int64(4)
	f := Field{ID: "wallet", Jason: &j, Lucia: &l, Min: 1, Max: 20000, Limits: map[string]fieldRange{"Lucia": {1, 10000}}}
	for raw, want := range map[string]int64{" 9,999 ": 9999, "10000": 10000, "$9,999": 9999, "$ 9,999": 9999} {
		n, e := uiFieldValue(raw, f, "Lucia")
		if e != nil || n != want {
			t.Fatalf("%q: %d %v", raw, n, e)
		}
	}
	for _, raw := range []string{"9,99", "1,00,000", "1.5", "1,000.00", "10,001", "$$9", "99 99", "1,,000", "999999999999999999999999"} {
		if _, e := uiFieldValue(raw, f, "Lucia"); e == nil {
			t.Fatalf("accepted invalid Lucia input %q", raw)
		}
	}
	if n, e := uiFieldValue("20,000", f, "Jason"); e != nil || n != 20000 {
		t.Fatal(n, e)
	}
	if v := uiAllowedValues(f); !strings.Contains(v, "Jason 1–20000") || !strings.Contains(v, "Lucia 1–10000") {
		t.Fatal(v)
	}
	f.ID = "ammo"
	if _, e := uiFieldValue("$9", f, "Jason"); e == nil {
		t.Fatal("currency accepted in ammunition count")
	}
}
func TestReopenVerifiedExportRestoresSlotGroupAndField(t *testing.T) {
	p := fixturePath(t)
	data, e := os.ReadFile(p)
	if e != nil {
		t.Fatal(e)
	}
	var buf bytes.Buffer
	w := zip.NewWriter(&buf)
	for _, name := range []string{"manual/SARC0000", "auto/memory.dat"} {
		member, e := w.Create(name)
		if e != nil {
			t.Fatal(e)
		}
		if _, e = member.Write(data); e != nil {
			t.Fatal(e)
		}
	}
	if e = w.Close(); e != nil {
		t.Fatal(e)
	}
	temp := t.TempDir()
	original := filepath.Join(temp, "original.zip")
	if e = os.WriteFile(original, buf.Bytes(), 0600); e != nil {
		t.Fatal(e)
	}
	doc, e := OpenDocument(original)
	if e != nil {
		t.Fatal(e)
	}
	const group = "Pocket supplies"
	fs, _, e := doc.Fields(autoSlot)
	if e != nil {
		t.Fatal(e)
	}
	var target Field
	for _, f := range fs {
		if f.Group == group && f.Name == "Adrenaline" {
			target = f
			break
		}
	}
	if target.ID == "" {
		t.Fatal("fixture is missing Adrenaline")
	}
	dest := filepath.Join(temp, "edited.zip")
	verified, e := doc.ExportCopy(dest, []Change{{autoSlot, target.ID, "Lucia", 33}})
	if e != nil {
		t.Fatal(e)
	}
	a := uiEditor{queue: map[uiChangeKey]uiDraft{{autoSlot, target.ID, "Lucia"}: {}}}
	ctx := uiViewContext{autoSlot, group, target.ID}
	if e = a.useDocument(verified, dest, ctx); e != nil {
		t.Fatal(e)
	}
	if a.updateGroups() < 1 || a.group != group || a.slot != autoSlot || a.document != verified || a.source != dest || len(a.queue) != 0 {
		t.Fatalf("wrong reopened view %+v", ctx)
	}
	k := a.selectView(ctx.field)
	if k < 0 || a.view[k].ID != target.ID || *a.view[k].Lucia != 33 {
		t.Fatal("could not find overwritten selected value", k)
	}
	old, e := fieldIndex(doc.slots[autoSlot].story)
	if e != nil || *old[target.ID].Lucia != 2 {
		t.Fatal("source was touched")
	}
}
