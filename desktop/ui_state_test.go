package main

import "testing"

func TestManualQueueKeepsOtherSlotsAndSupportsExplicitReapply(t *testing.T) {
	j, l := int64(2), int64(4)
	f := Field{ID: "strength", Group: "Workouts", Name: "Strength", Jason: &j, Lucia: &l, Min: 1, Max: 4, Reapply: true, RepairOwners: map[string]bool{"Jason": true}}
	a := uiEditor{slot: manualSlot, queue: make(map[uiChangeKey]uiDraft)}
	a.queueValue(f, "Jason", j, true)
	if got := a.display(f, "Jason"); got != "2 (reapply)" {
		t.Fatalf("repair preview = %q", got)
	}
	a.queueValue(f, "Lucia", l, true)
	if len(a.queue) != 1 {
		t.Fatalf("unchanged Lucia also queued")
	}
	a.slot = autoSlot
	a.queueValue(f, "Jason", 3, false)
	if got := a.display(f, "Jason"); got != "2 → 3" {
		t.Fatalf("manual edit preview = %q", got)
	}
	a.slot = manualSlot
	a.queueValue(f, "Jason", j, false)
	if len(a.queue) != 1 {
		t.Fatalf("reverting manual slot also removed the other slot")
	}
	rows := a.orderedDrafts()
	if got := rows[0].Change; got != (Change{autoSlot, "strength", "Jason", 3}) {
		t.Fatalf("remaining edit = %#v", got)
	}
}

func TestUpgradeCountFollowsQueuedRepairsAndGroups(t *testing.T) {
	j, l := int64(3), int64(1)
	f := Field{ID: "strength", Jason: &j, Lucia: &l, Min: 1, Max: 4, SkipCopy: true, Reapply: true, RepairOwners: map[string]bool{"Jason": true}, Write: func(*Story, string, int64) error { return nil }}
	a := uiEditor{slot: manualSlot, queue: make(map[uiChangeKey]uiDraft), view: []Field{f}}
	if v := a.visibleUpgrades(); len(v) != 0 {
		t.Fatal("uncorrected donor offered by copy")
	}
	a.queueValue(f, "Jason", 4, true)
	got := a.visibleUpgrades()
	if len(got) != 1 || got[0] != (Change{Slot: manualSlot, ID: "strength", Who: "Lucia", Value: 4}) {
		t.Fatal(got)
	}
	a.queueValue(f, "Lucia", 4, false)
	if v := a.visibleUpgrades(); len(v) != 0 {
		t.Fatal("already-queued recipient still offered")
	}
	a.slot = autoSlot
	if v := a.visibleUpgrades(); len(v) != 0 {
		t.Fatal("borrowed a donor repair from another slot")
	}
}
