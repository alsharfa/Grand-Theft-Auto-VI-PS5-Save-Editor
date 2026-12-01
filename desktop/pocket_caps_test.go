package main

import (
	"bytes"
	"fmt"
	"os"
	"path/filepath"
	"testing"
)

func setPocketCell(t *testing.T, s *Story, p *invPair, who, id, column string, v int64) {
	t.Helper()
	entry, found := p.entries[who][id]
	if !found {
		t.Fatalf("%s has no %s", who, id)
	}
	row := entry.row
	if e := s.Set(v, invBlock, invGroups, p.owners[who].group, invTables[row.table], column, "$data", row.idx); e != nil {
		t.Fatal(e)
	}
}

func TestUncatalogedPocketLimitBelongsToItsOwner(t *testing.T) {
	const sourceID = "item-11b52f05-dfb35a06"
	const absentPocketTag = uint32(0x24e8ffc5) // Pantry catalog records this smoothie only in the pantry slot.
	for _, tc := range []struct {
		tag          uint32
		hasRecipient bool
		grantOne     bool
	}{
		{0x09d9f1b2, false, true}, {0x09d9f1b2, true, true},
		{absentPocketTag, false, false}, {absentPocketTag, true, false},
	} {
		t.Run(fmt.Sprintf("%x-recipient-%t", tc.tag, tc.hasRecipient), func(t *testing.T) {
			s := syntheticInv(t)
			if tc.hasRecipient {
				if err := invWrite(s, "Lucia", sourceID, 1); err != nil {
					t.Fatal(err)
				}
			}
			p, err := readInvPair(s)
			if err != nil {
				t.Fatal(err)
			}
			setPocketCell(t, s, p, "Jason", sourceID, invTag, int64(tc.tag))
			setPocketCell(t, s, p, "Jason", sourceID, invQty, 7)
			if tc.hasRecipient {
				setPocketCell(t, s, p, "Lucia", sourceID, invTag, int64(tc.tag))
			}
			id := fmt.Sprintf("item-%08x-dfb35a06", tc.tag)
			fields, _ := inventoryFields(s)
			f := findInventoryField(t, fields, "inv-"+id)
			if *f.Jason != 7 || len(UpgradePlan(manualSlot, []Field{f}, nil)) != 0 {
				t.Fatal("oversized donor created an upgrade")
			}
			if f.Lucia != nil {
				_, max := f.RangeFor("Lucia")
				if max != 1 {
					t.Fatal("recipient inherited another owner's numeric limit", max)
				}
			}
			wantVisible := tc.hasRecipient || tc.grantOne
			if (f.Lucia != nil) != wantVisible {
				t.Fatal("incorrect recipient availability")
			}
			if invWrite(s, "Lucia", id, 7) == nil {
				t.Fatal("accepted seven in Lucia's stack")
			}
			if err := invWrite(s, "Lucia", id, 1); (err == nil) != wantVisible {
				t.Fatal("wrong result for one-item grant", err)
			}
			if err := invWrite(s, "Jason", id, 4); err != nil {
				t.Fatal("failed to reduce an established stack", err)
			}
			if err := invWrite(s, "Jason", id, 5); err == nil {
				t.Fatal("reused the old stack ceiling after a reduction")
			}
		})
	}
}

func TestGoldenGloveRecipientLimitInDecodedSave(t *testing.T) {
	document, err := OpenDocument(fixturePath(t))
	if err != nil {
		t.Fatal(err)
	}
	original := document.slots[manualSlot].original
	s, err := parseStory(original)
	if err != nil {
		t.Fatal(err)
	}
	const id = "item-09d9f1b2-dfb35a06"
	p, err := readInvPair(s)
	if err != nil {
		t.Fatal(err)
	}
	if p.entries["Jason"][id].qty != 1 || p.entries["Lucia"][id].qty != 1 {
		t.Fatal("unexpected original Glove amounts")
	}
	// Reproduce a donor-only pre-existing unusual stack, with both registered owners and all other save bytes.
	setPocketCell(t, s, p, "Jason", id, invQty, 7)
	raw, err := s.bytes()
	if err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(t.TempDir(), "SARC0000")
	if err = os.WriteFile(path, raw, 0600); err != nil {
		t.Fatal(err)
	}
	doc, err := OpenDocument(path)
	if err != nil {
		t.Fatal(err)
	}
	fields, _, err := doc.Fields(manualSlot)
	if err != nil {
		t.Fatal(err)
	}
	f := findInventoryField(t, fields, "inv-"+id)
	if *f.Jason != 7 || *f.Lucia != 1 {
		t.Fatal("wrong owner amounts")
	}
	if _, max := f.RangeFor("Lucia"); max != 1 {
		t.Fatal("Lucia's existing glove bound was inflated to", max)
	}
	if _, max := f.RangeFor("Jason"); max != 7 {
		t.Fatal("Jason's saved glove bound changed to", max)
	}
	if len(UpgradePlan(manualSlot, []Field{f}, nil)) != 0 {
		t.Fatal("offered an unsupported transfer")
	}
	bad := []Change{{manualSlot, f.ID, "Lucia", 7}}
	if _, err := bridgeReview(doc, bad); err == nil {
		t.Fatal("invalid review accepted")
	}
	output := filepath.Join(t.TempDir(), "SARC0000")
	if err := doc.Export(output, bad); err == nil {
		t.Fatal("wrote an invalid recipient quantity")
	}
	if _, err := os.Stat(output); !os.IsNotExist(err) {
		t.Fatal("invalid edit left output")
	}
	good := []Change{{manualSlot, f.ID, "Jason", 4}}
	reopened, err := doc.ExportCopy(output, good)
	if err != nil {
		t.Fatal(err)
	}
	fields, _, err = reopened.Fields(manualSlot)
	if err != nil {
		t.Fatal(err)
	}
	f = findInventoryField(t, fields, f.ID)
	if *f.Jason != 4 || *f.Lucia != 1 {
		t.Fatal("wrong updated owner amounts")
	}
	if src, err := os.ReadFile(path); err != nil || !bytes.Equal(src, raw) {
		t.Fatal("source changed")
	}
	if oracle := os.Getenv("GTA_CAPS_GLOVE_ORACLE"); oracle != "" {
		if err = os.WriteFile(filepath.Join(oracle, "donor-seven"), raw, 0600); err != nil {
			t.Fatal(err)
		}
		result, err := os.ReadFile(output)
		if err != nil {
			t.Fatal(err)
		}
		if err = os.WriteFile(filepath.Join(oracle, "donor-four"), result, 0600); err != nil {
			t.Fatal(err)
		}
	}
}
