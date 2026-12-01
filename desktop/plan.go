package main

// UpgradePlan preserves Lucia's higher balances, larger stacks and exclusive
// equipment. A queued manual value takes precedence over the saved value when
// deciding which upgrades are missing. Returns only new or revised queue entries.
func UpgradePlan(slot string, fields []Field, pending []Change) []Change {
	type key struct{ id, who string }
	queued := map[key]int64{}
	for _, c := range pending {
		if c.Slot == slot {
			queued[key{c.ID, c.Who}] = c.Value
		}
	}
	var upgrades []Change
	for _, f := range fields {
		if f.Write == nil || f.Jason == nil || f.Lucia == nil {
			continue
		}
		j, l := *f.Jason, *f.Lucia
		donor, donorQueued := queued[key{f.ID, "Jason"}]
		if f.SkipCopy && !(donorQueued && f.RepairFor("Jason")) {
			continue
		}
		if donorQueued {
			j = donor
		}
		if v, ok := queued[key{f.ID, "Lucia"}]; ok {
			l = v
		}
		minValue, maxValue := f.RangeFor("Lucia")
		if j > l && j >= minValue && j <= maxValue {
			upgrades = append(upgrades, Change{slot, f.ID, "Lucia", j})
		}
	}
	return upgrades
}
