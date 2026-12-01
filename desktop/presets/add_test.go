package presets

import (
	"archive/zip"
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// The optional release fixture is an actual, unpacked native editor. Its
// catalogue is too large for an inline unit fixture.
func TestAddToPackagedEditor(t *testing.T) {
	dir := os.Getenv("GTA_PRESET_TEST_RELEASE")
	donor := os.Getenv("GTA_PRESET_TEST_DONOR")
	if dir == "" || donor == "" {
		t.Skip("set GTA_PRESET_TEST_RELEASE and GTA_PRESET_TEST_DONOR")
	}
	editor, err := os.ReadFile(filepath.Join(dir, "GTA VI Save Editor.exe"))
	if err != nil {
		t.Fatal(err)
	}
	sourceDigest := hash(editor)
	out, report, err := Add(editor, donor)
	if err != nil || len(report.Added) != 1 || out == nil {
		t.Fatalf("first import: %+v, %v", report, err)
	}
	if hash(editor) != sourceDigest {
		t.Fatal("Add modified the source image")
	}
	parsed, err := isApp(out)
	if err != nil {
		t.Fatal(err)
	}
	original, err := isApp(editor)
	if err != nil || len(original.known)+1 != len(parsed.known) {
		t.Fatal("wrong placement count", err)
	}
	if original.catalog.off != parsed.catalog.off || original.progressionDLL != parsed.progressionDLL {
		t.Fatal("removed original editor dependency")
	}
	for k := range original.known {
		if !parsed.known[k] {
			t.Fatal("lost existing placement", k)
		}
	}
	next, duplicate, err := Add(out, donor)
	if err != nil || next != nil || len(duplicate.Added) != 0 || duplicate.Duplicates != 1 {
		t.Fatalf("duplicate import: %+v, %v", duplicate, err)
	}

	// Import the same donor next to a damaged slot. The same vehicle should
	// produce the exact same updated editor and a per-slot error message.
	z, err := zip.OpenReader(donor)
	if err != nil {
		t.Fatal(err)
	}
	defer z.Close()
	if len(z.File) != 1 {
		t.Fatal("one fixture member required")
	}
	rc, err := z.File[0].Open()
	if err != nil {
		t.Fatal(err)
	}
	story, err := readBound(rc, maxStory)
	closeErr := rc.Close()
	if err != nil || closeErr != nil {
		t.Fatal(err, closeErr)
	}
	mixed := mixedDonor(t, story)
	b, partial, err := Add(editor, mixed)
	if err != nil || !bytes.Equal(b, out) || len(partial.Unavailable) != 1 || !strings.Contains(partial.Unavailable[0], "SARC0000") {
		t.Fatal("mixed ZIP", partial, err)
	}
	rejected, badSummary, err := Add(editor, mixedDonor(t, nil))
	if err == nil || rejected != nil || len(badSummary.Unavailable) != 2 {
		t.Fatal("invalid ZIP", badSummary, err)
	}

	// Verify compiled code checks and the native body CRC are still enforced
	// on generated/customized editions before attempting another import.
	modified := bytes.Clone(out)
	modified[0x410] ^= 1
	if rejected, _, err := Add(modified, donor); err == nil || rejected != nil {
		t.Fatal("accepted changed executable code")
	}
	modified = bytes.Clone(out)
	at := bytes.LastIndex(modified, []byte(`"body":"`))
	if at < 0 {
		t.Fatal("missing final vehicle body")
	}
	modified[at+len(`"body":"`)+20] ^= 1
	if rejected, _, err := Add(modified, donor); err == nil || rejected != nil {
		t.Fatal("accepted changed preset body")
	}
}
