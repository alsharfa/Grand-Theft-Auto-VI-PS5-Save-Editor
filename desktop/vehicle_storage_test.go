package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestVehicleTrunkQualificationAndQuantity(t *testing.T) {
	car := invRow{table: 1, uid: 100, tag: 0xd5f56270, parent: 10, qty: 1}
	trunk := invRow{uid: 101, tag: 0x53511513, parent: 100, qty: 1}
	content := invRow{uid: 102, tag: 0x0b16134b, slot: 0x334bdc73, parent: 101, qty: 5}
	nested := invRow{uid: 103, tag: 0xab123456, parent: 102, qty: 200}
	part := invRow{uid: 104, tag: 0x7521f812, parent: 100, qty: 1}
	unmounted := invRow{uid: 105, tag: 0x37055c7c, parent: 10, qty: 1}
	alias := invRow{uid: 106, tag: 0x53511513, parent: 100, qty: 2}
	other := invRow{table: 1, uid: 200, tag: 0x8c1c772f, parent: 19, qty: 1}
	empty := invRow{uid: 201, tag: 0x37055c7c, parent: 200, qty: 1}
	p := invPair{owners: map[string]*invOwner{"Lucia": {rows: []invRow{car, trunk, content, nested, part, unmounted, alias}}, "Jason": {rows: []invRow{other, empty}}}}
	fields, notes := vehicleStorageFields(&p)
	if len(fields) != 3 || len(notes) != 1 {
		t.Fatal("unexpected fields", fields, notes)
	}
	want := map[string]int64{"'70 Ganado · Trunk Storage 4 · stored records": 1, "'70 Ganado · Trunk Storage 4 · Item 0x0B16134B": 5, "'67 Dominator Buggy · Trunk Storage 2 · stored records": 0}
	for _, f := range fields {
		v, ok := want[f.Name]
		if !ok {
			t.Fatal(f.Name)
		}
		who := "Lucia"
		if strings.Contains(f.Name, "Dominator") {
			who = "Jason"
		}
		if f.Group != vehicleStorageGroup || f.Write != nil || !f.SkipCopy || amount(f, who) == nil || *amount(f, who) != v || amount(f, invOther(who)) != nil {
			t.Fatal("incorrectly attributed or writable cargo", f)
		}
		delete(want, f.Name)
	}
	if len(want) != 0 || len(UpgradePlan("slot", fields, nil)) != 0 {
		t.Fatal("missing cargo or attempted copy", want)
	}
	if fields, notes := vehicleStorageFields(&invPair{}); len(fields)+len(notes) != 0 {
		t.Fatal("reported storage with no owner data")
	}
}

func TestVehicleTrunkRealSave(t *testing.T) {
	src := os.Getenv("GTA_CAR_STORAGE_SAVE")
	if src == "" {
		t.Skip("set GTA_CAR_STORAGE_SAVE to the Ganado/Dominator decoded reference")
	}
	doc, err := OpenDocument(src)
	if err != nil {
		t.Fatal(err)
	}
	fields, notes, err := doc.Fields(manualSlot)
	if err != nil {
		t.Fatal(err)
	}
	want := map[string]int64{"'70 Ganado · Trunk Storage 4 · stored records": 1, "'70 Ganado · Trunk Storage 4 · Item 0x0B16134B": 1, "'67 Dominator Buggy · Trunk Storage 4 · stored records": 0}
	var edit Change
	for _, f := range fields {
		if f.Group != vehicleStorageGroup {
			continue
		}
		n, ok := want[f.Name]
		if !ok {
			t.Fatal("unexpected fixture trunk row", f.Name)
		}
		if f.Lucia == nil || *f.Lucia != n || f.Jason != nil || f.Write != nil {
			t.Fatal("wrong saved count, owner or permission", f)
		}
		if strings.Contains(f.Name, "0B16134B") {
			edit = Change{manualSlot, f.ID, "Lucia", 2}
		}
		delete(want, f.Name)
	}
	if len(want) > 0 || !strings.Contains(strings.Join(notes, " "), "Vehicle storage") {
		t.Fatal("missing reference trunk records", want)
	}
	dest := filepath.Join(t.TempDir(), "edited")
	if err = doc.Export(dest, []Change{edit}); err == nil {
		t.Fatal("allowed edit to report-only cargo")
	}
	if _, err = os.Stat(dest); !os.IsNotExist(err) {
		t.Fatal(fmt.Sprintf("unexpected export on failed edit: %v", err))
	}
}
