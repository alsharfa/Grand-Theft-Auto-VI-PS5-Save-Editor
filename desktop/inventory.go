package main

import (
	"bytes"
	_ "embed"
	"fmt"
	"math"
	"sort"
	"strconv"
	"strings"
)

//go:embed inventory_labels.tsv
var inventoryLabelsText string

type invLabel struct{ domain, name string }

var inventoryLabels = func() map[uint32]invLabel {
	m := map[uint32]invLabel{}
	for _, line := range strings.Split(strings.TrimSpace(inventoryLabelsText), "\n") {
		p := strings.SplitN(line, "\t", 3)
		if len(p) == 3 {
			n, e := strconv.ParseUint(p[0], 16, 32)
			if e == nil {
				m[uint32(n)] = invLabel{p[1], p[2]}
			}
		}
	}
	return m
}()

const invBlock uint32 = 0xd3f59a5e
const invGroups = "$0x789bdd41"
const invGUID = "$0xb4bfeab1"
const invParent = "$0xc5730137"
const invTag = "$0xbe8e255c"
const invSlot = "$0x12ae4287"
const invQty = "$0xe3fead7a"
const invReg = "$0xd558e4da"
const invIndex = "$0xabb1e011"

var invTables = []string{"$0xfc8f2620", "$0x6ebbccb1", "$0xc500ddf4", "$0x9098d12e", "$0x1085013f"}

type invRow struct {
	table, idx       int
	tag, slot        uint32
	uid, parent, qty int64
}
type invOwner struct {
	group             int
	code              uint32
	obj               map[string]any
	regs              []any
	rows              []invRow
	byGUID            map[int64]invRow
	actor, body, arms int64
}
type invEntry struct {
	group, label, id string
	tag, slot        uint32
	qty, min, max    int64
	row              invRow
	weapon           bool
}
type invPair struct {
	owners  map[string]*invOwner
	entries map[string]map[string]invEntry
	notes   []string
}

func invArray(obj map[string]any, k string) ([]any, error) {
	v, ok := obj[k]
	if !ok {
		return nil, fmt.Errorf("missing inventory column %s", k)
	}
	if a, ok := v.([]any); ok {
		return a, nil
	}
	m, ok := v.(map[string]any)
	if !ok {
		return nil, fmt.Errorf("unexpected column %s", k)
	}
	if _, yes := m["$content"].(string); !yes {
		return nil, fmt.Errorf("untyped inventory column %s", k)
	}
	data, present := m["$data"]
	if !present {
		return []any{}, nil
	}
	a, ok := data.([]any)
	if !ok {
		return nil, fmt.Errorf("invalid column %s", k)
	}
	return a, nil
}
func invIntegers(obj map[string]any, k string) ([]int64, error) {
	a, e := invArray(obj, k)
	if e != nil {
		return nil, e
	}
	out := make([]int64, len(a))
	for i, v := range a {
		n, yes := v.(int64)
		if !yes {
			return nil, fmt.Errorf("invalid integer in inventory column %s", k)
		}
		out[i] = n
	}
	return out, nil
}
func invNumericColumn(obj map[string]any, key, kind string) ([]int64, error) {
	col, ok := obj[key].(map[string]any)
	if !ok || col["$content"] != kind {
		return nil, fmt.Errorf("unsupported inventory column type for %s; expected %s", key, kind)
	}
	return invIntegers(obj, key)
}
func invBuildOwner(obj map[string]any, idx int, code uint32) (*invOwner, error) {
	reg, e := invNumericColumn(obj, invReg, "int64_array")
	if e != nil {
		return nil, e
	}
	seenReg := map[int64]bool{}
	for _, v := range reg {
		if seenReg[v] {
			return nil, fmt.Errorf("duplicate parent registration")
		}
		seenReg[v] = true
	}
	regs, _ := invArray(obj, invReg)
	index, e := invNumericColumn(obj, invIndex, "int_array")
	if e != nil {
		return nil, e
	}
	active := map[int64]bool{}
	for _, n := range index {
		if active[n] {
			return nil, fmt.Errorf("duplicate inventory registration")
		}
		active[n] = true
	}
	owner := &invOwner{group: idx, code: code, obj: obj, regs: regs, byGUID: map[int64]invRow{}}
	for ti, tk := range invTables {
		tbl, ok := obj[tk].(map[string]any)
		if !ok {
			return nil, fmt.Errorf("missing inventory table")
		}
		cols := make([][]int64, 5)
		for j, key := range []string{invGUID, invParent, invTag, invSlot, invQty} {
			kind := "int_array"
			if key == invGUID || key == invQty {
				kind = "int64_array"
			}
			cols[j], e = invNumericColumn(tbl, key, kind)
			if e != nil {
				return nil, fmt.Errorf("inventory table %d: %w", ti+1, e)
			}
			if len(cols[j]) != len(cols[0]) {
				return nil, fmt.Errorf("mismatched inventory columns in table %d", ti+1)
			}
		}
		for i, id := range cols[0] {
			p := cols[1][i]
			if id <= 0 || p < 0 || p >= int64(len(reg)) || !active[int64(i*16+ti+1)] {
				return nil, fmt.Errorf("invalid or unregistered inventory row")
			}
			if _, dup := owner.byGUID[id]; dup {
				return nil, fmt.Errorf("duplicate inventory identity")
			}
			if cols[2][i] < math.MinInt32 || cols[2][i] > math.MaxUint32 || cols[3][i] < math.MinInt32 || cols[3][i] > math.MaxUint32 {
				return nil, fmt.Errorf("out-of-range inventory item or slot identifier")
			}
			r := invRow{ti, i, uint32(cols[2][i]), uint32(cols[3][i]), id, reg[p], cols[4][i]}
			owner.rows = append(owner.rows, r)
			owner.byGUID[id] = r
		}
	}
	if len(owner.rows) != len(index) {
		return nil, fmt.Errorf("unresolved inventory registration")
	}
	targets := []struct {
		tag, slot uint32
		into      *int64
	}{{0x48c58e62, 0xa1212100, &owner.body}, {0x4f31c2d3, map[uint32]uint32{0xc0000002: 0xdea71bfa, 0xc0000003: 0xd07c7f8d}[code], &owner.actor}, {0x7a2bba25, 0x5ff915fb, &owner.arms}}
	for i, target := range targets {
		for _, r := range owner.rows {
			if r.tag != target.tag || r.slot != target.slot {
				continue
			}
			match := i == 0 && r.parent == r.uid || i == 1 && r.parent == owner.body || i == 2 && r.parent == owner.actor
			if !match {
				continue
			}
			if *target.into != 0 {
				return nil, fmt.Errorf("ambiguous character inventory root")
			}
			*target.into = r.uid
		}
		if *target.into == 0 && i != 2 {
			return nil, fmt.Errorf("character inventory root missing")
		}
	}
	return owner, nil
}

// Limits of numeric fields exposed by the full editor's supplies reader. Some
// pocket stacks have smaller limits than the generic recovery supplies.
var invPocketLimits = map[uint32]int64{
	0x11b52f05: 99, 0x3c9c3511: 99, 0x86c4f67d: 99, 0xdbeca8c0: 99,
	0xa1de5a95: 99, 0x2c9435b6: 99, 0x3adcab33: 99, 0x98c9086d: 9,
	0xbfd0c5c4: 3, 0x38586be1: 99, 0x06210773: 99, 0x2d06662e: 99,
	// HashOnly(1) pocket records in the native supplies catalog.
	0x09d9f1b2: 1, 0x0b3a759b: 1, 0x104bdbd5: 1, 0x19011128: 1,
	0x1ac57209: 1, 0x1c9df479: 1, 0x22a3b2f9: 1, 0x2e0bba15: 1,
	0x32f543e8: 1, 0x35f3a724: 1, 0x364d2918: 1, 0x37ea4efa: 1,
	0x45a7ea75: 1, 0x48287e02: 1, 0x48efcd1c: 1, 0x4b390423: 1,
	0x51f0e05f: 1, 0x53348466: 1, 0x58818a33: 1, 0xa8c93e54: 1,
	0xb34045a8: 1, 0xb39fc53f: 1, 0xbd7cd441: 1, 0xc21ee365: 1,
	0xdfeb1efd: 1, 0xead810ee: 1, 0xeda94909: 1, 0xeebcbca0: 1,
	0xf19f1fbd: 1, 0xfc805827: 1, 0xfca95751: 1, 0xff7bbb76: 1,
	0xffeeed94: 1,
}

const invCouponTag = uint32(0xac012f8a)
const invCouponSlot = uint32(0x8966f3aa)
const invCommodityTag = uint32(0xadd53a2d)
const invCommoditySlot = uint32(0x5e21b84f)

func invEntries(o *invOwner) map[string]invEntry {
	out := map[string]invEntry{}
	amb := map[string]bool{}
	seenIDs := map[string]bool{}
	var weaponOwners []int64
	if weaponTable, ok := o.obj[invTables[2]].(map[string]any); ok {
		weaponOwners, _ = invNumericColumn(weaponTable, "$0xce559722", "int_array")
	}
	for _, r := range o.rows {
		label, known := inventoryLabels[r.tag]
		it := invEntry{label: label.name, tag: r.tag, slot: r.slot, qty: r.qty, min: 1, row: r}
		switch {
		case r.table == 0 && r.parent == o.actor && r.slot == 0xb0117842 && label.domain == "ammo":
			it.group = "Ammunition"
			it.min, it.max = 0, 9999
		case r.table == 0 && r.parent == o.actor && r.slot == 0xdfb35a06 && known && label.domain == "item":
			it.group = "Pocket supplies"
			it.max = invPocketLimits[r.tag]
			if it.max == 0 {
				// The item dictionary supplies a name, but no amount for
				// this slot. Only this owner’s established stack can be reduced.
				it.max = min(r.qty, int64(math.MaxInt32))
			}
		case r.table == 0 && r.parent == o.actor && r.slot == invCouponSlot && r.tag == invCouponTag && r.qty == 1:
			it.group, it.label, it.max = "Coupons", "Coupon (0xAC012F8A)", 1
		case r.table == 0 && r.parent == o.actor && r.slot == invCommoditySlot && r.tag == invCommodityTag && r.qty == 1:
			it.group, it.label, it.max = "Carried items", "Carried commodity (0xADD53A2D)", 1
		case r.table == 0 && r.parent == o.actor && r.slot == 0xc4de1c03 && label.domain == "item":
			it.group = "Tools"
			it.max = 1
		case r.table == 2 && (r.parent == o.actor || o.arms != 0 && r.parent == o.arms) && label.domain == "spec" && r.qty == 1:
			// A weapon may sit in a player's container while another entity
			// holds it. Only personal records contribute to the ownership row.
			if r.idx >= len(weaponOwners) || weaponOwners[r.idx] != 0 && uint32(weaponOwners[r.idx]) != o.code {
				continue
			}
			it.group = "Weapons and gear"
			it.weapon = true
			it.max = 1
		default:
			continue
		}
		if it.weapon {
			it.id = fmt.Sprintf("weapon-%08x", r.tag)
		} else {
			it.id = fmt.Sprintf("item-%08x-%08x", r.tag, r.slot)
		}
		// An invalid second row still makes the corresponding stack ambiguous.
		if !it.weapon && seenIDs[it.id] {
			amb[it.id] = true
			continue
		}
		seenIDs[it.id] = true
		if verifiedInvCeiling(it) > 0 && r.qty <= math.MaxInt32 {
			it.max = max(it.max, r.qty)
		}
		if r.qty < it.min || r.qty > it.max {
			continue
		}
		if prev, found := out[it.id]; found {
			if it.weapon {
				// One owned model is sufficient. Prefer the stored model when it also has equipped copies.
				if prev.slot == 0x7a78c04d || r.slot != 0x7a78c04d {
					continue
				}
			}
		}
		out[it.id] = it
	}
	for id := range amb {
		delete(out, id)
	}
	return out
}

// The native writer extends a known numeric stack's normal ceiling to its
// pre-existing value for that owner. Other characters retain their own limit.
func verifiedInvCeiling(it invEntry) int64 {
	if it.group == "Ammunition" {
		return 9999
	}
	if it.group == "Pocket supplies" {
		return invPocketLimits[it.tag]
	}
	return 0
}
func invRange(p *invPair, who, id string) fieldRange {
	current, exists := p.entries[who][id]
	donor := p.entries[invOther(who)][id]
	if !exists {
		maxValue := donor.max
		if ordinary := verifiedInvCeiling(donor); ordinary > 0 {
			maxValue = ordinary
		}
		return fieldRange{Min: donor.min, Max: maxValue}
	}
	return fieldRange{Min: current.min, Max: current.max}
}
func readInvPair(s *Story) (*invPair, error) {
	groupCount, e := statSize(s, invBlock, invGroups)
	if e != nil {
		return nil, e
	}
	p := &invPair{owners: map[string]*invOwner{}, entries: map[string]map[string]invEntry{}}
	seen := map[string]bool{}
	failures := map[string]string{}
	for i := 0; i < groupCount; i++ {
		rawOwner, err := s.Get(invBlock, invGroups, i, "$0x3e226822")
		n, ok := rawOwner.(int64)
		if err != nil || !ok {
			return nil, fmt.Errorf("invalid inventory owner")
		}
		who := ""
		switch {
		case statHash(n, 0xc0000002):
			who = "Lucia"
		case statHash(n, 0xc0000003):
			who = "Jason"
		default:
			continue
		}
		if seen[who] {
			delete(p.owners, who)
			delete(p.entries, who)
			failures[who] = "duplicate character owner"
			continue
		}
		seen[who] = true
		x, err := s.Get(invBlock, invGroups, i)
		if err != nil {
			failures[who] = err.Error()
			continue
		}
		g, ok := x.(map[string]any)
		if !ok {
			failures[who] = "invalid inventory group"
			continue
		}
		o, err := invBuildOwner(g, i, uint32(n))
		if err != nil {
			failures[who] = err.Error()
			continue
		}
		p.owners[who] = o
		p.entries[who] = invEntries(o)
	}
	for _, who := range []string{"Jason", "Lucia"} {
		if own := p.owners[who]; own != nil {
			if own.arms == 0 {
				p.notes = append(p.notes, who+"’s personal weapon container is absent. Existing personal pocket and ammo rows can still be edited.")
			}
			continue
		}
		why := failures[who]
		if why == "" {
			why = "character inventory is absent"
		}
		p.notes = append(p.notes, who+" inventory unavailable: "+why)
	}
	if len(p.owners) == 0 {
		return nil, fmt.Errorf("%s", strings.Join(p.notes, "; "))
	}
	return p, nil
}
func invOneIndex(nums []any, value int64) int {
	idx := -1
	for i, v := range nums {
		if n, ok := v.(int64); ok && n == value {
			if idx >= 0 {
				return -1
			}
			idx = i
		}
	}
	return idx
}
func invOther(w string) string {
	if w == "Lucia" {
		return "Jason"
	}
	return "Lucia"
}
func allowedInvAppend(p *invPair, from, to string, it invEntry) bool {
	a, b := p.owners[from], p.owners[to]
	if a == nil || b == nil {
		return false
	}
	r := it.row
	if it.group == "Coupons" || it.group == "Carried items" || it.group == "Pocket supplies" && verifiedInvCeiling(it) == 0 {
		return false
	}
	for _, row := range b.rows {
		// An unrecognized or duplicate matching row must never turn into a new grant.
		if row.table == r.table && row.tag == r.tag && (it.weapon || row.slot == r.slot && row.parent == b.actor) {
			return false
		}
	}
	if invOneIndex(a.regs, r.uid) >= 0 {
		return false
	}
	destParent := b.actor
	if it.weapon {
		destParent = b.arms
	}
	if invOneIndex(b.regs, destParent) < 0 {
		return false
	}
	if !it.weapon {
		return r.parent == a.actor
	}
	// The recorded throwable is a single owner-bound row in an exclusive slot.
	// Compound presets and weapons held by another game entity need other references.
	if b.arms == 0 || r.tag != 0x517ab3f0 || r.slot != 0x1d2757a5 || r.parent != a.arms {
		return false
	}
	for _, row := range b.rows {
		if row.slot == r.slot && row.parent == b.arms {
			return false
		}
	}
	tab := a.obj[invTables[2]].(map[string]any)
	for col, want := range map[string]int64{"$0xce559722": int64(a.code), "$0x37cd3fc1": 0, "$0xc0251e62": 4294967295} {
		nums, e := invIntegers(tab, col)
		if e != nil || r.idx >= len(nums) || nums[r.idx] != want {
			return false
		}
	}
	return true
}
func inventoryFields(s *Story) ([]Field, []string) {
	p, e := readInvPair(s)
	if e != nil {
		return nil, []string{"Character inventories unavailable: " + e.Error()}
	}
	names := map[string]invEntry{}
	for _, who := range []string{"Jason", "Lucia"} {
		for id, it := range p.entries[who] {
			names[id] = it
		}
	}
	ids := make([]string, 0, len(names))
	for id := range names {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	var f []Field
	for _, id := range ids {
		it := names[id]
		field := Field{ID: "inv-" + id, Group: it.group, Name: it.label, Min: it.min, Max: it.max}
		var fieldNotes []string
		writable := false
		if it.group == "Carried items" {
			fieldNotes = append(fieldNotes, "Existing personal carried-commodity record. Its display name and grants are unverified.")
		}
		if it.group == "Coupons" {
			fieldNotes = append(fieldNotes, "Recorded in this character’s coupon slot. The reward and cross-character grant are unverified.")
		}
		if it.group == "Pocket supplies" && verifiedInvCeiling(it) == 0 {
			fieldNotes = append(fieldNotes, "This pocket item has no cataloged quantity limit. Existing stacks can be reduced from each character’s recorded quantity.")
		}
		if it.group == "Ammunition" {
			fieldNotes = append(fieldNotes, "Stored rounds. The full editor supports 0–9,999; gameplay may enforce a lower limit.")
		}
		if it.weapon {
			fieldNotes = append(fieldNotes, "1 = owned. Equipped variants keep their original assignments.")
		}
		for _, who := range []string{"Jason", "Lucia"} {
			op := invOther(who)
			v, ok := p.entries[who][id]
			var ptr *int64
			if ok {
				n := v.qty
				ptr = &n
				if v.max > field.Max {
					field.Max = v.max
				}
				if !it.weapon && field.Max > 1 {
					writable = true
				}
			} else if donor, found := p.entries[op][id]; found && allowedInvAppend(p, op, who, donor) {
				n := int64(0)
				ptr = &n
				writable = true
				fieldNotes = append(fieldNotes, "Missing on "+who+". Adding creates a registered item with its own save ID.")
			}
			if who == "Jason" {
				field.Jason = ptr
			} else {
				field.Lucia = ptr
			}
		}
		if writable {
			bounds := map[string]fieldRange{}
			for _, who := range []string{"Jason", "Lucia"} {
				if amount(field, who) == nil {
					continue
				}
				bounds[who] = invRange(p, who, id)
			}
			for _, limit := range bounds {
				if limit.Min != field.Min || limit.Max != field.Max {
					field.Limits = bounds
					break
				}
			}
			if normal := verifiedInvCeiling(it); normal > 0 && field.Max > normal {
				fieldNotes = append(fieldNotes, fmt.Sprintf("Existing above-range stacks can be reduced within their own saved limit. The ordinary maximum is %d.", normal))
			}
			key := id
			field.Write = func(s *Story, who string, n int64) error { return invWrite(s, who, key, n) }
		}
		field.Note = strings.Join(fieldNotes, " ")
		f = append(f, field)
	}
	var notes = append([]string{"Weapon ownership counts each model once. Equipped copies, attachments and identity-specific clothes keep their character assignments."}, p.notes...)
	outfitRows, outfitNotes := compareOutfitSlots(p)
	clothes, clothesNotes := clothingFields(p)
	trunks, trunkNotes := vehicleStorageFields(p)
	f = append(f, trunks...)
	notes = append(notes, trunkNotes...)
	f = append(f, outfitRows...)
	notes = append(notes, inventoryOmissions(p)...)
	return append(f, clothes...), append(append(notes, outfitNotes...), clothesNotes...)
}

// Report untransferred personal items from this story, so an absent supported
// field cannot be mistaken for a complete copy of Jason's inventory.
func inventoryOmissions(p *invPair) []string {
	var notes, models, unknown []string
	for _, who := range []string{"Lucia", "Jason"} {
		owner := p.owners[who]
		if owner == nil {
			continue
		}
		for _, r := range owner.rows {
			parent, found := owner.byGUID[r.parent]
			if r.table == 0 && r.slot == 0xd140c7b7 && found && parent.tag == 0x7b3e590a && parent.slot == 0x28e5e6dc && parent.parent == owner.body {
				notes = append(notes, "Recorded safehouse storage is available for "+who+"’s inventory in Full editor → Supplies. This storage is separate from personal pocket quantities.")
				break
			}
		}
	}
	if p.owners["Jason"] == nil || p.owners["Lucia"] == nil {
		return notes
	}
	for id, e := range p.entries["Jason"] {
		if !e.weapon {
			continue
		}
		if _, owned := p.entries["Lucia"][id]; owned || allowedInvAppend(p, "Jason", "Lucia", e) {
			continue
		}
		models = append(models, fmt.Sprintf("%s (%08X)", e.label, e.tag))
	}
	for _, r := range p.owners["Jason"].rows {
		if r.table != 0 || r.parent != p.owners["Jason"].actor || r.qty != 1 {
			continue
		}
		if r.tag == invCouponTag && r.slot == invCouponSlot {
			key := fmt.Sprintf("item-%08x-%08x", r.tag, r.slot)
			if _, found := p.entries["Lucia"][key]; !found {
				notes = append(notes, "Jason owns coupon 0xAC012F8A. Its exact reward and a grant for Lucia are unverified.")
			}
			continue
		}
		label := inventoryLabels[r.tag]
		if label.name != "" && !strings.Contains(strings.ToLower(label.name), "0x") {
			continue
		}
		if invOneIndex(p.owners["Jason"].regs, r.uid) >= 0 {
			continue
		}
		present := false
		for _, to := range p.owners["Lucia"].rows {
			if to.parent == p.owners["Lucia"].actor && to.table == 0 && to.tag == r.tag && to.slot == r.slot {
				present = true
				break
			}
		}
		if present {
			continue
		}
		if e, ok := p.entries["Jason"][fmt.Sprintf("item-%08x-%08x", r.tag, r.slot)]; ok && allowedInvAppend(p, "Jason", "Lucia", e) {
			continue
		}
		unknown = append(unknown, fmt.Sprintf("0x%08X (slot 0x%08X)", r.tag, r.slot))
	}
	if len(models) > 0 {
		sort.Strings(models)
		notes = append(notes, "Models present only for Jason with no verified grant: "+strings.Join(models, ", ")+".")
	}
	if len(unknown) > 0 {
		sort.Strings(unknown)
		notes = append(notes, "Unidentified personal items present only for Jason: "+strings.Join(unknown, ", ")+". The item and slot are preserved.")
	}
	return notes
}
func invWrite(s *Story, who, id string, n int64) error {
	if who != "Jason" && who != "Lucia" {
		return fmt.Errorf("unknown inventory owner")
	}
	p, e := readInvPair(s)
	if e != nil {
		return e
	}
	other := invOther(who)
	donor, src := p.entries[other][id]
	current, exists := p.entries[who][id]
	o := p.owners[who]
	if o == nil {
		return fmt.Errorf("inventory unavailable for %s", who)
	}
	bounds := invRange(p, who, id)
	if n < bounds.Min || n > bounds.Max {
		return fmt.Errorf("%s quantity must be %d–%d", who, bounds.Min, bounds.Max)
	}
	if !exists && n == 0 && src && allowedInvAppend(p, other, who, donor) {
		return nil
	}
	if exists {
		if current.qty == n {
			return nil
		}
		r := current.row
		return s.Set(n, invBlock, invGroups, o.group, invTables[r.table], invQty, "$data", r.idx)
	}
	if !src || !allowedInvAppend(p, other, who, donor) {
		return fmt.Errorf("no supported matching inventory record")
	}
	return appendInvLeaf(s, p, other, who, donor, n)
}
func uniqueInvGUID(s *Story, base int64) (int64, error) {
	// Preserve the game's 32-bit namespace and avoid identifiers throughout the save.
	prefix := base & ^int64(0xffffffff)
	if prefix <= 0 {
		return 0, fmt.Errorf("unsupported inventory ID namespace")
	}
	for step := int64(1); step <= 65536; step++ {
		v := prefix | int64(uint32(base+step))
		str := []byte(strconv.FormatInt(v, 10))
		if bytes.Contains(s.source, str) {
			continue
		}
		present := false
		for _, b := range s.blocks {
			if bytes.Contains(b.raw, str) {
				present = true
				break
			}
		}
		if !present {
			return v, nil
		}
	}
	return 0, fmt.Errorf("unable to allocate a unique inventory ID")
}
func appendInvLeaf(s *Story, p *invPair, from, to string, it invEntry, n int64) error {
	a, b := p.owners[from], p.owners[to]
	r := it.row
	key := invTables[r.table]
	source := a.obj[key].(map[string]any)
	dst := b.obj[key].(map[string]any)
	keys := []string{invGUID, invParent, invTag, invSlot, invQty, "$0x63b44f39"}
	if it.weapon {
		keys = append(keys, "$0x4b22373a", "$0xc0251e62", "$0x73d707b5", "$0xce559722", "$0x37cd3fc1", "$0xc84eb3e9", "$0x0882cd47", "$0x590ad213")
	}
	if len(keys) != len(dst) || len(keys) != len(source) {
		return fmt.Errorf("unsupported extra fields in inventory record")
	}
	uid, e := uniqueInvGUID(s, r.uid)
	if e != nil {
		return e
	}
	parent := b.actor
	if it.weapon {
		parent = b.arms
	}
	regIdx := invOneIndex(b.regs, parent)
	if regIdx < 0 {
		return fmt.Errorf("missing destination parent")
	}
	handles, e := invArray(b.obj, invIndex)
	if e != nil {
		return e
	}
	dIDs, e := invArray(dst, invGUID)
	if e != nil {
		return e
	}
	srcIDs, e := invArray(source, invGUID)
	if e != nil {
		return e
	}
	newHandle := int64(len(dIDs)*16 + r.table + 1)
	if len(dIDs) == 0 {
		return fmt.Errorf("destination table has no typed row template")
	}
	for _, v := range handles {
		if v == newHandle {
			return fmt.Errorf("new inventory handle already registered")
		}
	}
	type edit struct {
		path []any
		v    any
	}
	edits := []edit{}
	for _, k := range keys {
		aVals, e := invArray(source, k)
		if e != nil || len(aVals) != len(srcIDs) || r.idx >= len(aVals) {
			return fmt.Errorf("invalid donor inventory column %s", k)
		}
		bVals, e := invArray(dst, k)
		if e != nil || len(bVals) != len(dIDs) {
			return fmt.Errorf("invalid destination inventory column %s", k)
		}
		path := []any{invBlock, invGroups, b.group, key, k}
		v := aVals[r.idx]
		if typed, ok := dst[k].(map[string]any); ok {
			srcTyped, ok := source[k].(map[string]any)
			if !ok || typed["$content"] != srcTyped["$content"] || typed["$data"] == nil {
				return fmt.Errorf("inventory column type mismatch")
			}
			path = append(path, "$data")
		} else if _, ok := source[k].([]any); !ok {
			return fmt.Errorf("inventory flag type mismatch")
		}
		switch k {
		case invGUID:
			v = uid
		case invParent:
			v = int64(regIdx)
		case invQty:
			v = n
		case "$0xce559722":
			v = int64(b.code)
		}
		edits = append(edits, edit{path, v})
	}
	edits = append(edits, edit{[]any{invBlock, invGroups, b.group, invIndex, "$data"}, newHandle})
	for _, ed := range edits {
		if e = s.Append(ed.v, ed.path...); e != nil {
			return e
		}
	}
	return nil
}
