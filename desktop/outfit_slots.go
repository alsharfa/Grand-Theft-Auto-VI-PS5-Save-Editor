package main

import (
	"fmt"
	"strings"
)

// These are the named character_player_outfit_* records in the supplied item
// catalogue. The quantity describes the presence of a wardrobe slot. Clothing
// equipped in the slot, body-specific drawables and progression unlocks are separate.
var namedOutfitSlots = []struct {
	tag  uint32
	name string
}{
	{0x08bd7232, "Saved Outfit 1"}, {0x1b501757, "Saved Outfit 2"},
	{0x698933ec, "Saved Outfit 3"}, {0x5b4b9771, "Saved Outfit 4"},
	{0x4cd67a87, "Saved Outfit 5"}, {0x3eafde3a, "Saved Outfit 6"},
	{0xb20ac4ee, "Saved Outfit 7"}, {0xa518ab0a, "Saved Outfit 8"},
	{0x967e0dd5, "Saved Outfit 9"}, {0x4c28756b, "Saved Outfit 10"},
	{0x65750fb3, "Nightwear"}, {0x7332ab2e, "Underwear"},
	{0x84e508ba, "Swimwear"}, {0x5a9a00a4, "Workout Wear"},
}

func outfitPresence(owner *invOwner) (map[uint32]int64, error) {
	wardrobe, err := wardrobeRoot(owner)
	if err != nil {
		return nil, err
	}
	found := make(map[uint32]int64)
	for _, r := range owner.rows {
		if r.table != 3 || r.parent != wardrobe || r.slot != 0x2d09b655 {
			continue
		}
		if _, dup := found[r.tag]; dup || r.qty != 1 {
			found[r.tag] = -1
			continue
		}
		found[r.tag] = 1
	}
	return found, nil
}
func compareOutfitSlots(p *invPair) ([]Field, []string) {
	j, je := outfitPresence(p.owners["Jason"])
	l, le := outfitPresence(p.owners["Lucia"])
	if je != nil && le != nil {
		return nil, nil
	}
	var fields []Field
	var notes, missing []string
	if je != nil {
		notes = append(notes, "Jason’s outfit slots: "+je.Error())
	}
	if le != nil {
		notes = append(notes, "Lucia’s outfit slots: "+le.Error())
	}
	for _, entry := range namedOutfitSlots {
		read := func(values map[uint32]int64) *int64 {
			if values == nil {
				return nil
			}
			v := values[entry.tag]
			if v < 0 {
				return nil
			}
			return &v
		}
		f := Field{ID: fmt.Sprintf("outfit-slot-%08x", entry.tag), Group: "Outfit slots", Name: entry.name,
			Jason: read(j), Lucia: read(l), Min: 0, Max: 1,
			Note: "1 = named slot present, 0 = absent. Use the full editor’s Wardrobe section for verified garments for the selected character."}
		if f.Jason != nil && f.Lucia != nil && *f.Jason == 1 && *f.Lucia == 0 {
			missing = append(missing, entry.name)
		}
		fields = append(fields, f)
	}
	if len(missing) > 0 {
		notes = append(notes, "Jason has additional named wardrobe slots: "+strings.Join(missing, ", ")+". Cross-character grants for these slots have not been verified.")
	}
	return fields, notes
}
