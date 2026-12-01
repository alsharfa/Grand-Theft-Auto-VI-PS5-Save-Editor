package main

import (
	"fmt"
	"path/filepath"
)

type cargoSlot struct {
	Name   string        `json:"name"`
	Fields []bridgeField `json:"fields"`
	Notes  []string      `json:"notes"`
}

// The Vehicles view is an independent read. A different file must never
// replace the document that holds unexported edits in Characters.
func (s *bridgeState) cargoView(fingerprint string) (any, error) {
	doc := s.doc
	if doc == nil || fmt.Sprintf("%x", doc.digest) != fingerprint {
		name, err := s.pick(nil)
		if err != nil || name == "" {
			return nil, err
		}
		doc, err = OpenDocument(name)
		if err != nil {
			return nil, err
		}
	}
	result := struct {
		Name  string      `json:"name"`
		Slots []cargoSlot `json:"slots"`
	}{Name: filepath.Base(doc.path)}
	for _, slot := range doc.Slots() {
		pair, err := readInvPair(doc.slots[slot].story)
		row := cargoSlot{Name: slot, Fields: []bridgeField{}}
		if err != nil {
			row.Notes = []string{err.Error()}
		} else {
			fields, _ := vehicleStorageFields(pair)
			row.Fields = bridgeFields(fields)
			row.Notes = pair.notes
		}
		result.Slots = append(result.Slots, row)
	}
	return result, nil
}
