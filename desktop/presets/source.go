package presets

import (
	"archive/zip"
	"bytes"
	_ "embed"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"hash/crc32"
	"io"
	"os"
	"sort"
	"strconv"
	"strings"

	"gta-character-editor/internal/storyslot"
)

//go:embed model_names.json
var namesJSON []byte
var roadNames = func() map[string]string {
	var m map[string]string
	if err := json.Unmarshal(namesJSON, &m); err != nil {
		panic(err)
	}
	return m
}()
var le = binary.LittleEndian

const maxStory = 32 << 20
const maxDecoded = 128 << 20
const invRoot = "$0xd3f59a5e"
const vehiclesRoot = "$0x7e56d644"
const ownerID = "$0x3e226822"
const primary = "$0xfc8f2620"
const cars = "$0x6ebbccb1"
const registry = "$0xd558e4da"
const index = "$0xabb1e011"
const id = "$0xb4bfeab1"
const parent = "$0xc5730137"
const tag = "$0xbe8e255c"
const kind = "$0x12ae4287"
const link = "$0xd65b1f97"
const garage = "$0xb4ca9f4d"
const serial = "$0x851442d9"
const defaultGarage = 0x85e736e9

var fields = []string{tag, kind, "$0xe3fead7a", "$0x63b44f39", "$0x3ac987de", "$0xc63eb2eb", serial, "$0xb3d46c50", "$0xa5a2cfed", "$0x28ce0fff", "$0xfb1eff6a", "$0xa0481ea1", "$0xcba9e511", "$0x953769aa", "$0x6a775761"}

type object = map[string]json.RawMessage
type preset struct {
	Name       string `json:"name"`
	Model      uint32 `json:"model"`
	Street     bool   `json:"street"`
	Garage     uint32 `json:"garage,omitempty"`
	SourceItem uint32 `json:"source_item"`
	SourceSlot uint32 `json:"source_slot"`
	Body       string `json:"body"`
	CRC        uint32 `json:"crc"`
	Columns    object `json:"columns"`
}
type place struct{ model, garage uint32 }

func (p preset) key() place {
	g := p.Garage
	if !p.Street && g == 0 {
		g = defaultGarage
	}
	return place{p.Model, g}
}

type blockPair struct{ inventory, vehicles []byte }

func parseBlocks(b []byte) (blockPair, error) {
	var pair blockPair
	if len(b) < 16 || len(b) > maxStory || string(b[:4]) != "JSAV" || le.Uint32(b[4:]) != 3 {
		return pair, errors.New("choose a decoded JSAV v3 story save")
	}
	code, script := uint64(le.Uint32(b[8:])), uint64(le.Uint32(b[12:]))
	count := code + script
	if count == 0 || count > 4096 || 16+20*count >= uint64(len(b)) {
		return pair, errors.New("invalid story directory")
	}
	seen := map[uint32]bool{}
	last := 16 + 20*count
	for i := uint64(0); i < count; i++ {
		p := 16 + 20*i
		k := le.Uint32(b[p:])
		start, n := uint64(le.Uint32(b[p+12:])), uint64(le.Uint32(b[p+16:]))
		if seen[k] || start < last || n == 0 || start+n > uint64(len(b)) {
			return pair, errors.New("invalid or duplicate story block")
		}
		seen[k] = true
		last = start + n
		switch k {
		case 0xd3f59a5e:
			pair.inventory = b[start:last]
		case 0x7e56d644:
			pair.vehicles = b[start:last]
		}
	}
	if pair.inventory == nil || pair.vehicles == nil {
		return pair, errors.New("vehicle or inventory block missing")
	}
	return pair, nil
}
func lookup(raw json.RawMessage, keys ...string) (json.RawMessage, error) {
	for _, key := range keys {
		var o object
		if err := json.Unmarshal(raw, &o); err != nil {
			return nil, err
		}
		var ok bool
		raw, ok = o[key]
		if !ok {
			return nil, fmt.Errorf("missing field %s", key)
		}
	}
	return raw, nil
}
func array(x json.RawMessage) ([]json.RawMessage, error) {
	x = bytes.TrimSpace(x)
	if len(x) == 0 {
		return nil, errors.New("missing array")
	}
	if x[0] == '{' {
		var o object
		if err := json.Unmarshal(x, &o); err != nil {
			return nil, err
		}
		if _, ok := o["$content"]; !ok {
			return nil, errors.New("invalid array wrapper")
		}
		x = o["$data"]
		if x == nil {
			return []json.RawMessage{}, nil
		}
	}
	if len(x) == 0 || x[0] != '[' {
		return nil, errors.New("invalid array layout")
	}
	var a []json.RawMessage
	err := json.Unmarshal(x, &a)
	return a, err
}
func number(raw json.RawMessage) (uint64, error) {
	s := string(raw)
	if strings.HasPrefix(s, "-") {
		n, e := strconv.ParseInt(s, 10, 64)
		return uint64(n), e
	}
	return strconv.ParseUint(s, 10, 64)
}
func word(raw json.RawMessage) (uint32, error) {
	s := string(raw)
	if strings.HasPrefix(s, "-") {
		i, e := strconv.ParseInt(s, 10, 32)
		return uint32(i), e
	}
	v, e := strconv.ParseUint(s, 10, 32)
	return uint32(v), e
}
func tbl(raw json.RawMessage) (map[string][]json.RawMessage, error) {
	var m object
	if e := json.Unmarshal(raw, &m); e != nil {
		return nil, e
	}
	cols := map[string][]json.RawMessage{}
	n := -1
	for k, x := range m {
		a, e := array(x)
		if e != nil {
			return nil, e
		}
		if n != -1 && len(a) != n {
			return nil, errors.New("inventory table has inconsistent column lengths")
		}
		n = len(a)
		cols[k] = a
	}
	return cols, nil
}
func requireColumns(cols map[string][]json.RawMessage, required ...string) error {
	for _, k := range required {
		if _, ok := cols[k]; !ok {
			return fmt.Errorf("missing column %s", k)
		}
	}
	return nil
}

type record struct {
	model, checksum uint32
	body            string
}

// Both a donor record and an existing catalogue entry must carry a complete
// body describing the advertised model with its original checksum.
func checkedBodyModel(b []byte, checksum uint32) (uint32, bool) {
	if len(b) < 50 || len(b) > 65536 ||
		le.Uint32(b) != uint32(len(b)) || le.Uint32(b[4:]) != 0 ||
		le.Uint32(b[8:]) != 10 || le.Uint32(b[12:]) != 1 ||
		crc32.ChecksumIEEE(b) != checksum {
		return 0, false
	}
	return le.Uint32(b[20:]), true
}

func decodeRecord(x object) (uint32, record, error) {
	var r record
	errInvalid := errors.New("invalid vehicle record or checksum")
	var payload object
	var octets []int16
	key, e := word(x["$0x1b60404d"])
	if e != nil || key == 0 || len(x) != 4 || string(x["$0x68c27e33"]) != "1" {
		return 0, r, errInvalid
	}
	if e = json.Unmarshal(x["$0x08ccb621"], &payload); e != nil || len(payload) != 2 || string(payload["$content"]) != `"char_array"` {
		return 0, r, errInvalid
	}
	if e = json.Unmarshal(payload["$data"], &octets); e != nil || len(octets) < 50 || len(octets) > 65536 {
		return 0, r, errInvalid
	}
	b := make([]byte, len(octets))
	for i, n := range octets {
		if n < -128 || n > 255 {
			return 0, r, errInvalid
		}
		b[i] = byte(n)
	}
	r.checksum, e = word(x["$0x5405a4f4"])
	var valid bool
	r.model, valid = checkedBodyModel(b, r.checksum)
	if e != nil || !valid {
		return 0, r, errInvalid
	}
	r.body = hex.EncodeToString(b)
	return key, r, nil
}

func extract(story []byte, supported map[uint32]bool) ([]preset, int, error) {
	blocks, e := parseBlocks(story)
	if e != nil {
		return nil, 0, e
	}
	all, e := lookup(blocks.inventory, "$0x7a47cb05", invRoot, "$0x789bdd41")
	if e != nil {
		return nil, 0, e
	}
	var owners []object
	if e = json.Unmarshal(all, &owners); e != nil {
		return nil, 0, e
	}
	var group object
	for _, g := range owners {
		owner, err := word(g[ownerID])
		if err == nil && owner == 0xc0000002 {
			if group != nil {
				return nil, 0, errors.New("multiple primary vehicle inventories")
			}
			group = g
		}
	}
	if group == nil {
		return nil, 0, errors.New("no primary vehicle inventory")
	}
	rows, e := tbl(group[cars])
	if e != nil {
		return nil, 0, e
	}
	required := append([]string{id, parent, link, garage}, fields...)
	if len(rows) != len(required) {
		return nil, 0, errors.New("unsupported vehicle inventory schema")
	}
	if e = requireColumns(rows, required...); e != nil {
		return nil, 0, e
	}
	prim, e := tbl(group[primary])
	if e != nil {
		return nil, 0, e
	}
	if e = requireColumns(prim, id, tag, kind, parent); e != nil {
		return nil, 0, e
	}
	reg, e := array(group[registry])
	if e != nil {
		return nil, 0, e
	}
	idx, e := array(group[index])
	if e != nil {
		return nil, 0, e
	}
	visited := make([]bool, len(rows[id]))
	for _, r := range idx {
		v, e := word(r)
		if e != nil {
			return nil, 0, e
		}
		if v&15 != 2 {
			continue
		}
		i := v >> 4
		if uint64(i) >= uint64(len(visited)) || visited[i] {
			return nil, 0, errors.New("duplicated or invalid vehicle index")
		}
		visited[i] = true
	}
	for _, b := range visited {
		if !b {
			return nil, 0, errors.New("missing vehicle index")
		}
	}
	property := map[uint64]int{}
	for j, x := range prim[id] {
		k, err := number(x)
		if err != nil {
			return nil, 0, err
		}
		if _, dup := property[k]; dup {
			return nil, 0, errors.New("duplicate storage parent ID")
		}
		property[k] = j
	}
	// A registration is reusable only if its purchase parent and slot are unambiguous.
	type purchase struct{ item, slot uint32 }
	parentKeys := make([]purchase, len(prim[id]))
	for i := range parentKeys {
		item, err := word(prim[tag][i])
		if err != nil {
			return nil, 0, err
		}
		slot, err := word(prim[kind][i])
		if err != nil {
			return nil, 0, err
		}
		parentKeys[i] = purchase{item, slot}
	}
	sourceCounts := map[purchase]int{}
	for _, raw := range reg {
		k, err := number(raw)
		if err != nil {
			return nil, 0, err
		}
		if i, exists := property[k]; exists {
			sourceCounts[parentKeys[i]]++
		}
	}
	hasGarage := false
	for i, p := range parentKeys {
		if p.item != defaultGarage || p.slot != 0xe99f1e83 {
			continue
		}
		j, err := number(prim[parent][i])
		if err != nil || j >= uint64(len(reg)) {
			continue
		}
		k, err := number(reg[j])
		if err != nil {
			continue
		}
		if row, exists := property[k]; exists && parentKeys[row].item == 0xbad2e902 {
			hasGarage = true
		}
	}
	type occupied struct {
		parent uint64
		slot   uint32
	}
	slotCounts := map[occupied]int{}
	for i, p := range rows[parent] {
		j, err := number(p)
		if err != nil {
			return nil, 0, err
		}
		slot, err := word(rows[kind][i])
		if err != nil {
			return nil, 0, err
		}
		slotCounts[occupied{j, slot}]++
	}
	bodies, e := lookup(blocks.vehicles, "$0x7a47cb05", vehiclesRoot, "$0x74b31be3")
	if e != nil {
		return nil, 0, e
	}
	var bs []object
	if e = json.Unmarshal(bodies, &bs); e != nil {
		return nil, 0, e
	}
	records := map[uint32]record{}
	for _, x := range bs {
		k, r, e := decodeRecord(x)
		if e != nil {
			return nil, 0, e
		}
		if _, dup := records[k]; dup {
			return nil, 0, errors.New("duplicate vehicle body ID")
		}
		records[k] = r
	}
	var out []preset
	used := map[uint32]bool{}
	ids := map[uint64]bool{}
	for i := range rows[id] {
		guid, er := number(rows[id][i])
		if er != nil || guid == 0 || ids[guid] {
			return nil, 0, errors.New("invalid or duplicate registered item ID")
		}
		ids[guid] = true
		k, err := word(rows[link][i])
		if err != nil {
			return nil, 0, err
		}
		if k == 0 {
			continue
		}
		r, ok := records[k]
		if !ok || used[k] {
			return nil, 0, errors.New("registration references a missing or duplicate body")
		}
		used[k] = true
		name, known := roadNames[fmt.Sprintf("%08x", r.model)]
		g, er := word(rows[garage][i])
		if er != nil {
			return nil, 0, er
		}
		if !known || (g != 0 && (g != defaultGarage || !hasGarage || !supported[g])) {
			continue
		}
		j, er := number(rows[parent][i])
		if er != nil || j >= uint64(len(reg)) {
			return nil, 0, errors.New("invalid registration parent")
		}
		pg, er := number(reg[j])
		if er != nil {
			return nil, 0, er
		}
		src, ok := property[pg]
		slot, err := word(rows[kind][i])
		if err != nil {
			return nil, 0, err
		}
		if !ok || sourceCounts[parentKeys[src]] != 1 || slotCounts[occupied{j, slot}] != 1 {
			continue
		}
		ps := preset{Name: name, Model: r.model, Street: g == 0, Garage: g, Body: r.body, CRC: r.checksum, Columns: object{}}
		ps.SourceItem, er = word(prim[tag][src])
		if er != nil {
			return nil, 0, er
		}
		ps.SourceSlot, er = word(prim[kind][src])
		if er != nil {
			return nil, 0, er
		}
		for _, col := range fields {
			v := rows[col][i]
			if col == "$0x63b44f39" || col == "$0x953769aa" {
				if string(v) != "true" && string(v) != "false" {
					return nil, 0, errors.New("invalid vehicle flags")
				}
			} else {
				w, err := word(v)
				if err != nil {
					return nil, 0, err
				}
				if col == tag || col == kind {
					v = json.RawMessage(strconv.FormatUint(uint64(w), 10))
				}
				if col == serial && (w == 0 || w == ^uint32(0)) {
					ok = false
				}
			}
			ps.Columns[col] = v
		}
		if ok {
			out = append(out, ps)
		}
	}
	return out, len(records) - len(out), nil
}

func readBound(r io.Reader, limit int64) ([]byte, error) {
	b, e := io.ReadAll(io.LimitReader(r, limit+1))
	if e == nil && int64(len(b)) > limit {
		e = errors.New("input exceeds the supported size")
	}
	return b, e
}

type donorContents struct {
	readable    int
	rows        []preset
	skipped     int
	unavailable []string
}

func readDonorSlot(f *zip.File, supported map[uint32]bool) ([]preset, int, error) {
	reader, err := f.Open()
	if err != nil {
		return nil, 0, err
	}
	b, err := readBound(reader, maxStory)
	closeErr := reader.Close()
	if err != nil {
		return nil, 0, err
	}
	if closeErr != nil {
		return nil, 0, closeErr
	}
	return extract(b, supported)
}

func donorFile(name string, supported map[uint32]bool) (donorContents, error) {
	var result donorContents
	file, err := os.Open(name)
	if err != nil {
		return result, err
	}
	defer file.Close()
	var sig [4]byte
	if _, err = file.ReadAt(sig[:], 0); err != nil {
		return result, err
	}
	if string(sig[:]) != "PK\x03\x04" {
		b, err := readBound(file, maxStory)
		if err != nil {
			return result, err
		}
		result.rows, result.skipped, err = extract(b, supported)
		if err == nil {
			result.readable = 1
		}
		return result, err
	}
	st, err := file.Stat()
	if err != nil {
		return result, err
	}
	z, err := zip.NewReader(file, st.Size())
	if err != nil {
		return result, err
	}
	var entries []*zip.File
	for _, f := range z.File {
		if storyslot.Archive(f, maxStory) != "" {
			entries = append(entries, f)
		}
	}
	if len(entries) == 0 {
		return result, errors.New("ZIP contains no decoded SARC#### manual save, memory.dat autosave or renamed JSAV story")
	}
	if len(entries) > 64 {
		return result, errors.New("ZIP contains more than 64 candidate story files")
	}
	sort.SliceStable(entries, func(i, j int) bool { return strings.ToLower(entries[i].Name) < strings.ToLower(entries[j].Name) })
	var total uint64
	for _, f := range entries {
		if f.UncompressedSize64 > maxStory {
			result.unavailable = append(result.unavailable, fmt.Sprintf("%s: story exceeds 32 MiB", f.Name))
			continue
		}
		total += f.UncompressedSize64
		if total > maxDecoded {
			return donorContents{}, errors.New("too many decoded story bytes")
		}
		rows, skipped, err := readDonorSlot(f, supported)
		if err != nil {
			result.unavailable = append(result.unavailable, fmt.Sprintf("%s: %v", f.Name, err))
			continue
		}
		result.readable++
		result.rows = append(result.rows, rows...)
		result.skipped += skipped
	}
	if result.readable == 0 {
		return result, fmt.Errorf("no readable vehicle donor in ZIP. %s", strings.Join(result.unavailable, "; "))
	}
	return result, nil
}
