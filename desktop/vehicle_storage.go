package main

import "fmt"

const vehicleStorageGroup = "Vehicle storage"

// Identifiers and names from the editor's PS5 inventory item catalogue.
// These are inventory hardware variants. The numeric suffix is part of the
// dictionary name, not a measured capacity or a quantity multiplier.
var vehicleTrunkTypes = map[uint32]string{
	0x37055c7c: "Trunk Storage 2",
	0x53511513: "Trunk Storage 4",
	0xd9f82267: "Trunk Storage 6",
	0xc6986959: "Trunk Storage 10",
}

// These IDs identify the inventory vehicle specification, not its model hash.
var vehicleStorageSpecs = map[uint32]string{
	0x381809f8: "'55 Stanier", 0x8c1c772f: "'67 Dominator Buggy", 0xd5f56270: "'70 Ganado",
	0xff93b502: "'72 Tulip", 0x451f9125: "'80 Impaler", 0xf856efdb: "'90 Elegy",
	0x3262a68d: "Baller ST-D", 0x87a27c3b: "Chavos XS", 0x2c9fe006: "Comet S2",
	0xf522d8d0: "Montagne", 0x294d2b94: "Allander", 0x42a39b7a: "Vivanite",
}

func vehicleStorageFields(p *invPair) ([]Field, []string) {
	var fields []Field
	for _, who := range []string{"Jason", "Lucia"} {
		o := p.owners[who]
		if o == nil {
			continue
		}
		children := make(map[int64][]invRow)
		for _, row := range o.rows {
			children[row.parent] = append(children[row.parent], row)
		}
		seen := make(map[uint32]int)
		for _, car := range o.rows {
			if car.table != 1 {
				continue
			}
			seen[car.tag]++
			name := vehicleStorageSpecs[car.tag]
			if name == "" {
				name = fmt.Sprintf("Vehicle 0x%08X", car.tag)
			}
			if seen[car.tag] > 1 {
				name = fmt.Sprintf("%s #%d", name, seen[car.tag])
			}
			for _, trunk := range children[car.uid] {
				variant, known := vehicleTrunkTypes[trunk.tag]
				if !known || trunk.table != 0 || trunk.qty != 1 || trunk.uid == car.uid {
					continue
				}
				key := fmt.Sprintf("trunk-%s-%x-%x", who, car.uid, trunk.uid)
				title := name + " · " + variant
				content := children[trunk.uid]
				detail := fmt.Sprintf("Recorded under %s’s inventory group. This count includes each record directly attached to the trunk once.", who)
				fields = append(fields, vehicleStorageField(who, key, title+" · stored records", detail, int64(len(content))))
				for _, item := range content {
					itemName := inventoryLabels[item.tag].name
					if itemName == "" {
						itemName = fmt.Sprintf("Item 0x%08X", item.tag)
					}
					note := fmt.Sprintf("Saved quantity of item 0x%08X in slot 0x%08X under %s. Nested contents are separate records.", item.tag, item.slot, title)
					// Field values pass through JSON to JavaScript. Display an
					// exceptional integer exactly as text when Number cannot hold it.
					if item.qty > 1<<53-1 || item.qty < -(1<<53-1) {
						title := fmt.Sprintf("%s · %s · saved quantity %d", title, itemName, item.qty)
						fields = append(fields, Field{ID: fmt.Sprintf("%s-%x", key, item.uid), Group: vehicleStorageGroup, Name: title, Note: note, SkipCopy: true})
						continue
					}
					fields = append(fields, vehicleStorageField(who, fmt.Sprintf("%s-%x", key, item.uid), title+" · "+itemName, note, item.qty))
				}
			}
		}
	}
	if len(fields) == 0 {
		return nil, nil
	}
	return fields, []string{"Vehicle storage shows each trunk variant and its directly stored records. The character column identifies the saved inventory group. Game limits for slots, stack quantities and weight are unverified."}
}

func vehicleStorageField(who, id, name, note string, value int64) Field {
	f := Field{ID: id, Group: vehicleStorageGroup, Name: name, Note: note, SkipCopy: true}
	if who == "Jason" {
		f.Jason = &value
	} else {
		f.Lucia = &value
	}
	return f
}
