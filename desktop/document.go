package main

import (
	"archive/zip"
	"bytes"
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"gta-character-editor/internal/storyslot"
)

type Field struct {
	ID, Group, Name, Note string
	Jason, Lucia          *int64
	Min, Max              int64
	Limits                map[string]fieldRange
	SkipCopy, Reapply     bool
	RepairOwners          map[string]bool
	WornName              map[string]string
	Write                 func(*Story, string, int64) error
}

func (f Field) RepairFor(who string) bool { return f.RepairOwners[who] }

type Change struct {
	Slot, ID, Who string
	Value         int64
}
type loadedSlot struct {
	member   *zip.File
	original []byte
	story    *Story
}
type Document struct {
	path         string
	digest       [32]byte
	archive      *zip.Reader
	slots        map[string]loadedSlot
	archiveNotes []string
}

const manualSlot = storyslot.Manual
const autoSlot = storyslot.Auto
const standaloneSlot = storyslot.Standalone
const maxDocumentBytes = 512 << 20
const maxStoryBytes = 64 << 20

var errExpandedArchiveLimit = errors.New("expanded story slots in this ZIP exceed 512 MiB combined")

func OpenDocument(path string) (*Document, error) {
	f, e := os.Open(path)
	if e != nil {
		return nil, e
	}
	defer f.Close()
	info, e := f.Stat()
	if e != nil {
		return nil, e
	}
	if !info.Mode().IsRegular() || info.Size() > maxDocumentBytes {
		return nil, errors.New("choose a regular story file or decoded ZIP under 512 MiB")
	}
	data, e := io.ReadAll(io.LimitReader(f, maxDocumentBytes+1))
	if e != nil {
		return nil, e
	}
	return openBytes(path, data)
}
func openBytes(path string, data []byte) (*Document, error) {
	if len(data) > maxDocumentBytes {
		return nil, errors.New("the document exceeds 512 MiB")
	}
	d := &Document{path: path, digest: sha256.Sum256(data), slots: make(map[string]loadedSlot)}
	add := func(slot, name string, member *zip.File, b []byte) error {
		s, e := parseStory(b)
		if e != nil {
			return fmt.Errorf("%s: %w", name, e)
		}
		d.slots[slot] = loadedSlot{member, b, s}
		return nil
	}
	if bytes.HasPrefix(data, []byte("JSAV")) {
		id := storyslot.Name(path)
		if id == "" {
			id = standaloneSlot
		}
		if e := add(id, filepath.Base(path), nil, data); e != nil {
			return nil, e
		}
		return d, nil
	}
	zr, e := zip.NewReader(bytes.NewReader(data), int64(len(data)))
	if e != nil {
		return nil, errors.New("open a decoded JSAV story save or its ZIP archive")
	}
	d.archive = zr
	seen := make(map[string]string)
	customPaths := map[string]*zip.File{}
	var expanded uint64
	for _, f := range zr.File {
		slot := storyslot.Archive(f, maxStoryBytes)
		if slot == "" {
			continue
		}
		if earlier, dup := seen[slot]; dup {
			return nil, fmt.Errorf("more than one candidate for %s (%s, %s); open the intended file separately", slot, earlier, f.Name)
		}
		seen[slot] = f.Name
		if strings.HasPrefix(slot, standaloneSlot+" (") {
			customPaths[strings.ToLower(strings.ReplaceAll(f.Name, "\\", "/"))] = f
		}
		body, err := readArchiveStory(f, expanded)
		if errors.Is(err, errExpandedArchiveLimit) {
			return nil, err
		}
		if err == nil {
			err = add(slot, f.Name, f, body)
		}
		if err != nil {
			d.archiveNotes = append(d.archiveNotes, fmt.Sprintf("%s in %q cannot be edited (%s). Export preserves the source member, including any existing damage.", slot, f.Name, err))
			continue
		}
		expanded += uint64(len(body))
	}
	// Two ZIP members may collide on Windows even when only one is readable
	// as a renamed story. Avoid an ambiguous restore after extraction.
	if len(customPaths) != 0 {
		for _, f := range zr.File {
			key := strings.ToLower(strings.ReplaceAll(f.Name, "\\", "/"))
			if other := customPaths[key]; other != nil && other != f {
				return nil, fmt.Errorf("more than one candidate for the same named save (%q, %q); open the intended file separately", other.Name, f.Name)
			}
		}
	}
	if len(d.slots) == 0 {
		if len(d.archiveNotes) != 0 {
			return nil, fmt.Errorf("ZIP contains no readable story slot. %s", strings.Join(d.archiveNotes, " "))
		}
		return nil, errors.New("ZIP contains no decoded SARC#### manual save, memory.dat autosave or renamed JSAV story")
	}
	return d, nil
}
func checkStoryBudget(size, retained uint64) error {
	if size > maxStoryBytes {
		return errors.New("expanded story exceeds 64 MiB")
	}
	if retained > maxDocumentBytes || size > maxDocumentBytes-retained {
		return errExpandedArchiveLimit
	}
	return nil
}
func readArchiveStory(f *zip.File, retained uint64) ([]byte, error) {
	if err := checkStoryBudget(f.UncompressedSize64, retained); err != nil {
		return nil, err
	}
	r, err := f.Open()
	if err != nil {
		return nil, err
	}
	defer r.Close()
	// Bound the read as well as the declared size, before retaining decompressed data.
	limit := min(uint64(maxStoryBytes), uint64(maxDocumentBytes)-retained)
	b, err := io.ReadAll(io.LimitReader(r, int64(limit)+1))
	if err != nil {
		return nil, err
	}
	if err = checkStoryBudget(uint64(len(b)), retained); err != nil {
		return nil, err
	}
	return b, nil
}
func (d *Document) Slots() []string {
	var v []string
	for id := range d.slots {
		if id != autoSlot && id != standaloneSlot {
			v = append(v, id)
		}
	}
	slices.Sort(v)
	for _, id := range []string{autoSlot, standaloneSlot} {
		if _, ok := d.slots[id]; ok {
			v = append(v, id)
		}
	}
	return v
}
func fieldsFor(s *Story) ([]Field, []string, error) {
	var fields []Field
	var notes []string
	for _, fn := range []func(*Story) ([]Field, []string){walletFields, statFields, inventoryFields} {
		list, notices := fn(s)
		fields = append(fields, list...)
		notes = append(notes, notices...)
	}
	seen := map[string]bool{}
	for _, f := range fields {
		if f.ID == "" || seen[f.ID] {
			return nil, nil, fmt.Errorf("duplicate or missing field ID %q", f.ID)
		}
		seen[f.ID] = true
	}
	return fields, notes, nil
}
func (d *Document) Fields(slot string) ([]Field, []string, error) {
	l, ok := d.slots[slot]
	if !ok {
		return nil, nil, fmt.Errorf("unknown slot %q", slot)
	}
	fields, notes, err := fieldsFor(l.story)
	return fields, append(notes, d.archiveNotes...), err
}
func amount(f Field, who string) *int64 {
	switch who {
	case "Jason":
		return f.Jason
	case "Lucia":
		return f.Lucia
	}
	return nil
}
func fieldIndex(s *Story) (map[string]Field, error) {
	fs, _, e := fieldsFor(s)
	if e != nil {
		return nil, e
	}
	idx := make(map[string]Field, len(fs))
	for _, f := range fs {
		idx[f.ID] = f
	}
	return idx, nil
}
func (d *Document) editedSlots(changes []Change) (map[string][]byte, error) {
	if len(changes) == 0 {
		return nil, errors.New("queue at least one change")
	}
	grouped := map[string][]Change{}
	seen := map[[3]string]bool{}
	for _, c := range changes {
		if _, ok := d.slots[c.Slot]; !ok {
			return nil, fmt.Errorf("unknown save slot %q", c.Slot)
		}
		key := [3]string{c.Slot, c.ID, c.Who}
		if seen[key] {
			return nil, fmt.Errorf("duplicate change for %s", c.ID)
		}
		seen[key] = true
		grouped[c.Slot] = append(grouped[c.Slot], c)
	}
	out := map[string][]byte{}
	for _, id := range d.Slots() {
		updates := grouped[id]
		if len(updates) == 0 {
			continue
		}
		s, e := parseStory(d.slots[id].original)
		if e != nil {
			return nil, e
		}
		s.fixedFooter = d.slots[id].story.fixedFooter
		idx, e := fieldIndex(s)
		if e != nil {
			return nil, e
		}
		for _, c := range updates {
			f, ok := idx[c.ID]
			if !ok || f.Write == nil || amount(f, c.Who) == nil {
				return nil, fmt.Errorf("%s: %s is unavailable for %s", id, c.ID, c.Who)
			}
			lo, hi := f.RangeFor(c.Who)
			if c.Value < lo || c.Value > hi {
				return nil, fmt.Errorf("%s: enter a value from %d to %d", f.Name, lo, hi)
			}
			if *amount(f, c.Who) == c.Value && !f.RepairFor(c.Who) {
				continue
			}
			if e = f.Write(s, c.Who, c.Value); e != nil {
				return nil, fmt.Errorf("%s / %s / %s: %w", id, c.Who, f.Name, e)
			}
		}
		out[id], e = s.bytes()
		if e != nil {
			return nil, e
		}
	}
	return out, nil
}
func (d *Document) pack(slots map[string][]byte) ([]byte, error) {
	if d.archive == nil {
		return slots[d.Slots()[0]], nil
	}
	var buf bytes.Buffer
	w := zip.NewWriter(&buf)
	if e := w.SetComment(d.archive.Comment); e != nil {
		return nil, e
	}
	changedMembers := make(map[*zip.File][]byte, len(slots))
	for slot, data := range slots {
		changedMembers[d.slots[slot].member] = data
	}
	for _, file := range d.archive.File {
		data, changed := changedMembers[file]
		if !changed {
			if e := w.Copy(file); e != nil {
				return nil, e
			}
			continue
		}
		h := file.FileHeader
		// The original DOS timestamp and its optional extended fields are already
		// preserved in the copied header. CreateHeader would otherwise append
		// another extended timestamp on every export.
		h.Modified = time.Time{}
		dst, e := w.CreateHeader(&h)
		if e != nil {
			return nil, e
		}
		if _, e = dst.Write(data); e != nil {
			return nil, e
		}
	}
	if e := w.Close(); e != nil {
		return nil, e
	}
	return buf.Bytes(), nil
}

// verifyArchive checks the envelope and every record outside an edited slot.
// Raw compressed data also protects opaque companion files using an unknown codec.
func (d *Document) verifyArchive(re *Document, changes []Change) error {
	if d.archive == nil && re.archive == nil {
		return nil
	}
	if d.archive == nil || re.archive == nil || d.archive.Comment != re.archive.Comment || len(d.archive.File) != len(re.archive.File) {
		return errors.New("the reopened ZIP's structure or comment changed")
	}
	touched := make(map[*zip.File]bool)
	for _, c := range changes {
		touched[d.slots[c.Slot].member] = true
	}
	for i, src := range d.archive.File {
		dst := re.archive.File[i]
		if src.Name != dst.Name || src.Comment != dst.Comment || src.ModifiedDate != dst.ModifiedDate || src.ModifiedTime != dst.ModifiedTime || src.ExternalAttrs != dst.ExternalAttrs || src.Method != dst.Method || !bytes.Equal(src.Extra, dst.Extra) {
			return fmt.Errorf("reopened ZIP member metadata changed: %s", src.Name)
		}
		if touched[src] {
			continue
		}
		if src.CRC32 != dst.CRC32 || src.CompressedSize64 != dst.CompressedSize64 || src.UncompressedSize64 != dst.UncompressedSize64 || src.Flags != dst.Flags || src.CreatorVersion != dst.CreatorVersion || src.ReaderVersion != dst.ReaderVersion {
			return fmt.Errorf("untouched ZIP member header changed: %s", src.Name)
		}
		var digests [2][sha256.Size]byte
		for j, f := range []*zip.File{src, dst} {
			raw, e := f.OpenRaw()
			if e != nil {
				return e
			}
			h := sha256.New()
			if _, e = io.Copy(h, raw); e != nil {
				return e
			}
			h.Sum(digests[j][:0])
		}
		if digests[0] != digests[1] {
			return fmt.Errorf("untouched ZIP member data changed: %s", src.Name)
		}
	}
	return nil
}

// verifiedCopy parses the exact output from disk, retaining information that
// its contents alone cannot distinguish (e.g. a fixed five-byte footer that
// happens to end at a 16-byte boundary). Used only for this document's export.
func (d *Document) verifiedCopy(data []byte, changes []Change) (*Document, error) {
	re, e := openBytes(d.path, data)
	if e != nil {
		return nil, e
	}
	if d.archive == nil && re.archive == nil {
		oldID, parsedID := d.Slots()[0], re.Slots()[0]
		if oldID != parsedID {
			slot := re.slots[parsedID]
			delete(re.slots, parsedID)
			re.slots[oldID] = slot
		}
	}
	if e = d.verifyReopened(re, changes); e != nil {
		return nil, e
	}
	return re, nil
}
func (d *Document) verify(data []byte, changes []Change) error {
	_, err := d.verifiedCopy(data, changes)
	return err
}
func (d *Document) verifyReopened(re *Document, changes []Change) error {
	if e := d.verifyArchive(re, changes); e != nil {
		return e
	}
	if !slices.Equal(d.archiveNotes, re.archiveNotes) {
		return errors.New("unavailable archive members changed during export")
	}
	if !slices.Equal(re.Slots(), d.Slots()) {
		return errors.New("reopened save slot list changed")
	}
	targets := map[[3]string]int64{}
	for _, c := range changes {
		targets[[3]string{c.Slot, c.ID, c.Who}] = c.Value
	}
	for _, slot := range d.Slots() {
		src, dst := d.slots[slot].story, re.slots[slot].story
		footer := 16 - dst.jsonEnd%16
		if src.fixedFooter {
			footer = 5
		}
		if len(dst.source)-dst.jsonEnd != footer {
			return fmt.Errorf("unexpected terminator after reopening %s", slot)
		}
		dst.fixedFooter = src.fixedFooter
		touched := false
		for _, c := range changes {
			if c.Slot == slot {
				touched = true
				break
			}
		}
		if !touched {
			if !bytes.Equal(d.slots[slot].original, re.slots[slot].original) {
				return errors.New("unselected save slot changed")
			}
			continue
		}
		old, e := fieldIndex(d.slots[slot].story)
		if e != nil {
			return e
		}
		after, e := fieldIndex(re.slots[slot].story)
		if e != nil {
			return e
		}
		for id, f := range old {
			for _, who := range []string{"Jason", "Lucia"} {
				target, changed := targets[[3]string{slot, id, who}]
				if !changed {
					ptr := amount(f, who)
					if ptr == nil {
						continue
					}
					target = *ptr
				}
				if changed && after[id].RepairFor(who) {
					return fmt.Errorf("the requested %s / %s / %s repair still has conflicting records after read-back", slot, who, f.Name)
				}
				p := amount(after[id], who)
				if p == nil || *p != target {
					return fmt.Errorf("read-back mismatch for %s / %s / %s, expected %d", slot, who, f.Name, target)
				}
			}
		}
	}
	return nil
}
func (d *Document) suggestedCopyName() string {
	name := filepath.Base(d.path)
	ext := filepath.Ext(name)
	if d.archive != nil {
		return strings.TrimSuffix(name, ext) + "_edited.zip"
	}
	for strings.EqualFold(ext, ".zip") {
		// A downloaded raw JSAV may have an archive suffix. Recover its
		// underlying name (e.g. memory.dat.zip) for the loose-file export.
		name = strings.TrimSuffix(name, ext)
		ext = filepath.Ext(name)
	}
	return strings.TrimSuffix(name, ext) + "_edited" + ext
}

func (d *Document) Export(path string, changes []Change) error {
	_, err := d.ExportCopy(path, changes)
	return err
}

// ExportCopy publishes an independently verified copy and returns that same
// parsed document for continued editing. The original stays open on failure.
func (d *Document) ExportCopy(path string, changes []Change) (*Document, error) {
	if path == "" {
		return nil, errors.New("choose a new output filename")
	}
	if d.archive != nil && !strings.EqualFold(filepath.Ext(path), ".zip") {
		return nil, errors.New("use .zip for the exported archive")
	}
	if d.archive == nil && strings.EqualFold(filepath.Ext(path), ".zip") {
		return nil, errors.New("a standalone story keeps its JSAV format; choose a name without .zip")
	}
	if _, e := os.Lstat(path); e == nil {
		return nil, errors.New("that output already exists; use a new filename or an empty folder")
	} else if !os.IsNotExist(e) {
		return nil, e
	}
	source, e := os.Open(d.path)
	if e != nil {
		return nil, e
	}
	h := sha256.New()
	_, e = io.Copy(h, source)
	source.Close()
	if e != nil {
		return nil, e
	}
	if !bytes.Equal(h.Sum(nil), d.digest[:]) {
		return nil, errors.New("the source changed after it was opened; reopen it before exporting")
	}
	slots, e := d.editedSlots(changes)
	if e != nil {
		return nil, e
	}
	data, e := d.pack(slots)
	if e != nil {
		return nil, e
	}
	tmp, e := os.CreateTemp(filepath.Dir(path), ".gta-verify-*")
	if e != nil {
		return nil, e
	}
	tempName := tmp.Name()
	defer os.Remove(tempName)
	_, e = tmp.Write(data)
	if e == nil {
		e = tmp.Sync()
	}
	ce := tmp.Close()
	if e != nil {
		return nil, e
	}
	if ce != nil {
		return nil, ce
	}
	reread, e := os.ReadFile(tempName)
	if e != nil {
		return nil, e
	}
	if !bytes.Equal(data, reread) {
		return nil, errors.New("export verification failed while reading the output file")
	}
	re, e := d.verifiedCopy(reread, changes)
	if e != nil {
		return nil, e
	}
	if e = publishExclusive(tempName, path); e != nil {
		return nil, e
	}
	re.path = path
	if re.archive == nil {
		oldID := re.Slots()[0]
		slot := re.slots[oldID]
		id := storyslot.Name(path)
		if id == "" {
			id = oldID
		}
		delete(re.slots, oldID)
		re.slots[id] = slot
	}
	return re, nil
}
