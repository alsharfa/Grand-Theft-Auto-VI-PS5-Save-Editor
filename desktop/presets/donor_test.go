package presets

import (
	"archive/zip"
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Build a donor with a readable autosave and a damaged neighboring manual slot.
func mixedDonor(t *testing.T, autosave []byte) string {
	t.Helper()
	dest := filepath.Join(t.TempDir(), "donor.zip")
	f, err := os.Create(dest)
	if err != nil {
		t.Fatal(err)
	}
	z := zip.NewWriter(f)
	for _, n := range []string{"profile/SARC0000", "profile/memory.dat"} {
		member, err := z.Create(n)
		if err != nil {
			t.Fatal(err)
		}
		content := []byte("JSAV")
		if n == "profile/memory.dat" && autosave != nil {
			content = autosave
		}
		if _, err := member.Write(content); err != nil {
			t.Fatal(err)
		}
	}
	if err = z.Close(); err != nil {
		t.Fatal(err)
	}
	if err = f.Close(); err != nil {
		t.Fatal(err)
	}
	return dest
}

func TestMixedVehicleDonor(t *testing.T) {
	zipPath := mixedDonor(t, singleCarStory(t, 0x00675ed7))
	original, err := os.ReadFile(zipPath)
	if err != nil {
		t.Fatal(err)
	}
	contents, err := donorFile(zipPath, nil)
	rows := contents.rows
	if len(contents.unavailable) != 1 || !strings.Contains(contents.unavailable[0], "profile/SARC0000") {
		t.Fatalf("missing damaged slot: %v", contents.unavailable)
	}
	if err != nil || len(rows) != 1 || rows[0].Model != 0x00675ed7 {
		t.Fatalf("valid autosave lost: rows=%d err=%v", len(rows), err)
	}
	if _, err = donorFile(mixedDonor(t, nil), nil); err == nil || !strings.Contains(err.Error(), "SARC0000") || !strings.Contains(err.Error(), "memory.dat") {
		t.Fatalf("missing reasons for unreadable donors: %v", err)
	}
	after, err := os.ReadFile(zipPath)
	if err != nil || !bytes.Equal(original, after) {
		t.Fatal("donor file changed", err)
	}
}
func TestNumericVehicleOwner(t *testing.T) {
	// Blanked whitespace preserves this fixture's block offsets and lengths.
	story := singleCarStory(t, 0x00675ed7)
	modified := bytes.Replace(story, []byte("-1073741822"), []byte(" 3221225474"), 1)
	if bytes.Equal(story, modified) {
		t.Fatal("missing fixture owner")
	}
	rows, _, err := extract(modified, nil)
	if err != nil || len(rows) != 1 {
		t.Fatalf("equivalent owner ID: %v, %d vehicles", err, len(rows))
	}
}
