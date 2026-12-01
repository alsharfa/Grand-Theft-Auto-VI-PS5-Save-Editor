package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"testing/iotest"
)

func TestBridgeRejectsUnknownRequestsBeforePicker(t *testing.T) {
	requests := strings.Join([]string{
		`{"id":1,"op":"open","path":"ignored"}`,
		`{"id":2,"op":"open"} {"id":3,"op":"save"}`,
		`{"id":0,"op":"open"}`,
		`{"id":4,"op":"fields","document":"stale"}`,
		`{"id":5,"op":"open"}`,
	}, "\n")
	picks := 0
	var replies bytes.Buffer
	err := serveCharacterBridge(strings.NewReader(requests), &replies, func(*Document) (string, error) { picks++; return "", nil })
	if err != nil || picks != 1 {
		t.Fatalf("picker count %d, %v", picks, err)
	}
	d := json.NewDecoder(&replies)
	for i := 0; i < 5; i++ {
		var r bridgeReply
		if err = d.Decode(&r); err != nil {
			t.Fatal(err)
		}
		if r.OK != (i == 4) || r.Result != nil || (i != 4 && r.Error == "") {
			t.Fatalf("request %d: %#v", i, r)
		}
	}
	if err = d.Decode(new(bridgeReply)); err != io.EOF {
		t.Fatal(err)
	}
}

func TestBridgeLineLimitAndRecovery(t *testing.T) {
	const open = `{"id":17,"op":"open"}`
	atLimit := open + strings.Repeat(" ", bridgeMaxLine-len(open))
	large := strings.Repeat(" ", 3*bridgeMaxLine) + open
	tests := []struct {
		name   string
		input  string
		wantOK []bool
	}{
		{"LF limit", atLimit + "\n", []bool{true}},
		{"CRLF limit", atLimit + "\r\n", []bool{true}},
		{"EOF limit", atLimit, []bool{true}},
		{"oversize at EOF", atLimit + " ", []bool{false}},
		{"recovery", atLimit + " \n" + atLimit + " \r\n" + large + "\n" + open, []bool{false, false, false, true}},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			picks := 0
			var out bytes.Buffer
			err := serveCharacterBridge(strings.NewReader(tc.input), &out, func(*Document) (string, error) {
				picks++
				return "", nil
			})
			if err != nil {
				t.Fatal(err)
			}
			d := json.NewDecoder(&out)
			wantPicks := 0
			for i, ok := range tc.wantOK {
				var r bridgeReply
				if err := d.Decode(&r); err != nil {
					t.Fatalf("reply %d: %v", i, err)
				}
				if ok {
					wantPicks++
					if !r.OK || r.ID != 17 || r.Error != "" {
						t.Fatalf("reply %d: %#v", i, r)
					}
				} else if r.OK || r.ID != 0 || !strings.Contains(r.Error, "2 MiB") || r.Result != nil {
					t.Fatalf("expected one size error for line %d, got %#v", i, r)
				}
			}
			if picks != wantPicks {
				t.Fatalf("picker invoked %d times, want %d", picks, wantPicks)
			}
			if err := d.Decode(new(bridgeReply)); err != io.EOF {
				t.Fatalf("unexpected trailing reply: %v", err)
			}
		})
	}
}

func TestBridgeLineTransportErrors(t *testing.T) {
	failure := errors.New("pipe closed")
	picker := func(*Document) (string, error) {
		t.Fatal("incomplete or oversized request reached the picker")
		return "", nil
	}
	// A complete-looking JSON fragment followed by a read failure is not a frame.
	in := io.MultiReader(strings.NewReader(`{"id":17,"op":"open"}`), iotest.ErrReader(failure))
	var out bytes.Buffer
	if err := serveCharacterBridge(in, &out, picker); !errors.Is(err, failure) || out.Len() != 0 {
		t.Fatalf("read failure: %v, reply %q", err, out.String())
	}
	reader, writer := io.Pipe()
	reader.CloseWithError(failure)
	defer writer.Close()
	if err := serveCharacterBridge(strings.NewReader(strings.Repeat(" ", bridgeMaxLine+3)), writer, picker); !errors.Is(err, failure) {
		t.Fatalf("size error reply write: %v", err)
	}
}

func TestBridgeFixtureOpenPreviewSave(t *testing.T) {
	src := fixturePath(t)
	original, err := os.ReadFile(src)
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	source := filepath.Join(dir, "SARC0000")
	dest := filepath.Join(dir, "SARC0000_edited")
	if err = os.WriteFile(source, original, 0600); err != nil {
		t.Fatal(err)
	}
	var pick string
	var wasSave bool
	s := bridgeState{pick: func(d *Document) (string, error) { wasSave = d != nil; return pick, nil }}
	pick = source
	r, err := s.handle(bridgeRequest{Op: "open"})
	if err != nil || wasSave {
		t.Fatal("open", err)
	}
	view := r.(bridgeView)
	if view.Name != "SARC0000" || view.Slot != manualSlot || len(view.Fields) == 0 {
		t.Fatal(view.Name, view.Slot)
	}
	// Marshal through the real wire names; the UI must get numbers, flags and limits.
	raw, err := json.Marshal(r)
	if err != nil || !bytes.Contains(raw, []byte(`"repairOwners":`)) || !bytes.Contains(raw, []byte(`"min":`)) {
		t.Fatalf("field serialization: %v", err)
	}
	request := bridgeRequest{Document: view.Document, Slot: view.Slot}
	request.Op = "upgrades"
	result, err := s.handle(request)
	if err != nil {
		t.Fatal(err)
	}
	plan := result.([]bridgeChange)
	if len(plan) == 0 {
		t.Fatal("empty upgrade plan")
	}
	var wallet bool
	for _, c := range plan {
		if c.Who != "Lucia" || c.Slot != manualSlot {
			t.Fatal(c)
		}
		if c.ID == "wallet" {
			wallet = true
		}
	}
	if !wallet {
		t.Fatal("missing expected wallet upgrade")
	}
	value := int64(347)
	request.Changes = []bridgeInput{{manualSlot, "wallet", "Lucia", &value}}
	request.Op = "preview"
	r, err = s.handle(request)
	if err != nil {
		t.Fatal(err)
	}
	rows := r.(bridgePreview).Changes
	if len(rows) != 1 || rows[0].Before != 146 || rows[0].Value != 347 {
		t.Fatal(rows)
	}
	raw, err = json.Marshal(rows)
	if err != nil || !bytes.Contains(raw, []byte(`"id":"wallet"`)) {
		t.Fatal(string(raw), err)
	}
	if _, err = os.Stat(dest); !os.IsNotExist(err) {
		t.Fatal("preview wrote the output")
	}
	request.Op = "save"
	pick = ""
	if result, err := s.handle(request); err != nil || result != nil || !wasSave {
		t.Fatal("canceled save", result, err)
	}
	pick = source
	if _, err = s.handle(request); err == nil {
		t.Fatal("overwrote input")
	}
	pick = dest
	r, err = s.handle(request)
	if err != nil {
		t.Fatal(err)
	}
	saved := r.(bridgeView)
	if saved.Name != filepath.Base(dest) || saved.Document == view.Document {
		t.Fatal(saved.Name, saved.Document)
	}
	var confirmed bool
	for _, f := range saved.Fields {
		if f.ID == "wallet" {
			confirmed = f.Lucia != nil && *f.Lucia == 347
		}
	}
	if !confirmed {
		t.Fatal("read-back omitted updated wallet")
	}
	if _, err = s.handle(request); err == nil {
		t.Fatal("old document edit accepted")
	}
	current := bridgeRequest{Op: "preview", Document: saved.Document, Changes: []bridgeInput{{manualSlot, "wallet", "Lucia", nil}}}
	if _, err = s.handle(current); err == nil {
		t.Fatal("missing value accepted")
	}
	bytesNow, err := os.ReadFile(source)
	if err != nil || !bytes.Equal(bytesNow, original) {
		t.Fatal("source modified", err)
	}
}
