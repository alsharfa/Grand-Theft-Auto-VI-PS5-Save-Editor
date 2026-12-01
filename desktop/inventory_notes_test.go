package main

import "testing"

func TestInventoryNotesSurviveMissingOwner(t *testing.T) {
	story := syntheticInv(t)
	fields, _ := inventoryFields(story)
	const missing = "Missing on Lucia. Adding creates a registered item with its own save ID."
	pocket := findInventoryField(t, fields, "inv-item-11b52f05-dfb35a06")
	if pocket.Note != missing {
		t.Fatalf("plain pocket grant note: %q", pocket.Note)
	}

	// Jason's existing ammo stack is above the editor's ordinary range.
	// The description must preserve the item, the missing owner, and the range.
	for col, value := range map[string]int64{
		invTag: 0x743d4f54, invSlot: 0xb0117842, invQty: 10000,
	} {
		if err := story.Set(value, invBlock, invGroups, 0, invTables[0], col, "$data", 2); err != nil {
			t.Fatal(err)
		}
	}
	const ammoID = "inv-item-743d4f54-b0117842"
	const ammo = "Stored rounds. The full editor supports 0–9,999; gameplay may enforce a lower limit."
	const limit = "Existing above-range stacks can be reduced within their own saved limit. The ordinary maximum is 9999."
	fields, _ = inventoryFields(story)
	f := findInventoryField(t, fields, ammoID)
	if f.Note != ammo+" "+missing+" "+limit {
		t.Fatalf("ammo note before grant: %q", f.Note)
	}
	if err := f.Write(story, "Lucia", 1); err != nil {
		t.Fatal(err)
	}
	fields, _ = inventoryFields(story)
	f = findInventoryField(t, fields, ammoID)
	if f.Note != ammo+" "+limit {
		t.Fatalf("ammo note after grant: %q", f.Note)
	}
}
