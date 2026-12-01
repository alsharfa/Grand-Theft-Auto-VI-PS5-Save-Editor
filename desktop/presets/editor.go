package presets

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"strings"
)

const nativeSourceHash = "3628fb32f4b609e4cb4203eec3bfce0283ed7438d9a66740294bbee3df9f2759"
const originalPresetHash = "000b28553e3d229c573006b5fcb1bab8df412285db3501759d8aef8a4f385c78"
const parserRVA = 0x565829
const readOnly = 0x40000040
const originalHeader = 0xb744f9
const originalLength = 141805

var operandOffsets = []int{3, 17, 48}
var parserBytes, _ = hex.DecodeString("488d05c9046100488944247048c7442478ed2902000f57c00f11842480000000488984249000000048c7842498000000ed290200")

type section struct {
	header                     int
	rva, size, off, raw, flags uint32
}
type app struct {
	data            []byte
	opt             int
	textOff         int
	catalog         section
	page, alignment uint32
	rawJSON         []byte
	known           map[place]bool
	supported       map[uint32]bool
	progressionDLL  string
}

func hash(b []byte) string { return fmt.Sprintf("%x", sha256.Sum256(b)) }
func aligned(v uint64, n uint32) (uint32, error) {
	if n == 0 || n&(n-1) != 0 {
		return 0, errors.New("invalid section alignment")
	}
	v = (v + uint64(n) - 1) &^ uint64(n-1)
	if v > math.MaxUint32 {
		return 0, errors.New("expanded editor is too large")
	}
	return uint32(v), nil
}
func isApp(data []byte) (*app, error) {
	bad := errors.New("use a supported Vehicle Presets, Focus or Fitness edition of the Windows editor, or its copy created by this importer")
	if len(data) < 1024 || string(data[:2]) != "MZ" {
		return nil, bad
	}
	pe := int(le.Uint32(data[60:]))
	if pe > len(data)-264 || string(data[pe:pe+4]) != "PE\x00\x00" || le.Uint16(data[pe+4:]) != 0x8664 {
		return nil, bad
	}
	opt := pe + 24
	if le.Uint16(data[opt:]) != 0x20b || le.Uint32(data[opt+64:]) != 0 || le.Uint64(data[opt+144:]) != 0 {
		return nil, bad
	}
	count := int(le.Uint16(data[pe+6:]))
	table := opt + int(le.Uint16(data[pe+20:]))
	if count < 8 || count > 20 || table > len(data)-count*40 {
		return nil, bad
	}
	sections := map[string]section{}
	for i := 0; i < count; i++ {
		h := table + i*40
		sec := section{h, le.Uint32(data[h+12:]), le.Uint32(data[h+8:]), le.Uint32(data[h+20:]), le.Uint32(data[h+16:]), le.Uint32(data[h+36:])}
		if uint64(sec.off)+uint64(sec.raw) > uint64(len(data)) {
			return nil, bad
		}
		key := strings.TrimRight(string(data[h:h+8]), "\x00")
		if _, dup := sections[key]; dup {
			return nil, bad
		}
		sections[key] = sec
	}
	t, ok := sections[".text"]
	if !ok || t.off != 0x400 || t.rva != 0x1000 || t.raw != 0x676400 {
		return nil, bad
	}
	c, ok := sections[".vehdata"]
	if !ok || c.flags != readOnly || c.size == 0 || c.raw < c.size || c.header != table+(count-1)*40 || uint64(c.off)+uint64(c.raw) != uint64(len(data)) {
		return nil, bad
	}
	if originalHeader+originalLength > len(data) || hash(data[originalHeader:originalHeader+originalLength]) != originalPresetHash {
		return nil, bad
	}
	text := bytes.Clone(data[t.off : t.off+t.raw])
	relative := parserRVA - int(t.rva)
	location := relative + int(t.off)
	active := data[location : location+len(parserBytes)]
	for _, k := range operandOffsets {
		copy(text[relative+k:relative+k+4], parserBytes[k:k+4])
	}
	textDigest := hash(text)
	writer, hasWriter := progressionWriters[textDigest]
	switch {
	case hasWriter:
		// The Focus edition has an additional import table that the vehicle
		// data writer must preserve verbatim.
		im, found := sections[".fimport"]
		if !found || im.flags != 0xc0000040 || im.size == 0 || im.size > im.raw || hash(data[im.off:im.off+im.size]) != writer.imports {
			return nil, bad
		}
	case textDigest == nativeSourceHash:
		if _, unexpected := sections[".fimport"]; unexpected {
			return nil, bad
		}
	default:
		return nil, bad
	}
	target := int64(parserRVA+7) + int64(int32(le.Uint32(active[3:])))
	if target != int64(c.rva) || le.Uint32(active[17:]) != c.size || le.Uint32(active[48:]) != c.size {
		return nil, bad
	}
	cat := data[c.off : c.off+c.size]
	var rows []preset
	if len(cat) > 50<<20 || json.Unmarshal(cat, &rows) != nil || len(rows) < 28 {
		return nil, bad
	}
	var original []preset
	if json.Unmarshal(data[originalHeader:originalHeader+originalLength], &original) != nil || len(original) != 28 {
		return nil, bad
	}
	known := map[place]bool{}
	supported := map[uint32]bool{defaultGarage: true}
	for i, p := range rows {
		if i < len(original) {
			w1, _ := json.Marshal(p)
			w2, _ := json.Marshal(original[i])
			if !bytes.Equal(w1, w2) {
				return nil, bad
			}
		}
		if len(p.Body) < 100 || len(p.Body) > 2*65536 {
			return nil, fmt.Errorf("preset %d has an invalid vehicle body length", i+1)
		}
		body, err := hex.DecodeString(p.Body)
		model, valid := checkedBodyModel(body, p.CRC)
		if err != nil || !valid || model != p.Model {
			return nil, fmt.Errorf("preset %d has a damaged or mismatched vehicle body", i+1)
		}
		key := p.key()
		if known[key] {
			return nil, bad
		}
		known[key] = true
		if !p.Street && p.Garage != 0 {
			supported[p.Garage] = true
		}
	}
	return &app{data, opt, location, c, le.Uint32(data[opt+32:]), le.Uint32(data[opt+36:]), cat, known, supported, writer.dll}, nil
}
func (a *app) build(rows []preset) ([]byte, error) {
	trim := bytes.TrimSpace(a.rawJSON)
	if len(trim) < 2 || trim[len(trim)-1] != ']' {
		return nil, errors.New("incomplete existing vehicle catalogue")
	}
	extra, e := json.Marshal(rows)
	if e != nil {
		return nil, e
	}
	var buf bytes.Buffer
	buf.Grow(len(trim) + len(extra))
	buf.Write(trim[:len(trim)-1])
	buf.WriteByte(',')
	buf.Write(extra[1:])
	data := buf.Bytes()
	if len(data) > 50<<20 {
		return nil, errors.New("vehicle catalogue exceeds supported size")
	}
	c := a.catalog
	raw, e := aligned(uint64(len(data)), a.alignment)
	if e != nil {
		return nil, e
	}
	image, e := aligned(uint64(c.rva)+uint64(raw), a.page)
	if e != nil {
		return nil, e
	}
	n := int(c.off) + int(raw)
	if n > 256<<20 {
		return nil, errors.New("expanded editor exceeds supported size")
	}
	result := make([]byte, n)
	copy(result, a.data[:c.off])
	copy(result[c.off:], data)
	le.PutUint32(result[c.header+8:], uint32(len(data)))
	le.PutUint32(result[c.header+16:], raw)
	le.PutUint32(result[a.opt+56:], image)
	init := int64(le.Uint32(a.data[a.opt+8:])) - int64(c.raw) + int64(raw)
	if init < 0 || init > math.MaxUint32 {
		return nil, errors.New("invalid section size")
	}
	le.PutUint32(result[a.opt+8:], uint32(init))
	for _, off := range operandOffsets[1:] {
		le.PutUint32(result[a.textOff+off:], uint32(len(data)))
	}
	reopened, e := isApp(result)
	if e != nil || len(reopened.known) != len(a.known)+len(rows) {
		return nil, errors.New("updated editor failed preset validation")
	}
	for _, r := range rows {
		if !reopened.known[r.key()] {
			return nil, errors.New("updated editor lost a placement")
		}
	}
	return result, nil
}
