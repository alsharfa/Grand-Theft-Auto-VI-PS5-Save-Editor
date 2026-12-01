package main

import (
	"fmt"
	"math"
)

const (
	statWorkoutBlock uint32 = 0x46f14889
	statAttrsBlock   uint32 = 0x22a87829
	statFitnessTable        = "$0x085ee24c"
)

type statWorkout struct {
	id, name, tierKey, progressKey string
	qualifier                      uint32
}

var pairedWorkouts = []statWorkout{
	{"strength-level", "Strength Workout level", "$0x2c4379f2", "", 0xba36579a},
	{"cardio-level", "Cardio Workout level", "$0x381bd0ae", "$0xbbacaf36", 0x151fa137},
	{"focus-level", "Focus level", "$0xd3de8c6b", "$0x168792d9", 0xe391e9e5},
}

func workoutRecord(s *Story, who string, spec statWorkout) (statRecord, error) {
	owner, err := resolveStatOwner(who)
	if err != nil {
		return statRecord{}, err
	}
	base := []any{statWorkoutBlock, "$0x45a134ec", owner.physique}
	name, err := statInt(s, statSub(base, "$0xcd1245e5")...)
	if err != nil {
		return statRecord{}, err
	}
	h := uint32(0x072b3ff4)
	if who == "Lucia" {
		h = 0xd058819f
	}
	if !statHash(name.value, h) {
		return statRecord{}, fmt.Errorf("fitness record has the wrong character hash")
	}
	tier, err := statInt(s, statSub(base, spec.tierKey)...)
	if err != nil {
		return statRecord{}, err
	}
	table, err := readStatTable(s, statFitnessTable, "int_array")
	if err != nil {
		return statRecord{}, err
	}
	current, err := table.lookup(0x29bf0dee, spec.qualifier, owner.hash)
	if err != nil {
		return statRecord{}, err
	}
	if tier.value < 0 || tier.value > 3 || current.value < 0 || current.value > 3 {
		return statRecord{}, fmt.Errorf("stored fitness level outside 1–4")
	}
	r := statRecord{value: tier.value + 1}
	if tier.value != current.value {
		r.caution = fmt.Sprintf("%s has physique level %d and current-level statistic %d. Select a level to make both agree.", who, tier.value+1, current.value+1)
	}
	// The bundled Strength writer updates these two fields. Cardio and Focus have
	// additional verified progression rules in the packaged FocusCore.
	if spec.progressKey == "" {
		r.plan = func(v int64) ([]statChange, error) { return []statChange{{tier, v - 1}, {current, v - 1}}, nil }
		return r, nil
	}
	ups, err := table.lookup(0x6a2101ee, spec.qualifier, owner.hash)
	if err != nil {
		return statRecord{}, err
	}
	downs, err := table.lookup(0xbc5bfe69, spec.qualifier, owner.hash)
	if err != nil {
		return statRecord{}, err
	}
	points, err := statInt(s, statSub(base, spec.progressKey)...)
	if err != nil {
		return statRecord{}, err
	}
	for _, n := range []int64{ups.value, downs.value, points.value} {
		if n < 0 || n > math.MaxInt32 {
			return statRecord{}, fmt.Errorf("unsupported workout progress counter")
		}
	}
	if ups.value-downs.value != tier.value {
		history := fmt.Sprintf("%s has physique level %d and inconsistent level-change history. Reapply to repair its counters and points.", who, r.value)
		if r.caution != "" {
			r.caution += " "
		}
		r.caution += history
	}
	r.plan = func(v int64) ([]statChange, error) {
		want := v - 1
		nextUps := downs.value + want
		if nextUps > math.MaxInt32 {
			return nil, fmt.Errorf("level-up count would overflow")
		}
		changes := []statChange{{tier, want}, {current, want}, {ups, nextUps}}
		if tier.value != want || nextUps != ups.value {
			changes = append(changes, statChange{points, 0})
		}
		return changes, nil
	}
	return r, nil
}

type statCapacity struct {
	id, name  string
	attribute int
	qualifier uint32
}

var pairedCapacities = []statCapacity{
	{"cardio-capacity", "Cardio (stamina capacity)", 1, 0xbce54899},
	{"focus-capacity", "Focus capacity", 3, 0x3fcf821a},
}

// The shipped SkillStats::capacity reader requires both attribute slots (i and
// i+30) and both named statistics (points and rank) to agree.
func capacityRecord(s *Story, who string, spec statCapacity) (statRecord, error) {
	owner, err := resolveStatOwner(who)
	if err != nil {
		return statRecord{}, err
	}
	group := []any{statAttrsBlock, "$0xdad204f6"}
	n, err := statSize(s, group...)
	if err != nil {
		return statRecord{}, err
	}
	row := -1
	for i := 0; i < n; i++ {
		id, e := s.Get(statSub(group, i, "$0xacec22be", "$data")...)
		if e != nil {
			return statRecord{}, e
		}
		if id == owner.ped {
			if row >= 0 {
				return statRecord{}, fmt.Errorf("duplicate player attributes")
			}
			row = i
		}
	}
	if row < 0 {
		return statRecord{}, fmt.Errorf("player attributes missing")
	}
	attrs := statSub(group, row, "$0x749dbb9e")
	column, err := statInts(s, "int_array", attrs...)
	if err != nil {
		return statRecord{}, err
	}
	if len(column) <= spec.attribute+30 {
		return statRecord{}, fmt.Errorf("meter attributes missing")
	}
	cells := make([]statCell, 0, 4)
	for _, i := range []int{spec.attribute, spec.attribute + 30} {
		cells = append(cells, statCell{statSub(attrs, "$data", i), column[i]})
	}
	tab, err := readStatTable(s, statFitnessTable, "int_array")
	if err != nil {
		return statRecord{}, err
	}
	for _, k := range []uint32{0x87f41b44, 0xe118b47e} {
		c, e := tab.lookup(k, spec.qualifier, owner.hash)
		if e != nil {
			return statRecord{}, e
		}
		cells = append(cells, c)
	}
	value := cells[0].value
	for _, c := range cells {
		if c.value != value {
			return statRecord{}, fmt.Errorf("meter attributes, points and rank disagree")
		}
	}
	if value < 0 || value > 999 {
		return statRecord{}, fmt.Errorf("unsupported meter capacity %d", value)
	}
	r := statRecord{value: value, plan: func(v int64) ([]statChange, error) {
		out := make([]statChange, 0, len(cells))
		for _, c := range cells {
			out = append(out, statChange{c, v})
		}
		return out, nil
	}}
	return r, nil
}

func statFields(s *Story) ([]Field, []string) {
	var fields []Field
	var warnings []string
	add := func(f Field, read readStatRecord) {
		f, w := loadPairedStat(s, f, read)
		fields = append(fields, f)
		warnings = append(warnings, w...)
	}
	for _, spec := range pairedWorkouts {
		spec := spec
		read := func(s *Story, who string) (statRecord, error) { return workoutRecord(s, who, spec) }
		note := "Uses the character’s physique tier and scoped current-level statistic."
		if spec.progressKey != "" {
			note += " Changing tiers resets workout points and reconciles level-ups while preserving level-downs."
		}
		f := pairedStatField(spec.id, "Workouts", spec.name, note, 1, 4, read)
		add(f, read)
	}
	for _, spec := range pairedCapacities {
		spec := spec
		read := func(s *Story, who string) (statRecord, error) { return capacityRecord(s, who, spec) }
		f := pairedStatField(spec.id, "Meter capacities", spec.name, "Updates both player attributes plus points and rank. Standard range 0–100. Values 101–999 are experimental on PS5.", 0, 999, read)
		add(f, read)
	}
	return fields, warnings
}
