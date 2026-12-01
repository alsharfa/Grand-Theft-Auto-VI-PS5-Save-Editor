package main

import (
	"math"
	"os"
	"path/filepath"
	"testing"
)

func TestWalletLimitsRespectEachOwnersOtherMoney(t *testing.T) {
	s := walletTestFixture(t)
	setMoney := func(who string, key uint32, amount int64) {
		t.Helper()
		o, e := resolveStatOwner(who)
		if e != nil {
			t.Fatal(e)
		}
		tab, e := readStatTable(s, "$0x97232209", "int64_array")
		if e != nil {
			t.Fatal(e)
		}
		cell, e := tab.lookup(key, 0, o.hash)
		if e != nil {
			t.Fatal(e)
		}
		if e = s.Set(amount, cell.path...); e != nil {
			t.Fatal(e)
		}
	}
	// Lucia has room for a $500 wallet. Jason's wallet and his ceiling are independent.
	setMoney("Lucia", 0xf910bc27, math.MaxInt32-505)
	setMoney("Lucia", 0xfac57990, math.MaxInt32-500+146)
	fs, notes := walletFields(s)
	if len(notes) != 0 || len(fs) != 1 {
		t.Fatalf("fields %v notes %v", len(fs), notes)
	}
	f := fs[0]
	if lo, hi := f.RangeFor("Lucia"); lo != 1 || hi != 500 {
		t.Fatalf("Lucia range = [%d,%d]", lo, hi)
	}
	if lo, hi := f.RangeFor("Jason"); lo != 1 || hi != 20000 {
		t.Fatalf("Jason range = [%d,%d]", lo, hi)
	}
	if proposed := UpgradePlan(manualSlot, fs, nil); len(proposed) != 0 {
		t.Fatal("queued an impossible transfer", proposed)
	}
	if proposed := UpgradePlan(manualSlot, fs, []Change{{manualSlot, "wallet", "Jason", 500}}); len(proposed) != 1 || proposed[0].Value != 500 {
		t.Fatal("did not offer an exact-boundary transfer")
	}
	b, e := s.bytes()
	if e != nil {
		t.Fatal(e)
	}
	src := filepath.Join(t.TempDir(), "SARC0000")
	if e = os.WriteFile(src, b, 0600); e != nil {
		t.Fatal(e)
	}
	doc, e := OpenDocument(src)
	if e != nil {
		t.Fatal(e)
	}
	target := filepath.Join(t.TempDir(), "SARC0000")
	if e = doc.Export(target, []Change{{manualSlot, "wallet", "Lucia", 501}}); e == nil {
		t.Fatal("over-limit export succeeded")
	}
	if _, e := os.Stat(target); !os.IsNotExist(e) {
		t.Fatal("failed export left output")
	}
	if e = doc.Export(target, []Change{{manualSlot, "wallet", "Lucia", 500}}); e != nil {
		t.Fatal(e)
	}
	doc, e = OpenDocument(target)
	if e != nil {
		t.Fatal(e)
	}
	found, _ := walletFields(doc.slots[manualSlot].story)
	if *found[0].Lucia != 500 || *found[0].Jason != 9999 {
		t.Fatal("wallet reread failed")
	}
}
