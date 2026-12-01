package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"path/filepath"
)

const bridgeMaxLine = 2 << 20
const bridgeMaxChanges = 2048

type bridgeRequest struct {
	ID       int64         `json:"id"`
	Op       string        `json:"op"`
	Document string        `json:"document"`
	Slot     string        `json:"slot"`
	Group    string        `json:"group"`
	Changes  []bridgeInput `json:"changes"`
}

type bridgeInput struct {
	Slot  string `json:"slot"`
	ID    string `json:"id"`
	Who   string `json:"who"`
	Value *int64 `json:"value"`
}

type bridgeChange struct {
	Slot  string `json:"slot"`
	ID    string `json:"id"`
	Who   string `json:"who"`
	Value int64  `json:"value"`
}

func bridgeEdits(changes []bridgeInput) ([]Change, error) {
	if len(changes) > bridgeMaxChanges {
		return nil, fmt.Errorf("queue up to %d edits", bridgeMaxChanges)
	}
	out := make([]Change, 0, len(changes))
	for _, c := range changes {
		if c.Slot == "" || c.ID == "" || (c.Who != "Jason" && c.Who != "Lucia") || c.Value == nil {
			return nil, errors.New("each edit needs a slot, field, character and integer value")
		}
		out = append(out, Change{c.Slot, c.ID, c.Who, *c.Value})
	}
	return out, nil
}

func changeDTO(c Change) bridgeChange { return bridgeChange{c.Slot, c.ID, c.Who, c.Value} }

type bridgeRange struct {
	Min int64 `json:"min"`
	Max int64 `json:"max"`
}

type bridgeField struct {
	ID           string                 `json:"id"`
	Group        string                 `json:"group"`
	Name         string                 `json:"name"`
	Note         string                 `json:"note"`
	Jason        *int64                 `json:"jason"`
	Lucia        *int64                 `json:"lucia"`
	Writable     bool                   `json:"writable"`
	Min          int64                  `json:"min"`
	Max          int64                  `json:"max"`
	Limits       map[string]bridgeRange `json:"limits"`
	RepairOwners []string               `json:"repairOwners"`
	WornName     map[string]string      `json:"wornName"`
}
type bridgeView struct {
	Document string        `json:"document"`
	Name     string        `json:"name"`
	Slots    []string      `json:"slots"`
	Slot     string        `json:"slot"`
	Fields   []bridgeField `json:"fields"`
	Notes    []string      `json:"notes"`
}

type bridgeReviewRow struct {
	bridgeChange
	Group  string `json:"group"`
	Name   string `json:"name"`
	Before int64  `json:"before"`
}
type bridgePreview struct {
	Changes []bridgeReviewRow `json:"changes"`
}

type bridgeReply struct {
	ID     int64  `json:"id"`
	OK     bool   `json:"ok"`
	Result any    `json:"result"`
	Error  string `json:"error,omitempty"`
}
type bridgeState struct {
	// Only the trusted native file picker supplies paths. No request can read
	// arbitrary path contents or choose an output path on the user's behalf.
	pick       func(*Document) (string, error)
	doc        *Document
	generation uint64
}

func bridgeFields(fields []Field) []bridgeField {
	out := make([]bridgeField, 0, len(fields))
	for _, f := range fields {
		row := bridgeField{ID: f.ID, Group: f.Group, Name: f.Name, Note: f.Note, Jason: f.Jason, Lucia: f.Lucia, Writable: f.Write != nil, Min: f.Min, Max: f.Max,
			Limits: map[string]bridgeRange{}, RepairOwners: []string{}, WornName: f.WornName}
		if row.WornName == nil {
			row.WornName = map[string]string{}
		}
		for _, who := range []string{"Jason", "Lucia"} {
			lo, hi := f.RangeFor(who)
			row.Limits[who] = bridgeRange{lo, hi}
			if f.RepairFor(who) {
				row.RepairOwners = append(row.RepairOwners, who)
			}
		}
		out = append(out, row)
	}
	return out
}

func bridgeViewFor(doc *Document, slot string, generation uint64) (bridgeView, error) {
	slots := doc.Slots()
	if slot == "" {
		slot = slots[0]
	}
	fields, notes, err := doc.Fields(slot)
	if err != nil {
		return bridgeView{}, err
	}
	if notes == nil {
		notes = []string{}
	}
	return bridgeView{fmt.Sprintf("%x-%d", doc.digest, generation), filepath.Base(doc.path), slots, slot, bridgeFields(fields), notes}, nil
}

func (s *bridgeState) install(doc *Document, preferred string) (any, error) {
	if _, found := doc.slots[preferred]; !found {
		preferred = ""
	}
	data, err := bridgeViewFor(doc, preferred, s.generation+1)
	if err != nil {
		return nil, err
	}
	s.doc = doc
	s.generation++
	return data, nil
}

func bridgeReview(doc *Document, changes []Change) (bridgePreview, error) {
	if len(changes) == 0 {
		return bridgePreview{}, errors.New("queue at least one change")
	}
	// Review a real in-memory write and read-back, using the same save and
	// archive rules applied again to the final file by ExportCopy.
	touched, err := doc.editedSlots(changes)
	if err != nil {
		return bridgePreview{}, err
	}
	data, err := doc.pack(touched)
	if err != nil {
		return bridgePreview{}, err
	}
	if err = doc.verify(data, changes); err != nil {
		return bridgePreview{}, err
	}
	rows := make([]bridgeReviewRow, 0, len(changes))
	bySlot := make(map[string]map[string]Field)
	for _, c := range changes {
		if _, ok := bySlot[c.Slot]; !ok {
			bySlot[c.Slot], err = fieldIndex(doc.slots[c.Slot].story)
			if err != nil {
				return bridgePreview{}, err
			}
		}
		f := bySlot[c.Slot][c.ID]
		name := f.Name
		if item := f.WornName[c.Who]; item != "" {
			name += " · " + item
		}
		rows = append(rows, bridgeReviewRow{changeDTO(c), f.Group, name, *amount(f, c.Who)})
	}
	return bridgePreview{rows}, nil
}

func (s *bridgeState) handle(q bridgeRequest) (any, error) {
	if q.Op == "cargo" {
		return s.cargoView(q.Document)
	}
	if q.Op == "open" {
		name, err := s.pick(nil)
		if err != nil || name == "" {
			return nil, err
		}
		doc, err := OpenDocument(name)
		if err != nil {
			return nil, err
		}
		return s.install(doc, "")
	}
	if s.doc == nil || q.Document != fmt.Sprintf("%x-%d", s.doc.digest, s.generation) {
		return nil, errors.New("open the save again before using these edits")
	}
	switch q.Op {
	case "fields":
		return bridgeViewFor(s.doc, q.Slot, s.generation)
	case "upgrades", "preview", "save":
		changes, err := bridgeEdits(q.Changes)
		if err != nil {
			return nil, err
		}
		if q.Op == "upgrades" {
			fields, _, err := s.doc.Fields(q.Slot)
			if err != nil {
				return nil, err
			}
			selected := make([]Field, 0, len(fields))
			for _, f := range fields {
				if q.Group == "" || q.Group == uiAllGroups || q.Group == f.Group {
					selected = append(selected, f)
				}
			}
			plan := UpgradePlan(q.Slot, selected, changes)
			items := make([]bridgeChange, 0, len(plan))
			for _, c := range plan {
				items = append(items, changeDTO(c))
			}
			return items, nil
		}
		if q.Op == "preview" {
			return bridgeReview(s.doc, changes)
		}
		if len(changes) == 0 {
			return nil, errors.New("queue at least one change")
		}
		name, err := s.pick(s.doc)
		if err != nil || name == "" {
			return nil, err
		}
		doc, err := s.doc.ExportCopy(name, changes)
		if err != nil {
			return nil, err
		}
		return s.install(doc, q.Slot)
	default:
		return nil, errors.New("unknown character editor request")
	}
}

// The private parent process provides pipes. A newline delimits one UTF-8
// JSON object; a truncated, invalid or oversized request can never run an edit.
func serveCharacterBridge(in io.Reader, out io.Writer, pick func(*Document) (string, error)) error {
	s := bridgeState{pick: pick}
	// Reserve room for the full JSON payload followed by either LF or CRLF.
	lines := bufio.NewReaderSize(in, bridgeMaxLine+2)
	encoder := json.NewEncoder(out)
	discarding := false
	for {
		line, readErr := lines.ReadSlice('\n')
		switch readErr {
		case io.EOF:
			if len(line) == 0 {
				return nil
			}
		case nil:
			line = bytes.TrimSuffix(line[:len(line)-1], []byte("\r"))
		case bufio.ErrBufferFull:
			// This fragment alone exceeds the limit even allowing a trailing CR.
		default:
			return readErr
		}
		if discarding {
			discarding = readErr == bufio.ErrBufferFull
			continue
		}
		if len(line) > bridgeMaxLine {
			// The complete request was never decoded. Use the protocol's zero ID
			// for this framing error and discard the rest without growing the buffer.
			if err := encoder.Encode(bridgeReply{Error: "request line exceeds 2 MiB"}); err != nil {
				return err
			}
			discarding = readErr == bufio.ErrBufferFull
			continue
		}
		decoder := json.NewDecoder(bytes.NewReader(line))
		decoder.DisallowUnknownFields()
		var q bridgeRequest
		err := decoder.Decode(&q)
		if err == nil {
			var extra json.RawMessage
			if decoder.Decode(&extra) != io.EOF {
				err = errors.New("expected exactly one request per line")
			}
		}
		r := bridgeReply{ID: q.ID}
		if err == nil && q.ID < 1 {
			err = errors.New("provide a positive request id")
		}
		if err == nil {
			r.Result, err = s.handle(q)
		}
		if err != nil {
			r.Error = err.Error()
		} else {
			r.OK = true
		}
		if err = encoder.Encode(r); err != nil {
			return err
		}
	}
}
