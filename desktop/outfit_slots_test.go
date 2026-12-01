package main

import (
	"os"
	"testing"
)

func TestOutfitPresenceNeedsMatchingParent(t *testing.T) {
	o := &invOwner{actor: 100, rows: []invRow{
		{table: 0, uid: 10, parent: 100, qty: 1, tag: 0x350bcc77, slot: 0x3dabbfa7},
		{table: 3, parent: 10, qty: 1, tag: 0x84e508ba, slot: 0x2d09b655},
		{table: 3, parent: 11, qty: 1, tag: 0x5a9a00a4, slot: 0x2d09b655},
	}}
	obs, e := outfitPresence(o)
	if e != nil || obs[0x84e508ba] != 1 || obs[0x5a9a00a4] != 0 {
		t.Fatal(obs, e)
	}
	o.rows = append(o.rows, o.rows[1])
	obs, e = outfitPresence(o)
	if e != nil || obs[0x84e508ba] != -1 {
		t.Fatal("ambiguous row accepted")
	}
}
func TestObservedOutfitSlots(t *testing.T) {
	path := os.Getenv("GTA_TEST_SAVE")
	if path == "" {
		t.Skip("set GTA_TEST_SAVE to the observed manual save")
	}
	b, e := os.ReadFile(path)
	if e != nil {
		t.Fatal(e)
	}
	s, e := parseStory(b)
	if e != nil {
		t.Fatal(e)
	}
	p, e := readInvPair(s)
	if e != nil {
		t.Fatal(e)
	}
	rows, _ := compareOutfitSlots(p)
	if len(rows) != 14 {
		t.Fatalf("expected 14 named slots, found %d", len(rows))
	}
	for _, r := range rows {
		want := int64(1)
		if r.Name == "Workout Wear" || r.Name == "Swimwear" {
			want = 0
		}
		if r.Jason == nil || r.Lucia == nil || *r.Jason != 1 || *r.Lucia != want || r.Write != nil {
			t.Fatal(r)
		}
	}
	if len(UpgradePlan(manualSlot, rows, nil)) != 0 {
		t.Fatal("queued unverified outfit")
	}
}
