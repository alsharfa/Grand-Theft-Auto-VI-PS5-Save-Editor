package main

import (
	"errors"
	"fmt"
	"regexp"
	"sort"
	"strconv"
	"strings"
)

type uiChangeKey struct{ slot, id, who string }
type uiDraft struct {
	Change
	name, group string
	saved       int64
}
type uiViewContext struct{ slot, group, field string }
type uiCellTarget struct{ slot, field, who string }

const uiAllGroups = "All groups"

type uiEditor struct {
	document      *Document
	source        string
	slots, groups []string
	slot, group   string
	fields, view  []Field
	warnings      []string
	queue         map[uiChangeKey]uiDraft
	filling       bool
	cell          uiCellTarget
}

func uiAmount(p *int64) string {
	if p == nil {
		return "Unavailable"
	}
	return strconv.FormatInt(*p, 10)
}
func (a *uiEditor) draft(f Field, who string) (int64, bool) {
	if q, ok := a.queue[uiChangeKey{a.slot, f.ID, who}]; ok {
		return q.Value, true
	}
	return 0, false
}
func (a *uiEditor) display(f Field, who string) string {
	if f.Group == wornClothesGroup {
		if name := f.WornName[who]; name != "" {
			if _, queued := a.draft(f, who); queued {
				return "Queued to unequip"
			}
			return name
		}
		if amount(f, who) != nil {
			return "Clear"
		}
	}
	value := uiAmount(amount(f, who))
	if v, ok := a.draft(f, who); ok {
		if f.RepairFor(who) && amount(f, who) != nil && v == *amount(f, who) {
			return value + " (reapply)"
		}
		return fmt.Sprintf("%s → %d", value, v)
	}
	return value
}
func (a *uiEditor) queueValue(f Field, who string, value int64, reapply bool) {
	key := uiChangeKey{a.slot, f.ID, who}
	base := amount(f, who)
	if base == nil {
		return
	}
	if value == *base && (!reapply || !f.RepairFor(who)) {
		delete(a.queue, key)
		return
	}
	name := f.Name
	if item := f.WornName[who]; item != "" {
		name += " · " + item
	}
	a.queue[key] = uiDraft{Change: Change{Slot: a.slot, ID: f.ID, Who: who, Value: value}, name: name, group: f.Group, saved: *base}
}

func (a *uiEditor) orderedDrafts() []uiDraft {
	rows := make([]uiDraft, 0, len(a.queue))
	for _, p := range a.queue {
		rows = append(rows, p)
	}
	sort.Slice(rows, func(i, j int) bool {
		left, right := rows[i], rows[j]
		if left.Slot != right.Slot {
			return left.Slot < right.Slot
		}
		if left.group != right.group {
			return left.group < right.group
		}
		if left.name != right.name {
			return left.name < right.name
		}
		if left.ID != right.ID {
			return left.ID < right.ID
		}
		return left.Who < right.Who
	})
	return rows
}

func (a *uiEditor) visibleUpgrades() []Change {
	pending := make([]Change, 0, len(a.queue))
	for _, q := range a.queue {
		pending = append(pending, q.Change)
	}
	return UpgradePlan(a.slot, a.view, pending)
}

// Install the already verified document as one operation. Do not lose the current
// document and its queue when opening a new file fails before the fields are ready.
func (a *uiEditor) useDocument(doc *Document, path string, preferred uiViewContext) error {
	slots := doc.Slots()
	if len(slots) == 0 {
		return errors.New("no supported story slots were found")
	}
	slot := slots[0]
	for _, name := range slots {
		if name == preferred.slot {
			slot = name
			break
		}
	}
	fs, notes, err := doc.Fields(slot)
	if err != nil {
		return err
	}
	a.document, a.source, a.slot, a.slots = doc, path, slot, slots
	a.fields, a.warnings = fs, notes
	a.group = preferred.group
	a.queue = make(map[uiChangeKey]uiDraft)
	a.cell = uiCellTarget{}
	return nil
}
func (a *uiEditor) updateGroups() int {
	a.groups = []string{uiAllGroups}
	found := map[string]bool{}
	selected := 0
	for _, f := range a.fields {
		if f.Group == "" || found[f.Group] {
			continue
		}
		found[f.Group] = true
		if f.Group == a.group {
			selected = len(a.groups)
		}
		a.groups = append(a.groups, f.Group)
	}
	a.group = a.groups[selected]
	return selected
}
func (a *uiEditor) selectView(preferredID string) int {
	a.view = nil
	selected := 0
	for _, f := range a.fields {
		if a.group != uiAllGroups && f.Group != a.group {
			continue
		}
		if f.ID == preferredID {
			selected = len(a.view)
		}
		a.view = append(a.view, f)
	}
	if len(a.view) == 0 {
		return -1
	}
	return selected
}

// A row-level action can use either editable owner. A double-click on a
// character column must only target an action available for that character.
func (a *uiEditor) canEditFor(f Field, who string) bool {
	base := amount(f, who)
	if f.Write == nil || base == nil {
		return false
	}
	if f.Group != wornClothesGroup {
		return true
	}
	_, queued := a.draft(f, who)
	return *base == 1 && !queued
}
func (a *uiEditor) canEditRow(f Field) bool {
	return a.canEditFor(f, "Jason") || a.canEditFor(f, "Lucia")
}

// Report-view hit testing returns the row and subitem under the pointer, which
// can differ from the list's currently selected row on a mouse notification.
func (a *uiEditor) cellTarget(item, column int) (Field, string, bool) {
	if item < 0 || item >= len(a.view) {
		a.cell = uiCellTarget{}
		return Field{}, "", false
	}
	field := a.view[item]
	who := ""
	switch column {
	case 2:
		who = "Jason"
	case 3:
		who = "Lucia"
	}
	a.cell = uiCellTarget{a.slot, field.ID, who}
	if who == "" {
		return field, who, a.canEditRow(field)
	}
	return field, who, a.canEditFor(field, who)
}
func (a *uiEditor) preferredCharacter(f Field) string {
	if a.cell.slot == a.slot && a.cell.field == f.ID && a.canEditFor(f, a.cell.who) {
		return a.cell.who
	}
	return ""
}

func uiFocusCharacter(f Field, preferred string) string {
	if preferred != "" && amount(f, preferred) != nil {
		return preferred
	}
	if f.Jason != nil {
		return "Jason"
	}
	if f.Lucia != nil {
		return "Lucia"
	}
	return ""
}

var uiIntFormat = regexp.MustCompile(`^-?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)$`)

// The full editor accepts grouped integer input, including amounts pasted
// from its displayed balances. Malformed grouping must not change the amount.
func uiFieldValue(raw string, f Field, who string) (int64, error) {
	text := strings.TrimSpace(raw)
	if f.ID == "wallet" {
		text = strings.TrimSpace(strings.TrimPrefix(text, "$"))
	}
	lo, hi := f.RangeFor(who)
	if uiIntFormat.MatchString(text) {
		n, e := strconv.ParseInt(strings.ReplaceAll(text, ",", ""), 10, 64)
		saved := amount(f, who)
		if e == nil && saved != nil && (n == *saved || (n >= lo && n <= hi)) {
			return n, nil
		}
	}
	return 0, fmt.Errorf("Enter a whole number from %d to %d for %s.", lo, hi, who)
}
func uiAllowedValues(f Field) string {
	jlo, jhi := f.RangeFor("Jason")
	llo, lhi := f.RangeFor("Lucia")
	if f.Jason != nil && f.Lucia != nil && (jlo != llo || jhi != lhi) {
		return fmt.Sprintf("Allowed: Jason %d–%d   ·   Lucia %d–%d", jlo, jhi, llo, lhi)
	}
	if f.Jason == nil {
		jlo, jhi = llo, lhi
	}
	return fmt.Sprintf("Allowed values: %d to %d", jlo, jhi)
}
