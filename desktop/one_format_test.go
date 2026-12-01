package main

import (
	"archive/zip"
	"bytes"
	"crypto/sha256"
	"debug/pe"
	"encoding/binary"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"gta-character-editor/presets"
)

// Build a stored archive explicitly, including arbitrarily ordered entry names.
// readOne and packageWithEngine use different ZIP writers in this test.
func oneArchiveFixture(t *testing.T, names []string, binaries map[string][]byte) []byte {
	t.Helper()
	var archive bytes.Buffer
	zw := zip.NewWriter(&archive)
	for _, name := range names {
		writer, err := zw.CreateHeader(&zip.FileHeader{Name: name, Method: zip.Store})
		if err != nil {
			t.Fatal(err)
		}
		if _, err := writer.Write(binaries[name]); err != nil {
			t.Fatal(err)
		}
	}
	if err := zw.Close(); err != nil {
		t.Fatal(err)
	}
	stub := append([]byte("MZ"), bytes.Repeat([]byte{0x30}, 2046)...)
	out := append(stub, archive.Bytes()...)
	out = append(out, bundleMagic...)
	var length [8]byte
	binary.LittleEndian.PutUint64(length[:], uint64(archive.Len()))
	out = append(out, length[:]...)
	hash := sha256.Sum256(archive.Bytes())
	return append(out, hash[:]...)
}

func TestOneBundleRoundTrip(t *testing.T) {
	files := map[string][]byte{}
	for i, name := range payloadNames {
		files[name] = append([]byte("MZ"), bytes.Repeat([]byte{byte('A' + i)}, 2048)...)
	}
	packed := oneArchiveFixture(t, payloadNames, files)
	original, err := readOne(packed)
	if err != nil || !reflect.DeepEqual(original.files, files) {
		t.Fatal("archive member mismatch", err)
	}
	replacement := append(bytes.Clone(files[engineName]), []byte("replacement")...)
	updated, err := original.packageWithEngine(replacement)
	if err != nil {
		t.Fatal(err)
	}
	custom, err := readOne(updated)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(custom.stub, original.stub) || !bytes.Equal(custom.files[engineName], replacement) {
		t.Fatal("changed host or lost replacement engine")
	}
	for _, name := range payloadNames[1:] {
		if !bytes.Equal(custom.files[name], files[name]) {
			t.Fatal("changed dependency", name)
		}
	}

	badImages := make(map[string][]byte)
	for label, mutate := range map[string]func([]byte){
		"magic":                func(b []byte) { b[len(b)-footerLen] ^= 1 },
		"zero size":            func(b []byte) { binary.LittleEndian.PutUint64(b[len(b)-footerLen+16:], 0) },
		"size outside archive": func(b []byte) { binary.LittleEndian.PutUint64(b[len(b)-footerLen+16:], ^uint64(0)) },
		"digest":               func(b []byte) { b[len(b)-1] ^= 1 },
		"payload":              func(b []byte) { b[len(original.stub)+32] ^= 1 },
	} {
		candidate := bytes.Clone(packed)
		mutate(candidate)
		badImages[label] = candidate
	}
	badImages["truncated"] = packed[:len(packed)-1]
	badImages["missing runtime"] = oneArchiveFixture(t, payloadNames[1:], files)
	badImages["duplicate runtime"] = oneArchiveFixture(t, []string{engineName, payloadNames[1], payloadNames[1]}, files)
	files["../extra.dll"] = files[payloadNames[2]]
	badImages["unexpected path"] = oneArchiveFixture(t, []string{engineName, payloadNames[1], "../extra.dll"}, files)
	files[payloadNames[2]] = []byte("MZ")
	badImages["incomplete runtime"] = oneArchiveFixture(t, payloadNames, files)
	files[payloadNames[2]] = bytes.Repeat([]byte{'X'}, 256)
	badImages["missing MZ signature"] = oneArchiveFixture(t, payloadNames, files)
	for label, image := range badImages {
		t.Run(label, func(t *testing.T) {
			if _, err := readOne(image); err == nil {
				t.Fatal("accepted invalid archive")
			}
		})
	}

	dir := t.TempDir()
	target := filepath.Join(dir, "portable.EXE")
	if err := saveOneEdition(target, updated); err != nil {
		t.Fatal(err)
	}
	onDisk, err := os.ReadFile(target)
	if err != nil || !bytes.Equal(onDisk, updated) {
		t.Fatal("stored edition did not survive disk round trip", err)
	}
	if err := saveOneEdition(target, packed); err == nil {
		t.Fatal("replaced an existing edition")
	}
	onDisk, err = os.ReadFile(target)
	if err != nil || !bytes.Equal(onDisk, updated) {
		t.Fatal("overwrote edition despite reporting failure", err)
	}
	if err := saveOneEdition(filepath.Join(dir, "wrong.dat"), packed); err == nil {
		t.Fatal("accepted incorrect output extension")
	}
	if err := saveOneEdition(filepath.Join(dir, "damaged.exe"), badImages["digest"]); err == nil {
		t.Fatal("published a corrupted edition")
	}
	entries, err := os.ReadDir(dir)
	if err != nil || len(entries) != 1 || entries[0].Name() != filepath.Base(target) {
		t.Fatal("unexpected additional files", entries, err)
	}
}

func TestOneSessionPersonalization(t *testing.T) {
	const address = "http://127.0.0.1:" + portTemplate
	token := strings.Repeat("a", len(tokenTemplate))
	const port = "17931"
	template := []byte("before\n" + address + "\n" + tokenTemplate + "\n" + address + "\nafter")
	pristine := bytes.Clone(template)
	config, err := configuredEngine(template, port, token)
	expected := []byte("before\nhttp://127.0.0.1:" + port + "\n" + token + "\nhttp://127.0.0.1:" + port + "\nafter")
	if err != nil || !bytes.Equal(config, expected) || !bytes.Equal(template, pristine) {
		t.Fatal("personalization mismatch", err)
	}
	for _, bad := range []struct {
		input       []byte
		port, token string
	}{
		{template, "80", token}, {template, port, "short"},
		{[]byte(address + " " + tokenTemplate), port, token},
		{append(bytes.Clone(template), address...), port, token},
		{append(bytes.Clone(template), tokenTemplate...), port, token},
		{bytes.Replace(template, []byte(tokenTemplate), nil, 1), port, token},
	} {
		if _, err := configuredEngine(bad.input, bad.port, bad.token); err == nil {
			t.Fatal("accepted ambiguous or malformed session configuration")
		}
	}
}

func oneRequireWindowsGUI(t *testing.T, raw []byte) {
	t.Helper()
	image, err := pe.NewFile(bytes.NewReader(raw))
	if err != nil {
		t.Fatal("invalid Windows image", err)
	}
	defer image.Close()
	oh, ok := image.OptionalHeader.(*pe.OptionalHeader64)
	if !ok || image.Machine != pe.IMAGE_FILE_MACHINE_AMD64 || oh.Subsystem != pe.IMAGE_SUBSYSTEM_WINDOWS_GUI {
		t.Fatal("expected 64-bit Windows desktop application")
	}
	for _, section := range image.Sections {
		if section.Characteristics&pe.IMAGE_SCN_MEM_EXECUTE != 0 && oh.AddressOfEntryPoint >= section.VirtualAddress && uint64(oh.AddressOfEntryPoint) < uint64(section.VirtualAddress)+uint64(section.VirtualSize) {
			return
		}
	}
	t.Fatal("Windows entry point is outside all executable sections")
}

// Set GTA_ONE_TEST_EXE to the full shipped one-file editor and
// GTA_PRESET_TEST_DONOR to the one-new-vehicle reference ZIP to exercise a
// customized edition made from the actual distribution, including its UI.
func TestOneCustomNativeEdition(t *testing.T) {
	path, donor := os.Getenv("GTA_ONE_TEST_EXE"), os.Getenv("GTA_PRESET_TEST_DONOR")
	if path == "" || donor == "" {
		t.Skip("set GTA_ONE_TEST_EXE and GTA_PRESET_TEST_DONOR")
	}
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	oneRequireWindowsGUI(t, raw)
	original, err := readOne(raw)
	if err != nil {
		t.Fatal(err)
	}
	engine, summary, err := presets.Add(original.files[engineName], donor)
	if err != nil || engine == nil || len(summary.Added) != 1 {
		t.Fatalf("cannot customize native catalogue: %+v, %v", summary, err)
	}
	chooseDonor := func() (string, error) { return donor, nil }
	cancel := func() (string, error) { return "", nil }
	unexpected := func() (string, error) { t.Fatal("unexpected destination picker"); return "", nil }
	if result, err := vehicleEdition(original, cancel, unexpected); err != nil || result != nil {
		t.Fatalf("donor picker cancellation: %+v, %v", result, err)
	}
	if result, err := vehicleEdition(original, chooseDonor, cancel); err != nil || result == nil || result.Name != "" || result.Source != filepath.Base(donor) || result.ReadableSlots != 1 || len(result.Added) != 1 {
		t.Fatalf("lost donor scan on destination cancellation: %+v, %v", result, err)
	}
	target := filepath.Join(t.TempDir(), "My Editor.exe")
	result, err := vehicleEdition(original, chooseDonor, func() (string, error) { return target, nil })
	if err != nil || result == nil || result.Name != filepath.Base(target) {
		t.Fatalf("custom edition not saved: %+v, %v", result, err)
	}
	data, err := os.ReadFile(target)
	if err != nil {
		t.Fatal(err)
	}
	oneRequireWindowsGUI(t, data)
	saved, err := readOne(data)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(saved.stub, original.stub) {
		t.Fatal("custom edition lost integrated desktop host")
	}
	for _, n := range payloadNames[1:] {
		if !bytes.Equal(saved.files[n], original.files[n]) {
			t.Fatal("changed desktop runtime", n)
		}
	}
	oneRequireWindowsGUI(t, saved.files[engineName])
	if !bytes.Equal(saved.files[engineName], engine) {
		t.Fatal("did not store updated engine")
	}
	again, err := vehicleEdition(saved, chooseDonor, unexpected)
	if err != nil || again == nil || again.Name != "" || again.ReadableSlots != 1 || len(again.Added) != 0 || again.Duplicates != 1 {
		t.Fatal("updated stored edition lost the imported vehicle", again, err)
	}
	session, err := configuredEngine(saved.files[engineName], "17383", strings.Repeat("3", 64))
	if err != nil || bytes.Equal(session, saved.files[engineName]) || len(session) != len(engine) {
		t.Fatal("could not start a fresh private session from the updated runtime", err)
	}
	if _, _, err = presets.Add(session, donor); err != nil {
		t.Fatal("runtime personalization broke native edition recognition", err)
	}
	source, err := os.ReadFile(path)
	if err != nil || !bytes.Equal(source, raw) {
		t.Fatal("modified original portable editor", err)
	}
}

func onePostFixture(method, path, host, origin, token, contentType, body string) *http.Request {
	r := httptest.NewRequest(method, "http://127.0.0.1:17383"+path, strings.NewReader(body))
	r.Host = host
	r.Header.Set("Origin", origin)
	r.Header.Set("Authorization", "Bearer "+token)
	r.Header.Set("Content-Type", contentType)
	return r
}

func TestOneDesktopHTTP(t *testing.T) {
	const host = "127.0.0.1:17383"
	const origin = "http://tauri.localhost"
	const token = "session-test-token"
	calls := 0
	handler := newOneHandler(host, token, origin, func(q bridgeRequest) (any, error) {
		calls++
		if q.Op == "invalid" {
			return nil, errors.New("unsupported editor action")
		}
		return q.Op, nil
	})
	do := func(r *http.Request) *httptest.ResponseRecorder {
		w := httptest.NewRecorder()
		handler.ServeHTTP(w, r)
		return w
	}
	req := func() *http.Request {
		return onePostFixture("POST", "/editor", host, origin, token, "application/json; charset=utf-8", `{"id":1,"op":"open"}`)
	}
	w := do(req())
	var reply bridgeReply
	if err := json.Unmarshal(w.Body.Bytes(), &reply); err != nil || w.Code != 200 || !reply.OK || reply.ID != 1 || reply.Result != "open" || calls != 1 {
		t.Fatal("failed valid command", w.Code, reply, err)
	}
	if w.Header().Get("Access-Control-Allow-Origin") != origin || w.Header().Get("Cache-Control") != "no-store" {
		t.Fatal("invalid response policy", w.Header())
	}
	w = do(onePostFixture("POST", "/editor", host, origin, token, "application/json", `{"id":2,"op":"invalid"}`))
	if err := json.Unmarshal(w.Body.Bytes(), &reply); err != nil || w.Code != 200 || reply.OK || reply.ID != 2 || reply.Error != "unsupported editor action" || calls != 2 {
		t.Fatal("lost error from desktop action", w.Code, reply, err)
	}
	pre := req()
	pre.Method = "OPTIONS"
	pre.Header.Del("Authorization")
	pre.Header.Set("Access-Control-Request-Method", "POST")
	w = do(pre)
	if w.Code != 204 || w.Header().Get("Access-Control-Allow-Methods") != "POST" || !strings.Contains(w.Header().Get("Access-Control-Allow-Headers"), "Authorization") {
		t.Fatal("preflight mismatch", w.Code, w.Header())
	}
	pre.Header.Set("Access-Control-Request-Method", "GET")
	if w = do(pre); w.Code != 405 {
		t.Fatal("accepted preflight for unsupported method", w.Code)
	}
	for _, tc := range []struct {
		name   string
		code   int
		change func(*http.Request)
	}{
		{"wrong host", 403, func(r *http.Request) { r.Host = "localhost:17383" }},
		{"wrong path", 403, func(r *http.Request) { r.URL.Path = "/" }},
		{"unexpected query", 403, func(r *http.Request) { r.URL.RawQuery = "operation=open" }},
		{"missing origin", 403, func(r *http.Request) { r.Header.Del("Origin") }},
		{"wrong origin", 403, func(r *http.Request) { r.Header.Set("Origin", "https://example.invalid") }},
		{"wrong token", 403, func(r *http.Request) { r.Header.Del("Authorization") }},
		{"unsupported method", 405, func(r *http.Request) { r.Method = "GET" }},
		{"non-JSON", 415, func(r *http.Request) { r.Header.Set("Content-Type", "text/plain") }},
		{"extra field", 400, func(r *http.Request) {
			r.Body = io.NopCloser(strings.NewReader(`{"id":3,"op":"open","path":"unexpected"}`))
		}},
		{"invalid ID", 400, func(r *http.Request) { r.Body = io.NopCloser(strings.NewReader(`{"id":0}`)) }},
		{"trailing JSON", 400, func(r *http.Request) { r.Body = io.NopCloser(strings.NewReader(`{"id":3}{}`)) }},
		{"too large", 400, func(r *http.Request) {
			r.Body = io.NopCloser(strings.NewReader(`{"id":3,"op":"` + strings.Repeat("x", bridgeMaxLine) + `"}`))
		}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			r := req()
			tc.change(r)
			answer := do(r)
			if answer.Code != tc.code {
				t.Fatal(answer.Code, tc.code)
			}
			if tc.name == "wrong origin" && answer.Header().Get("Access-Control-Allow-Origin") != "" {
				t.Fatal("granted unrecognized origin")
			}
		})
	}
	if calls != 2 {
		t.Fatal("a rejected request reached the desktop handler", calls)
	}
}

func TestOneDesktopConcurrentAction(t *testing.T) {
	const host, origin, token = "127.0.0.1:17383", "http://tauri.localhost", "token"
	entered, release := make(chan struct{}), make(chan struct{})
	h := newOneHandler(host, token, origin, func(q bridgeRequest) (any, error) {
		if q.ID == 1 {
			close(entered)
			<-release
		}
		return q.ID, nil
	})
	send := func(body string) int {
		w := httptest.NewRecorder()
		h.ServeHTTP(w, onePostFixture("POST", "/editor", host, origin, token, "application/json", body))
		return w.Code
	}
	done := make(chan int, 1)
	go func() { done <- send(`{"id":1,"op":"open"}`) }()
	<-entered
	second := send(`{"id":2,"op":"open"}`)
	close(release)
	first := <-done
	if second != 409 || first != 200 || send(`{"id":3,"op":"open"}`) != 200 {
		t.Fatal("failed to handle overlapping actions", first, second)
	}
}
