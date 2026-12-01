package presets

import (
	"archive/zip"
	"bytes"
	"encoding/json"
	"hash/crc32"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func raw(v any) json.RawMessage {
	b, e := json.Marshal(v)
	if e != nil {
		panic(e)
	}
	return b
}

func TestVehicleBody(t *testing.T) {
	b := make([]byte, 64)
	le.PutUint32(b, uint32(len(b)))
	le.PutUint32(b[8:], 10)
	le.PutUint32(b[12:], 1)
	le.PutUint32(b[20:], 0x11223344)
	octets := make([]int16, len(b))
	for i, n := range b {
		octets[i] = int16(n)
	}
	payload := raw(object{"$content": raw("char_array"), "$data": raw(octets)})
	body := object{"$0x1b60404d": raw(1), "$0x68c27e33": raw(1), "$0x08ccb621": payload, "$0x5405a4f4": raw(crc32.ChecksumIEEE(b))}
	_, valid, err := decodeRecord(body)
	if err != nil || valid.model != 0x11223344 {
		t.Fatal("valid record", err)
	}
	for _, test := range []struct {
		field string
		value json.RawMessage
	}{
		{"$0x5405a4f4", raw(0)}, {"$0x68c27e33", raw(2)}, {"$0x1b60404d", raw(0)},
		{"$0x08ccb621", raw(object{"$content": raw("char_array"), "$data": raw([]int16{1})})},
	} {
		copy := object{}
		for k, v := range body {
			copy[k] = v
		}
		copy[test.field] = test.value
		if _, _, err := decodeRecord(copy); err == nil {
			t.Fatalf("accepted invalid %s", test.field)
		}
	}
}

func TestInvalidInput(t *testing.T) {
	for _, data := range [][]byte{{}, []byte("JSAV"), make([]byte, 20), []byte("MZwrong")} {
		if _, err := parseBlocks(data); err == nil {
			t.Fatal("unexpectedly accepted story")
		}
		if _, err := isApp(data); err == nil {
			t.Fatal("unexpectedly accepted editor")
		}
	}
	var b bytes.Buffer
	z := zip.NewWriter(&b)
	f, e := z.Create("profile/SARC0000")
	if e != nil {
		t.Fatal(e)
	}
	if _, e = f.Write([]byte("not a decoded save")); e != nil {
		t.Fatal(e)
	}
	if e = z.Close(); e != nil {
		t.Fatal(e)
	}
	p := filepath.Join(t.TempDir(), "donor.zip")
	if e = os.WriteFile(p, b.Bytes(), 0644); e != nil {
		t.Fatal(e)
	}
	if _, e = donorFile(p, map[uint32]bool{defaultGarage: true}); e == nil {
		t.Fatal("accepted a ZIP without a decoded story")
	}
}

// A small format fixture with one linked outside vehicle. Its binary body is
// synthetic and is only used to exercise the importer's read/copy/reopen path.
func singleCarStory(t *testing.T, model uint32) []byte {
	t.Helper()
	body := make([]byte, 64)
	le.PutUint32(body, uint32(len(body)))
	le.PutUint32(body[8:], 10)
	le.PutUint32(body[12:], 1)
	le.PutUint32(body[20:], model)
	octets := make([]int16, len(body))
	for i, b := range body {
		octets[i] = int16(b)
	}
	vehicle := object{
		"$0x1b60404d": raw(17), "$0x68c27e33": raw(1),
		"$0x08ccb621": raw(object{"$content": raw("char_array"), "$data": raw(octets)}),
		"$0x5405a4f4": raw(crc32.ChecksumIEEE(body)),
	}
	carRow := object{id: raw([]int{9001}), parent: raw([]int{0}), link: raw([]int{17}), garage: raw([]int{0})}
	for _, field := range fields {
		carRow[field] = raw([]int{1})
	}
	for _, flag := range []string{"$0x63b44f39", "$0x953769aa"} {
		carRow[flag] = raw([]bool{true})
	}
	group := object{
		ownerID: raw(-1073741822), cars: raw(carRow),
		primary:  raw(object{id: raw([]int{18}), tag: raw([]int{25}), kind: raw([]int{8}), parent: raw([]int{0})}),
		registry: raw([]int{18}), index: raw([]int{1, 2}),
	}
	inventoryJSON := raw(object{"$0x7a47cb05": raw(object{invRoot: raw(object{"$0x789bdd41": raw([]object{group})})})})
	vehiclesJSON := raw(object{"$0x7a47cb05": raw(object{vehiclesRoot: raw(object{"$0x74b31be3": raw([]object{vehicle})})})})
	story := make([]byte, 64)
	copy(story, "JSAV")
	le.PutUint32(story[4:], 3)
	le.PutUint32(story[8:], 2)
	story = append(story, "{\"CodeSaveBlocks\":[\r\n"...)
	for i, block := range []struct {
		key  uint32
		json []byte
	}{{0xd3f59a5e, inventoryJSON}, {0x7e56d644, vehiclesJSON}} {
		if i > 0 {
			story = append(story, ",\r\n"...)
		}
		h := story[16+i*20:]
		le.PutUint32(h, block.key)
		le.PutUint32(h[4:], 1)
		le.PutUint32(h[12:], uint32(len(story)))
		le.PutUint32(h[16:], uint32(len(block.json)))
		story = append(story, block.json...)
	}
	story = append(story, "],\r\n\"ScriptSaveBlocks\":[\r\n]\r\n}"...)
	return append(story, make([]byte, 16-len(story)%16)...)
}

func donorZip(t *testing.T, entry string, story []byte) string {
	t.Helper()
	var archive bytes.Buffer
	w := zip.NewWriter(&archive)
	member, err := w.Create(entry)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := member.Write(story); err != nil {
		t.Fatal(err)
	}
	if err := w.Close(); err != nil {
		t.Fatal(err)
	}
	p := filepath.Join(t.TempDir(), "donor.zip")
	if err := os.WriteFile(p, archive.Bytes(), 0600); err != nil {
		t.Fatal(err)
	}
	return p
}

func TestDonorMemberNames(t *testing.T) {
	const model = 0x00675ed7
	story := singleCarStory(t, model)
	for _, name := range []string{"memory.dat", "profile/MeMoRy.DAT", `profile\MEMORY.DAT`, "profile/SARC0000", "profile/SARC0000_edited", "memory_edited (2).dat", "profile/SARC0000_bank_edited (1)", "My backup.jsav", "profile/garage.dat", `profile\Sunday backup`, "profile/SARC00001", "memory1dat"} {
		t.Run(name, func(t *testing.T) {
			contents, err := donorFile(donorZip(t, name, story), nil)
			rows, skips := contents.rows, contents.skipped
			if err != nil || contents.readable != 1 || skips != 0 || len(rows) != 1 || rows[0].Model != model {
				t.Fatalf("want one vehicle, got %d, skipped %d, error %v", len(rows), skips, err)
			}
		})
	}
	for _, name := range []string{"memory.dat.bak", "sidecar.json"} {
		if _, err := donorFile(donorZip(t, name, story), nil); err == nil {
			t.Errorf("incorrectly used unrelated member %q", name)
		}
	}
	for _, name := range []string{"memory1dat", "PARAM.dat", "profile/SARC00001", "description.jsav"} {
		if _, err := donorFile(donorZip(t, name, bytes.Repeat([]byte("sidecar"), 8)), nil); err == nil || !strings.Contains(err.Error(), "no decoded") {
			t.Errorf("unexpected result for file without JSAV signature %q: %v", name, err)
		}
	}
}
