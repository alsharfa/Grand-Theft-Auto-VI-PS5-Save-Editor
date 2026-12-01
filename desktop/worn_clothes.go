package main

import (
	"fmt"
	"strings"
)

// The full editor's wardrobe slot table identifies these headwear, upper, lower
// and footwear layers. Jewellery, outfit presets and unclassified slots are separate.
var garmentLayers = []struct {
	slot uint32
	name string
}{
	{0xa037e99f, "Headwear 02"},
	{0x31ef8d0c, "Headwear 03"},
	{0x025dd593, "Upper layer 02"},
	{0xf3c4b861, "Upper layer 03"},
	{0x106d71ba, "Upper layer 05"},
	{0x022bd537, "Upper layer 06"},
	{0x7b3af719, "Lower layer 02"},
	{0x74b680fb, "Footwear 01"},
	{0x85fc2386, "Footwear 02"},
}

const wornClothesGroup = "Worn clothes"
const equippedFlags = "$0x63b44f39"

type garmentLayer struct {
	available bool
	equipped  *invRow
}

func wardrobeRoot(o *invOwner) (int64, error) {
	if o == nil {
		return 0, fmt.Errorf("inventory unavailable")
	}
	var root int64
	for _, r := range o.rows {
		if r.table == 0 && r.parent == o.actor && r.tag == 0x350bcc77 && r.slot == 0x3dabbfa7 && r.qty == 1 {
			if root != 0 {
				return 0, fmt.Errorf("multiple wardrobe containers")
			}
			root = r.uid
		}
	}
	if root == 0 {
		return 0, fmt.Errorf("wardrobe container unavailable")
	}
	return root, nil
}

func wornLayers(o *invOwner) (map[uint32]garmentLayer, error) {
	root, err := wardrobeRoot(o)
	if err != nil {
		return nil, err
	}
	table, ok := o.obj[invTables[3]].(map[string]any)
	if !ok {
		return nil, fmt.Errorf("wardrobe table unavailable")
	}
	flags, ok := table[equippedFlags].([]any)
	ids, err := invArray(table, invGUID)
	if err != nil || !ok || len(flags) != len(ids) {
		return nil, fmt.Errorf("unsupported wardrobe flags")
	}
	layers := map[uint32]garmentLayer{}
	for _, layer := range garmentLayers {
		layers[layer.slot] = garmentLayer{}
	}
	invalid := map[uint32]bool{}
	for _, row := range o.rows {
		state, known := layers[row.slot]
		if !known || row.table != 3 || row.parent != root {
			continue
		}
		flag, valid := flags[row.idx].(bool)
		if !valid || row.qty != 1 || (flag && state.equipped != nil) {
			invalid[row.slot] = true
			continue
		}
		state.available = true
		if flag {
			r := row
			state.equipped = &r
		}
		layers[row.slot] = state
	}
	for slot := range invalid {
		delete(layers, slot)
	}
	return layers, nil
}

func clothingFields(p *invPair) ([]Field, []string) {
	byOwner := map[string]map[uint32]garmentLayer{}
	var notes []string
	for _, who := range []string{"Lucia", "Jason"} {
		if o := p.owners[who]; o != nil {
			layers, err := wornLayers(o)
			if err != nil {
				notes = append(notes, who+"’s clothing layers: "+err.Error())
			} else {
				byOwner[who] = layers
			}
		}
	}
	var fields []Field
	for _, layer := range garmentLayers {
		f := Field{ID: fmt.Sprintf("worn-%08x", layer.slot), Name: layer.name, Group: wornClothesGroup, SkipCopy: true, WornName: map[string]string{}}
		var detail []string
		for _, who := range []string{"Lucia", "Jason"} {
			state := byOwner[who][layer.slot]
			if !state.available {
				continue
			}
			var worn int64
			if row := state.equipped; row != nil {
				worn = 1
				name := inventoryLabels[row.tag].name
				if name == "" {
					name = fmt.Sprintf("Garment %08X", row.tag)
				}
				f.WornName[who] = name
				detail = append(detail, who+" · "+name)
			}
			if who == "Jason" {
				f.Jason = &worn
			} else {
				f.Lucia = &worn
			}
		}
		if f.Jason == nil && f.Lucia == nil {
			continue
		}
		f.Note = strings.Join(detail, "   |   ")
		slot := layer.slot
		f.Write = func(s *Story, who string, value int64) error {
			if value != 0 {
				return fmt.Errorf("choose an owned garment in the full wardrobe to equip it")
			}
			pair, err := readInvPair(s)
			if err != nil {
				return err
			}
			owner := pair.owners[who]
			layers, err := wornLayers(owner)
			if err != nil {
				return err
			}
			state := layers[slot]
			if !state.available {
				return fmt.Errorf("clothing layer unavailable for %s", who)
			}
			if state.equipped == nil {
				return nil
			}
			return s.Set(false, invBlock, invGroups, owner.group, invTables[3], equippedFlags, state.equipped.idx)
		}
		fields = append(fields, f)
	}
	return fields, notes
}

func (a *uiEditor) clothesToRemove(who string, fields []Field) []Field {
	var worn []Field
	for _, f := range fields {
		if f.Group == wornClothesGroup && a.canEditFor(f, who) {
			worn = append(worn, f)
		}
	}
	return worn
}
