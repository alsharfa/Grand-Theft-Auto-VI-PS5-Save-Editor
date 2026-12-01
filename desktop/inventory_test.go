package main

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Independent miniature inventory with reversed owner order, disjoint instance
// IDs and just one Adrenaline stack, under Jason's personal equipment root.
func syntheticInv(t *testing.T) *Story {
	t.Helper()
	wrap := func(v []any, kind string) map[string]any { return map[string]any{"$content": kind, "$data": v} }
	owners := []any{}
	for n := 0; n < 2; n++ {
		j := n == 0
		actor := int64(5000000000 + n*100)
		code := int64(0xc0000002)
		personSlot := int64(0xdea71bfa)
		if j {
			code++
			personSlot = 0xd07c7f8d
		}
		g := map[string]any{"$0x3e226822": code, invReg: wrap([]any{actor, actor + 1, actor + 2}, "int64_array")}
		handles := []any{1, 17, 5}
		if j {
			handles = append(handles, 33)
		}
		g[invIndex] = wrap(handles, "int_array")
		for idx, k := range invTables {
			numeric := map[string][]any{invGUID: {}, invParent: {}, invTag: {}, invSlot: {}, invQty: {}}
			flags := []any{}
			add := func(id, par, tag, slot, qty int64) {
				for key, v := range map[string]int64{invGUID: id, invParent: par, invTag: tag, invSlot: slot, invQty: qty} {
					numeric[key] = append(numeric[key], v)
				}
				flags = append(flags, false)
			}
			if idx == 0 {
				add(actor, 0, 0x48c58e62, 0xa1212100, 1)
				add(actor+2, 1, 0x7a2bba25, 0x5ff915fb, 1)
				if j {
					add(actor+3, 1, 0x11b52f05, 0xdfb35a06, 3)
				}
			}
			if idx == 4 {
				add(actor+1, 0, 0x4f31c2d3, personSlot, 1)
			}
			tb := map[string]any{"$0x63b44f39": flags}
			for key, v := range numeric {
				kind := "int_array"
				if key == invGUID || key == invQty {
					kind = "int64_array"
				}
				tb[key] = wrap(v, kind)
			}
			g[k] = tb
		}
		owners = append(owners, g)
	}
	raw, e := json.Marshal(map[string]any{"$0x7a47cb05": map[string]any{"$0xd3f59a5e": map[string]any{invGroups: owners}}})
	if e != nil {
		t.Fatal(e)
	}
	data := make([]byte, 48)
	copy(data, "JSAV")
	w := binary.LittleEndian.PutUint32
	w(data[4:], 3)
	w(data[8:], 1)
	w(data[16:], invBlock)
	w(data[20:], 1)
	data = append(data, []byte("{\"CodeSaveBlocks\":[\r\n")...)
	w(data[28:], uint32(len(data)))
	w(data[32:], uint32(len(raw)))
	data = append(data, raw...)
	data = append(data, []byte("],\r\n\"ScriptSaveBlocks\":[\r\n]\r\n}")...)
	data = append(data, make([]byte, 16-len(data)%16)...)
	s, e := parseStory(data)
	if e != nil {
		t.Fatal(e)
	}
	return s
}
func TestInventoryGrantAndEdit(t *testing.T) {
	s := syntheticInv(t)
	fs, notes := inventoryFields(s)
	if len(fs) != 1 || fs[0].Write == nil || *fs[0].Jason != 3 || *fs[0].Lucia != 0 {
		t.Fatalf("bad synthetic inventory (%d fields, notes %v)", len(fs), notes)
	}
	f := fs[0]
	before := append([]byte(nil), s.source...)
	if e := f.Write(s, "Lucia", 3); e != nil {
		t.Fatal(e)
	}
	data, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	out, e := parseStory(data)
	if e != nil {
		t.Fatal(e)
	}
	p, e := readInvPair(out)
	if e != nil {
		t.Fatal(e)
	}
	id := "item-11b52f05-dfb35a06"
	l, j := p.entries["Lucia"][id], p.entries["Jason"][id]
	if l.qty != 3 || j.qty != 3 || l.row.uid == j.row.uid || l.row.parent != p.owners["Lucia"].actor || bytes.Equal(data, before) || !bytes.Equal(s.source, before) {
		t.Fatal("grant did not preserve owner identity")
	}
	if e = f.Write(out, "Lucia", 12); e != nil {
		t.Fatal(e)
	}
	pp, e := readInvPair(out)
	if e != nil || pp.entries["Lucia"][id].qty != 12 || pp.entries["Lucia"][id].row.uid != l.row.uid || len(pp.owners["Lucia"].rows) != len(p.owners["Lucia"].rows) {
		t.Fatal("editing appended record created a duplicate")
	}
	if e = f.Write(out, "Lucia", 100); e == nil {
		t.Fatal("allowed an invalid quantity")
	}
}
func TestInventoryAmbiguousParent(t *testing.T) {
	s := syntheticInv(t)
	if e := s.Set(int64(5000000000), invBlock, invGroups, 0, invReg, "$data", 1); e != nil {
		t.Fatal(e)
	}
	rows, notes := inventoryFields(s)
	if len(rows) != 0 || len(notes) == 0 {
		t.Fatal("did not reject duplicate parent")
	}
}
func TestObservedInventory(t *testing.T) {
	path := os.Getenv("GTA_INVENTORY_FIXTURE")
	if path == "" {
		t.Skip("set GTA_INVENTORY_FIXTURE to the observed $146 story file")
	}
	raw, e := os.ReadFile(path)
	if e != nil {
		t.Fatal(e)
	}
	s, e := parseStory(raw)
	if e != nil {
		t.Fatal(e)
	}
	fs, notes := inventoryFields(s)
	if len(fs) < 80 {
		t.Fatalf("only %d inventory fields: %v", len(fs), notes)
	}
	if !strings.Contains(strings.Join(notes, " "), "0xAC012F8A") {
		t.Fatal("unmapped personal leaf omitted from compatibility notes", notes)
	}
	commodity := findInventoryField(t, fs, "inv-item-add53a2d-5e21b84f")
	if commodity.Write != nil || commodity.Jason == nil || *commodity.Jason != 1 || commodity.Lucia == nil || *commodity.Lucia != 1 {
		t.Fatal("carried commodity record not independently identified")
	}
	allNotes := strings.Join(notes, " ")
	if !strings.Contains(allNotes, "safehouse storage is available for Lucia") || strings.Contains(allNotes, "safehouse storage is available for Jason") {
		t.Fatal("safehouse storage note mismatches recorded container", notes)
	}
	found := map[string]bool{}
	for _, f := range fs {
		if f.Jason == nil || f.Lucia == nil || f.Write == nil || *f.Jason <= *f.Lucia {
			continue
		}
		t.Logf("%s %s: %d -> %d", f.Group, f.Name, *f.Lucia, *f.Jason)
		found[f.Name] = true
		if e = f.Write(s, "Lucia", *f.Jason); e != nil {
			t.Fatal(e)
		}
	}
	if !found["Adrenaline"] || !found["Molotov"] {
		t.Fatal("missing upgrades", found)
	}
	changed, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	out, e := parseStory(changed)
	if e != nil {
		t.Fatal(e)
	}
	updates, _ := inventoryFields(out)
	if len(fs) != len(updates) {
		t.Fatalf("inventory fields changed %d -> %d", len(fs), len(updates))
	}
	for _, f := range updates {
		if f.Write != nil && f.Jason != nil && f.Lucia != nil && *f.Jason > *f.Lucia {
			t.Fatal("still needs upgrade", f.Name)
		}
	}
	p, e := readInvPair(out)
	if e != nil {
		t.Fatal(e)
	}
	m := p.entries["Lucia"]["weapon-517ab3f0"]
	if m.qty != 1 || m.row.parent != p.owners["Lucia"].arms {
		t.Fatal("incorrect grant parent")
	}
	x, e := out.Get(invBlock, invGroups, p.owners["Lucia"].group, invTables[2], "$0xce559722", "$data", m.row.idx)
	if e != nil || x != int64(0xc0000002) {
		t.Fatal("incorrect owner", x, e)
	}
	for _, block := range s.blocks {
		if block.id == invBlock {
			continue
		}
		if !bytes.Equal(s.source[block.start:block.end], out.index[block.id].raw) {
			t.Fatal("unrelated block changed")
		}
	}
	endpoint := os.Getenv("GTA_INVENTORY_TEST_EXPORT")
	if endpoint != "" {
		if e = os.WriteFile(endpoint, changed, 0600); e != nil {
			t.Fatal(e)
		}
	}
	t.Log(fmt.Sprintf("%d inventory fields, %d Lucia upgrades", len(fs), len(found)))
}

func findInventoryField(t *testing.T, fs []Field, id string) Field {
	t.Helper()
	for _, f := range fs {
		if f.ID == id {
			return f
		}
	}
	t.Fatalf("missing field %s", id)
	return Field{}
}

func TestAmmoAndPocketRanges(t *testing.T) {
	// Use two inventories in reversed physical order, only the donor stack exists.
	const ammo uint32 = 0x743d4f54
	for _, spec := range []struct {
		tag, slot uint32
		min, max  int64
	}{
		{ammo, 0xb0117842, 0, 9999},
		{0x3adcab33, 0xdfb35a06, 1, 99},
		{0xbfd0c5c4, 0xdfb35a06, 1, 3},
		{0x98c9086d, 0xdfb35a06, 1, 9},
	} {
		t.Run(fmt.Sprintf("%08x", spec.tag), func(t *testing.T) {
			s := syntheticInv(t)
			for key, v := range map[string]int64{invTag: int64(spec.tag), invSlot: int64(spec.slot), invQty: 1} {
				if e := s.Set(v, invBlock, invGroups, 0, invTables[0], key, "$data", 2); e != nil {
					t.Fatal(e)
				}
			}
			id := fmt.Sprintf("inv-item-%08x-%08x", spec.tag, spec.slot)
			fs, _ := inventoryFields(s)
			f := findInventoryField(t, fs, id)
			if f.Min != spec.min || f.Max != spec.max || f.Write == nil || f.Jason == nil || *f.Jason != 1 {
				t.Fatalf("unexpected range %+v", f)
			}
			for _, v := range []int64{spec.max, spec.min, spec.max} {
				if e := f.Write(s, "Jason", v); e != nil {
					t.Fatal(e)
				}
				raw, e := s.bytes()
				if e != nil {
					t.Fatal(e)
				}
				s, e = parseStory(raw)
				if e != nil {
					t.Fatal(e)
				}
				fs, _ = inventoryFields(s)
				f = findInventoryField(t, fs, id)
				if f.Jason == nil || *f.Jason != v {
					t.Fatalf("saved %d not recognized", v)
				}
			}
			if e := f.Write(s, "Jason", spec.max+1); e == nil {
				t.Fatal("accepted above limit")
			}
			if e := f.Write(s, "Jason", spec.min-1); e == nil {
				t.Fatal("accepted below limit")
			}
			// Receiving inventory has no stack until an actual positive grant.
			if e := f.Write(s, "Lucia", spec.max); e != nil {
				t.Fatal(e)
			}
			p, e := readInvPair(s)
			if e != nil {
				t.Fatal(e)
			}
			if p.entries["Lucia"][strings.TrimPrefix(id, "inv-")].qty != spec.max {
				t.Fatal("new recipient stack failed")
			}
		})
	}
}
func TestCouponRemainsReadOnly(t *testing.T) {
	s := syntheticInv(t)
	for key, v := range map[string]int64{invTag: int64(invCouponTag), invSlot: int64(invCouponSlot), invQty: 1} {
		if e := s.Set(v, invBlock, invGroups, 0, invTables[0], key, "$data", 2); e != nil {
			t.Fatal(e)
		}
	}
	fs, notes := inventoryFields(s)
	f := findInventoryField(t, fs, "inv-item-ac012f8a-8966f3aa")
	if f.Write != nil || f.Jason == nil || *f.Jason != 1 || f.Lucia != nil || f.Group != "Coupons" {
		t.Fatalf("unexpected coupon field %+v", f)
	}
	if !strings.Contains(strings.Join(notes, " "), "coupon 0xAC012F8A") {
		t.Fatal(notes)
	}
}
func TestObservedHolderAndNativeQuantityCompatibility(t *testing.T) {
	path := os.Getenv("GTA_INVENTORY_FIXTURE")
	if path == "" {
		t.Skip("set GTA_INVENTORY_FIXTURE to the observed manual save")
	}
	raw, e := os.ReadFile(path)
	if e != nil {
		t.Fatal(e)
	}
	s, e := parseStory(raw)
	if e != nil {
		t.Fatal(e)
	}
	p, e := readInvPair(s)
	if e != nil {
		t.Fatal(e)
	}
	// Leave only the externally held copies of a shotgun model. They must not
	// satisfy Jason's personal ownership field.
	own := p.owners["Jason"]
	const h = uint32(0xf238661c)
	count := 0
	for _, r := range own.rows {
		if r.table == 2 && r.tag == h && r.slot == 0x7a78c04d {
			if e = s.Set(int64(0xc0000103), invBlock, invGroups, own.group, invTables[2], "$0xce559722", "$data", r.idx); e != nil {
				t.Fatal(e)
			}
			count++
		}
	}
	fs, _ := inventoryFields(s)
	f := findInventoryField(t, fs, "inv-weapon-f238661c")
	if count == 0 || f.Jason != nil || f.Lucia == nil || *f.Lucia != 1 {
		t.Fatal("external holder counted as Jason's personal shotgun")
	}

	// When provided by a release audit, verify identical bytes to separate
	// exports from the original native game-save editor for each supported edge.
	oracle := os.Getenv("GTA_NATIVE_INVENTORY_ORACLE")
	if oracle == "" {
		return
	}
	for _, spec := range []struct {
		name    string
		amounts map[string]int64
	}{
		{"ammo-zero", map[string]int64{"inv-item-743d4f54-b0117842": 0}},
		{"ammo-max", map[string]int64{"inv-item-743d4f54-b0117842": 9999}},
		{"supplies", map[string]int64{"inv-item-bfd0c5c4-dfb35a06": 3, "inv-item-3adcab33-dfb35a06": 99, "inv-item-98c9086d-dfb35a06": 9}},
	} {
		story, err := parseStory(raw)
		if err != nil {
			t.Fatal(err)
		}
		fields, _ := inventoryFields(story)
		for id, q := range spec.amounts {
			entry := findInventoryField(t, fields, id)
			if entry.Write == nil {
				t.Fatal("unsupported:", id)
			}
			if err = entry.Write(story, "Lucia", q); err != nil {
				t.Fatal(err)
			}
		}
		data, err := story.bytes()
		if err != nil {
			t.Fatal(err)
		}
		expected, err := os.ReadFile(filepath.Join(oracle, spec.name))
		if err != nil {
			t.Fatal(err)
		}
		if !bytes.Equal(data, expected) {
			t.Fatalf("%s differs from original native export", spec.name)
		}
	}
}

// These variants reproduce older oversized saves, partial character inventories,
// and schema conflicts on copies of the observed manual save. The optional
// oracle files are independent native-editor exports of the same mutations.
func TestInventoryRecoveryPerOwner(t *testing.T) {
	path := os.Getenv("GTA_INVENTORY_FIXTURE")
	if path == "" {
		t.Skip("set GTA_INVENTORY_FIXTURE to the observed manual save")
	}
	base, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	const ammo = "item-743d4f54-b0117842"
	const snacks = "item-98c9086d-dfb35a06"
	for _, name := range []string{"pets99", "ammo77777", "jasonmissing", "lucianoguns", "donorarmsmissing", "duplicate-owner", "invalid-quantity-type", "duplicate-stack", "oversize-donor"} {
		t.Run(name, func(t *testing.T) {
			s, err := parseStory(base)
			if err != nil {
				t.Fatal(err)
			}
			p, err := readInvPair(s)
			if err != nil {
				t.Fatal(err)
			}
			l, j := p.owners["Lucia"], p.owners["Jason"]
			set := func(v any, path ...any) {
				t.Helper()
				if err := s.Set(v, path...); err != nil {
					t.Fatal(err)
				}
			}
			setRow := func(own *invOwner, r invRow, col string, v int64) {
				t.Helper()
				set(v, invBlock, invGroups, own.group, invTables[r.table], col, "$data", r.idx)
			}
			id := ammo
			target := int64(123)
			switch name {
			case "pets99":
				id = snacks
				target = 9
				setRow(l, p.entries["Lucia"][id].row, invQty, 99)
			case "ammo77777":
				setRow(l, p.entries["Lucia"][id].row, invQty, 77777)
			case "jasonmissing":
				set(int64(0xc0000088), invBlock, invGroups, j.group, "$0x3e226822")
			case "duplicate-owner":
				set(int64(0xc0000003), invBlock, invGroups, 2, "$0x3e226822")
			case "lucianoguns", "donorarmsmissing":
				own := l
				if name == "donorarmsmissing" {
					own = j
				}
				setRow(own, own.byGUID[own.arms], invTag, 0x99)
			case "invalid-quantity-type":
				set("float_array", invBlock, invGroups, j.group, invTables[0], invQty, "$content")
			case "oversize-donor":
				id = snacks
				target = 9
				setRow(j, p.entries["Jason"][id].row, invQty, 99)
			case "duplicate-stack":
				row := p.entries["Lucia"][snacks].row
				setRow(l, row, invTag, int64(p.entries["Lucia"][ammo].tag))
				setRow(l, row, invSlot, int64(p.entries["Lucia"][ammo].slot))
				setRow(l, row, invQty, -1)
			}
			fields, notes := inventoryFields(s)
			f := findInventoryField(t, fields, "inv-"+id)
			if name == "duplicate-stack" {
				if f.Lucia != nil || f.Jason == nil || *f.Jason != 999 {
					t.Fatal("ambiguous target should be unavailable", f, notes)
				}
				if f.Write == nil || f.Write(s, "Lucia", 1) == nil {
					t.Fatal("wrote duplicate stack")
				}
				return
			}
			if f.Lucia == nil || f.Write == nil {
				t.Fatal("valid Lucia inventory unavailable", notes)
			}
			if name == "jasonmissing" || name == "invalid-quantity-type" || name == "duplicate-owner" {
				if f.Jason != nil || f.Write(s, "Jason", 1) == nil || len(UpgradePlan(manualSlot, []Field{f}, nil)) != 0 {
					t.Fatal("exposed unknown source inventory")
				}
			}
			if name == "pets99" || name == "ammo77777" || name == "oversize-donor" {
				over, other := "Lucia", "Jason"
				want, standard := int64(99), int64(9)
				if name == "ammo77777" {
					want, standard = 77777, 9999
				}
				if name == "oversize-donor" {
					over, other = "Jason", "Lucia"
				}
				_, hi := f.RangeFor(over)
				_, otherHi := f.RangeFor(other)
				if *amount(f, over) != want || hi != want || otherHi != standard || f.Write(s, other, standard+1) == nil || f.Write(s, over, want+1) == nil {
					t.Fatal("oversized ceiling leaked across owners", f, hi, otherHi)
				}
				if name == "oversize-donor" && len(UpgradePlan(manualSlot, []Field{f}, nil)) != 0 {
					t.Fatal("queued an oversized grant")
				}
			}
			if err = f.Write(s, "Lucia", target); err != nil {
				t.Fatal(err)
			}
			data, err := s.bytes()
			if err != nil {
				t.Fatal(err)
			}
			after, err := parseStory(data)
			if err != nil {
				t.Fatal(err)
			}
			afterFields, _ := inventoryFields(after)
			changed := findInventoryField(t, afterFields, "inv-"+id)
			if changed.Lucia == nil || *changed.Lucia != target {
				t.Fatal("did not persist repaired amount")
			}
			switch name {
			case "pets99", "ammo77777", "jasonmissing", "lucianoguns", "donorarmsmissing":
				if dir := os.Getenv("GTA_NATIVE_INVENTORY_RECOVERY_ORACLE"); dir != "" {
					want, err := os.ReadFile(filepath.Join(dir, name, "native-edit"))
					if err != nil {
						t.Fatal(err)
					}
					if !bytes.Equal(want, data) {
						t.Fatal("did not match full native editor byte for byte")
					}
				}
			}
		})
	}
}
