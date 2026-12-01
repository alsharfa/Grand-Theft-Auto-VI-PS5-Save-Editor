package main

import (
	"fmt"
	"math"
	"strings"
)

const ownerStatsBlock uint32 = 0x0635cbd9

type statOwner struct {
	hash      uint32
	inventory uint32
	physique  string
	ped       string
}

func resolveStatOwner(who string) (statOwner, error) {
	switch who {
	case "Jason":
		return statOwner{0x25350e5c, 0xc0000003, "$0x6e3c5198", "0x257e5bac"}, nil
	case "Lucia":
		return statOwner{0xb3634b85, 0xc0000002, "$0x149f1b42", "0x2fe5af54"}, nil
	}
	return statOwner{}, fmt.Errorf("unknown character %q", who)
}

type statCell struct {
	path  []any
	value int64
}

func statSub(path []any, parts ...any) []any {
	p := make([]any, 0, len(path)+len(parts))
	p = append(p, path...)
	return append(p, parts...)
}

func statInt(s *Story, path ...any) (statCell, error) {
	v, err := s.Get(path...)
	if err != nil {
		return statCell{}, err
	}
	n, ok := v.(int64)
	if !ok {
		return statCell{}, fmt.Errorf("expected integer at %v", path)
	}
	return statCell{path, n}, nil
}

func statList(s *Story, path ...any) ([]any, error) {
	v, err := s.Get(path...)
	if err != nil {
		return nil, err
	}
	values, ok := v.([]any)
	if !ok {
		return nil, fmt.Errorf("expected array at %v", path)
	}
	return values, nil
}

func statInts(s *Story, kind string, path ...any) ([]int64, error) {
	t, err := s.Get(statSub(path, "$content")...)
	if err != nil {
		return nil, err
	}
	if t != kind {
		return nil, fmt.Errorf("expected %s at %v", kind, path)
	}
	v, err := statList(s, statSub(path, "$data")...)
	if err != nil {
		return nil, err
	}
	out := make([]int64, len(v))
	for i, n := range v {
		var ok bool
		if out[i], ok = n.(int64); !ok {
			return nil, fmt.Errorf("noninteger at %v[%d]", path, i)
		}
	}
	return out, nil
}

func statHash(v int64, h uint32) bool {
	return v >= math.MinInt32 && v <= math.MaxUint32 && uint32(v) == h
}

func statIndex(a []int64, hash uint32) (int64, error) {
	ix := int64(-1)
	for i, v := range a {
		if statHash(v, hash) {
			if ix >= 0 {
				return 0, fmt.Errorf("duplicate identifier %08x", hash)
			}
			ix = int64(i)
		}
	}
	if ix < 0 {
		return 0, fmt.Errorf("missing identifier %08x", hash)
	}
	return ix, nil
}

// Each scoped row is keyed by base, qualifier and owner in three independent dictionaries.
// The money ledger has 64-bit values; the workout and capacity tables use 32-bit values.
type statTable struct {
	id     string
	dicts  [3][]int64
	index  [3][]int64
	values []int64
}

func readStatTable(s *Story, id, valueType string) (*statTable, error) {
	t := &statTable{id: id}
	for i, k := range []string{"$0x50983a95", "$0x592f1d24", "$0xe93457ea"} {
		v, err := statInts(s, "int_array", ownerStatsBlock, k)
		if err != nil {
			return nil, err
		}
		t.dicts[i] = v
	}
	v, err := statInts(s, valueType, ownerStatsBlock, id, "$0x450ce2f0")
	if err != nil {
		return nil, err
	}
	t.values = v
	for i, k := range []string{"$0x92f37a48", "$0x4d20ff5b", "$0x46be9d78"} {
		col, err := statInts(s, "int_array", ownerStatsBlock, id, k)
		if err != nil {
			return nil, err
		}
		if len(col) != len(v) {
			return nil, fmt.Errorf("statistics columns have different lengths")
		}
		for _, j := range col {
			if j < 0 || j >= int64(len(t.dicts[i])) {
				return nil, fmt.Errorf("statistics dictionary index outside range")
			}
		}
		t.index[i] = col
	}
	return t, nil
}

func (t *statTable) lookup(base, qual, owner uint32) (statCell, error) {
	keys := [3]int64{}
	for i, h := range []uint32{base, qual, owner} {
		ix, err := statIndex(t.dicts[i], h)
		if err != nil {
			return statCell{}, err
		}
		keys[i] = ix
	}
	row := -1
	for i := range t.values {
		if t.index[0][i] == keys[0] && t.index[1][i] == keys[1] && t.index[2][i] == keys[2] {
			if row >= 0 {
				return statCell{}, fmt.Errorf("duplicate statistic %08x/%08x/%08x", base, qual, owner)
			}
			row = i
		}
	}
	if row < 0 {
		return statCell{}, fmt.Errorf("missing statistic %08x/%08x/%08x", base, qual, owner)
	}
	return statCell{[]any{ownerStatsBlock, t.id, "$0x450ce2f0", "$data", row}, t.values[row]}, nil
}

type statChange struct {
	cell  statCell
	value int64
}
type statRecord struct {
	limits  *fieldRange
	value   int64
	caution string
	plan    func(int64) ([]statChange, error)
}
type readStatRecord func(*Story, string) (statRecord, error)

func pairedStatField(id, group, name, note string, min, max int64, read readStatRecord) Field {
	f := Field{ID: id, Group: group, Name: name, Note: note, Min: min, Max: max}
	f.Write = func(s *Story, who string, v int64) error {
		if v < min || v > max {
			return fmt.Errorf("%s must be between %d and %d", name, min, max)
		}
		rec, err := read(s, who)
		if err != nil {
			return err
		}
		changes, err := rec.plan(v)
		if err != nil {
			return err
		}
		for _, ch := range changes {
			if ch.cell.value != ch.value {
				if err := s.Set(ch.value, ch.cell.path...); err != nil {
					return err
				}
			}
		}
		return nil
	}
	return f
}

func loadPairedStat(s *Story, f Field, read readStatRecord) (Field, []string) {
	var warnings, cautions []string
	for _, who := range []string{"Jason", "Lucia"} {
		r, err := read(s, who)
		if err != nil {
			warnings = append(warnings, fmt.Sprintf("%s · %s: %s", who, f.Name, err))
			continue
		}
		if r.limits != nil {
			if f.Limits == nil {
				f.Limits = make(map[string]fieldRange)
			}
			f.Limits[who] = *r.limits
			f.Note += fmt.Sprintf(" %s’s other saved balances limit this wallet to %d.", who, r.limits.Max)
		}
		if r.caution != "" {
			warnings = append(warnings, r.caution)
			cautions = append(cautions, r.caution)
			f.Reapply = true
			if f.RepairOwners == nil {
				f.RepairOwners = make(map[string]bool)
			}
			f.RepairOwners[who] = true
			if who == "Jason" {
				f.SkipCopy = true
			}
		}
		val := r.value
		if who == "Jason" {
			f.Jason = &val
		} else {
			f.Lucia = &val
		}
	}
	if len(cautions) > 0 {
		f.Note = strings.TrimSpace(f.Note + " " + strings.Join(cautions, " "))
	}
	return f, warnings
}

func statSize(s *Story, path ...any) (int, error) {
	block, nodes, err := s.locate(path)
	if err != nil {
		return 0, err
	}
	n := nodes[len(nodes)-1]
	if block.raw[n.start] != '[' {
		return 0, fmt.Errorf("expected array at %v", path)
	}
	return len(n.children), nil
}
