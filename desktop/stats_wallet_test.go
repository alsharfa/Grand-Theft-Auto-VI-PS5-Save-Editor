package main

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"os"
	"strings"
	"testing"
)

func walletTestFixture(t *testing.T) *Story {
	t.Helper()
	typed := func(kind string, v []int64) any { return map[string]any{"$content": kind, "$data": v} }
	owners := []int64{0xb3634b85, 0x25350e5c}
	bases := []int64{0xf910bc27, 0x6cd9e9f2, 0xb2b08393, 0xfac57990, 0x29bf0dee, 0x6a2101ee, 0xbc5bfe69, 0x87f41b44, 0xe118b47e}
	quals := []int64{0, 0xba36579a, 0x151fa137, 0xe391e9e5, 0xbce54899, 0x3fcf821a}
	stats := map[string]any{"$0xe93457ea": typed("int_array", owners), "$0x50983a95": typed("int_array", bases), "$0x592f1d24": typed("int_array", quals)}
	table := func(rows [][4]int64, kind string) any {
		tab := map[string]any{}
		for j, key := range []string{"$0x92f37a48", "$0x4d20ff5b", "$0x46be9d78", "$0x450ce2f0"} {
			col := make([]int64, len(rows))
			for i, r := range rows {
				col[i] = r[j]
			}
			ty := "int_array"
			if j == 3 {
				ty = kind
			}
			tab[key] = typed(ty, col)
		}
		return tab
	}
	var money, fitness [][4]int64
	var inv, attrs []any
	phys := map[string]any{}
	for i, who := range []string{"Lucia", "Jason"} {
		o, _ := resolveStatOwner(who)
		wallet := int64(146)
		if i == 1 {
			wallet = 9999
		}
		for b, v := range []int64{10, wallet, 5, 15 + wallet} {
			money = append(money, [4]int64{int64(b), 0, int64(i), v})
		}
		for q := 1; q <= 3; q++ {
			for j, v := range []int64{1, 2, 1} {
				fitness = append(fitness, [4]int64{int64(4 + j), int64(q), int64(i), v})
			}
		}
		a := make([]int64, 36)
		for j, q := range []int64{4, 5} {
			n := int64(70 + i + j)
			idx := 1 + 2*j
			a[idx], a[idx+30] = n, n
			for _, b := range []int64{7, 8} {
				fitness = append(fitness, [4]int64{b, q, int64(i), n})
			}
		}
		attrs = append(attrs, map[string]any{"$0xacec22be": map[string]any{"$data": o.ped}, "$0x749dbb9e": typed("int_array", a)})
		h := int64(0xd058819f)
		if i == 1 {
			h = 0x072b3ff4
		}
		phys[o.physique] = map[string]any{"$0xcd1245e5": h, "$0x2c4379f2": 1, "$0x381bd0ae": 1, "$0xd3de8c6b": 1, "$0xbbacaf36": 25, "$0x168792d9": 33}
		root := int64(100 + i*100)
		child := root + 1
		primary := map[string]any{"$0xb4bfeab1": typed("int64_array", []int64{root, child}), "$0xc5730137": typed("int_array", []int64{0, 0}), "$0xbe8e255c": typed("int_array", []int64{0xed7f9a66, 0x7c407083}), "$0x12ae4287": typed("int_array", []int64{0x58dd14da, 0xf8248dc6}), "$0xe3fead7a": typed("int64_array", []int64{1, wallet})}
		inv = append(inv, map[string]any{"$0x3e226822": int64(int32(o.inventory)), "$0xfc8f2620": primary, "$0xd558e4da": typed("int64_array", []int64{root}), "$0xabb1e011": typed("int_array", []int64{1, 17})})
	}
	stats["$0x97232209"] = table(money, "int64_array")
	stats[statFitnessTable] = table(fitness, "int_array")
	ids := []uint32{ownerStatsBlock, walletInvBlock, statAttrsBlock, statWorkoutBlock}
	nodes := []any{stats, map[string]any{"$0x789bdd41": inv}, map[string]any{"$0xdad204f6": attrs}, map[string]any{"$0x45a134ec": phys}}
	b := make([]byte, 96)
	copy(b, "JSAV")
	put := binary.LittleEndian.PutUint32
	put(b[4:], 3)
	put(b[8:], 3)
	put(b[12:], 1)
	for i, id := range ids {
		wrapper := "$0x7a47cb05"
		sep := ",\r\n"
		if i == 0 {
			sep = "{\"CodeSaveBlocks\":[\r\n"
		}
		if i == 3 {
			sep = "],\r\n\"ScriptSaveBlocks\":[\r\n"
			wrapper = "$0x24d043f2"
		}
		b = append(b, sep...)
		raw, e := json.Marshal(map[string]any{wrapper: map[string]any{fmt.Sprintf("$0x%08x", id): nodes[i]}})
		if e != nil {
			t.Fatal(e)
		}
		at := 16 + 20*i
		put(b[at:], id)
		put(b[at+4:], 1)
		put(b[at+12:], uint32(len(b)))
		put(b[at+16:], uint32(len(raw)))
		b = append(b, raw...)
	}
	b = append(b, "]\r\n}"...)
	b = append(b, make([]byte, 16-len(b)%16)...)
	s, e := parseStory(b)
	if e != nil {
		t.Fatal(e)
	}
	return s
}

func TestCompanionWalletTargetsOwnerAndMirrors(t *testing.T) {
	s := walletTestFixture(t)
	fs, w := walletFields(s)
	if len(w) != 0 || *fs[0].Lucia != 146 || *fs[0].Jason != 9999 {
		t.Fatalf("wallets: %v %v", fs, w)
	}
	if err := fs[0].Write(s, "Lucia", 9999); err != nil {
		t.Fatal(err)
	}
	out, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	s, e = parseStory(out)
	if e != nil {
		t.Fatal(e)
	}
	fs, w = walletFields(s)
	if len(w) != 0 || *fs[0].Lucia != 9999 || *fs[0].Jason != 9999 {
		t.Fatalf("reopened wallet: %v", w)
	}
	tab, e := readStatTable(s, "$0x97232209", "int64_array")
	if e != nil {
		t.Fatal(e)
	}
	for _, owner := range []uint32{0xb3634b85, 0x25350e5c} {
		for key, want := range map[uint32]int64{0xfac57990: 10014, 0xb2b08393: 5, 0xf910bc27: 10} {
			c, e := tab.lookup(key, 0, owner)
			if e != nil || c.value != want {
				t.Fatalf("scope %08x/%08x: %v %v", owner, key, c, e)
			}
		}
	}
	if err := fs[0].Write(s, "Lucia", 20001); err == nil {
		t.Fatal("accepted over-limit pocket value")
	}
	before, _ := s.bytes()
	if e := fs[0].Write(s, "Lucia", 9999); e != nil {
		t.Fatal(e)
	}
	after, _ := s.bytes()
	if !bytes.Equal(before, after) {
		t.Fatal("reapplying an equal wallet changed bytes")
	}
}
func TestCompanionFitnessScopedUpdates(t *testing.T) {
	s := walletTestFixture(t)
	fields, w := statFields(s)
	if len(w) != 0 || len(fields) != 5 {
		t.Fatalf("workout fields: %v %v", fields, w)
	}
	for _, f := range fields {
		var want int64 = 4
		if f.Group == "Meter capacities" {
			want = 98
		}
		if err := f.Write(s, "Lucia", want); err != nil {
			t.Fatal(err)
		}
	}
	out, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	s, e = parseStory(out)
	if e != nil {
		t.Fatal(e)
	}
	fields, w = statFields(s)
	if len(w) != 0 {
		t.Fatalf("fitness readback: %v", w)
	}
	before, _ := statFields(walletTestFixture(t))
	for i, f := range fields {
		var v int64 = 4
		if f.Group == "Meter capacities" {
			v = 98
		}
		if *f.Lucia != v || *f.Jason != *before[i].Jason {
			t.Fatalf("%s: foreign owner or incorrect readback", f.Name)
		}
	}
	o, _ := resolveStatOwner("Lucia")
	tab, _ := readStatTable(s, statFitnessTable, "int_array")
	for _, skill := range pairedWorkouts[1:] {
		p, _ := statInt(s, statWorkoutBlock, "$0x45a134ec", o.physique, skill.progressKey)
		ups, _ := tab.lookup(0x6a2101ee, skill.qualifier, o.hash)
		downs, _ := tab.lookup(0xbc5bfe69, skill.qualifier, o.hash)
		if p.value != 0 || ups.value != 4 || downs.value != 1 {
			t.Fatalf("progression: %v, %v, %v", p, ups, downs)
		}
	}
}
func TestCompanionRejectsCashDisagreementAndSkipsAmbiguousDonor(t *testing.T) {
	s := walletTestFixture(t)
	w, _ := walletFields(s)
	o, _ := resolveStatOwner("Lucia")
	c, _ := walletStack(s, o)
	if e := s.Set(int64(147), c.path...); e != nil {
		t.Fatal(e)
	}
	if e := w[0].Write(s, "Lucia", 200); e == nil {
		t.Fatal("accepted inconsistent wallet")
	}
	if e := s.Set(int64(2), statWorkoutBlock, "$0x45a134ec", "$0x6e3c5198", "$0x2c4379f2"); e != nil {
		t.Fatal(e)
	}
	f, notes := statFields(s)
	if !f[0].SkipCopy || !f[0].Reapply || len(notes) == 0 {
		t.Fatal("ambiguous Strength donor was eligible for bulk copy")
	}
	if e := f[0].Write(s, "Jason", 3); e != nil {
		t.Fatal(e)
	}
	f, _ = statFields(s)
	if f[0].SkipCopy || f[0].Reapply || *f[0].Jason != 3 {
		t.Fatal("manual strength repair did not reconcile records")
	}
}

func TestCompanionReapplyRecipientOnlyHistory(t *testing.T) {
	s := walletTestFixture(t)
	owner, _ := resolveStatOwner("Lucia")
	table, e := readStatTable(s, statFitnessTable, "int_array")
	if e != nil {
		t.Fatal(e)
	}
	ups, e := table.lookup(0x6a2101ee, pairedWorkouts[2].qualifier, owner.hash)
	if e != nil {
		t.Fatal(e)
	}
	if e = s.Set(int64(1), ups.path...); e != nil {
		t.Fatal(e)
	}
	fs, _ := statFields(s)
	f := fs[2]
	if !f.Reapply || f.SkipCopy {
		t.Fatal("repair only on Lucia should leave Jason eligible")
	}
	if err := f.Write(s, "Lucia", *f.Lucia); err != nil {
		t.Fatal(err)
	}
	fs, _ = statFields(s)
	if fs[2].Reapply {
		t.Fatal("same-tier Focus repair failed")
	}
}

// Optional replay of the user's starting snapshot; external saves never enter the release.
func TestCompanionVerifiedCashSnapshot(t *testing.T) {
	path := os.Getenv("GTA_146_SARC")
	if path == "" {
		t.Skip("set GTA_146_SARC to the supplied $146 manual save")
	}
	b, e := os.ReadFile(path)
	if e != nil {
		t.Fatal(e)
	}
	s, e := parseStory(b)
	if e != nil {
		t.Fatal(e)
	}
	w, notes := walletFields(s)
	if len(notes) != 0 || w[0].Jason == nil || w[0].Lucia == nil || *w[0].Jason != 9999 || *w[0].Lucia != 146 {
		t.Fatalf("snapshot wallet: %v %v", w, notes)
	}
	fs, notes := statFields(s)
	if len(fs) != 5 {
		t.Fatalf("fitness field count %d", len(fs))
	}
	for _, f := range fs {
		if f.Lucia == nil || f.Jason == nil {
			t.Fatalf("missing %s (%v)", f.Name, notes)
		}
		t.Logf("%s: Jason %d, Lucia %d", f.Name, *f.Jason, *f.Lucia)
	}
	if e = w[0].Write(s, "Lucia", 9999); e != nil {
		t.Fatal(e)
	}
	out, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	re, e := parseStory(out)
	if e != nil {
		t.Fatal(e)
	}
	fields, notes := walletFields(re)
	if len(notes) != 0 || *fields[0].Lucia != 9999 || *fields[0].Jason != 9999 {
		t.Fatal("snapshot roundtrip failed")
	}
	for _, block := range re.blocks {
		if block.id != walletInvBlock && block.id != ownerStatsBlock && !bytes.Equal(block.raw, s.index[block.id].raw) {
			t.Fatalf("unexpected block %08x", block.id)
		}
	}
}

func TestAllocatedWalletBoundsMatchNative(t *testing.T) {
	s := walletTestFixture(t)
	fs, _ := walletFields(s)
	f := fs[0]
	if f.Min != 1 || f.Max != 20000 {
		t.Fatalf("wallet bounds %d–%d", f.Min, f.Max)
	}
	for _, who := range []string{"Jason", "Lucia"} {
		before, _ := s.bytes()
		if e := f.Write(s, who, 0); e == nil {
			t.Fatalf("%s accepted zero for allocated wallet", who)
		}
		after, _ := s.bytes()
		if !bytes.Equal(before, after) {
			t.Fatalf("rejected %s wallet edit changed file", who)
		}
		for _, n := range []int64{1, 20000} {
			if e := f.Write(s, who, n); e != nil {
				t.Fatal(e)
			}
		}
	}
}
func TestWorkoutWarnsBothMismatchesForSpecificOwner(t *testing.T) {
	s := walletTestFixture(t)
	who, _ := resolveStatOwner("Lucia")
	table, e := readStatTable(s, statFitnessTable, "int_array")
	if e != nil {
		t.Fatal(e)
	}
	spec := pairedWorkouts[2]
	tier, e := statInt(s, statWorkoutBlock, "$0x45a134ec", who.physique, spec.tierKey)
	if e != nil {
		t.Fatal(e)
	}
	cur, e := table.lookup(0x29bf0dee, spec.qualifier, who.hash)
	if e != nil {
		t.Fatal(e)
	}
	ups, e := table.lookup(0x6a2101ee, spec.qualifier, who.hash)
	if e != nil {
		t.Fatal(e)
	}
	if e = s.Set((tier.value+1)%4, cur.path...); e != nil {
		t.Fatal(e)
	}
	if e = s.Set(int64(12), ups.path...); e != nil {
		t.Fatal(e)
	}
	f, _ := statFields(s)
	focus := f[2]
	if focus.RepairOwners["Jason"] || !focus.RepairOwners["Lucia"] || !strings.Contains(focus.Note, "current-level statistic") || !strings.Contains(focus.Note, "history") {
		t.Fatalf("incorrect repair indication: %+v", focus)
	}
	if e = focus.Write(s, "Lucia", *focus.Lucia); e != nil {
		t.Fatal(e)
	}
	fs, _ := statFields(s)
	if fs[2].Reapply {
		t.Fatal("remaining warning after repair")
	}
}
