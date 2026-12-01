// The browser test copies this file into a temporary copy of the desktop package.
package main

import (
	"bytes"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"testing"
	"time"
)

func TestBrowserWalletBridge(t *testing.T) {
	dir := os.Getenv("WALLET_BROWSER_FIXTURE")
	if dir == "" {
		t.Skip("started by test_wallet_roundtrip.py")
	}
	source := filepath.Join(dir, "SARC0000")
	destination := filepath.Join(dir, "edited", "SARC0000")
	seed := walletTestFixture(t)
	data, err := seed.bytes()
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(source, data, 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(filepath.Dir(destination), 0700); err != nil {
		t.Fatal(err)
	}
	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer listener.Close()
	var nonce [32]byte
	if _, err := rand.Read(nonce[:]); err != nil {
		t.Fatal(err)
	}
	token := hex.EncodeToString(nonce[:])
	state := bridgeState{pick: func(doc *Document) (string, error) {
		if doc == nil {
			return source, nil
		}
		return destination, nil
	}}
	server := &http.Server{Handler: newOneHandler(listener.Addr().String(), token, os.Getenv("WALLET_BROWSER_ORIGIN"), state.handle)}
	defer server.Close()
	go server.Serve(listener)
	// Publish connection details only after the listener is ready.
	details, err := json.Marshal([]string{"http://" + listener.Addr().String(), token})
	if err != nil {
		t.Fatal(err)
	}
	ready := filepath.Join(dir, "ready.json")
	if err := os.WriteFile(ready+".tmp", details, 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.Rename(ready+".tmp", ready); err != nil {
		t.Fatal(err)
	}
	timeout := time.Now().Add(90 * time.Second)
	for {
		if _, err := os.Stat(filepath.Join(dir, "check-export")); err == nil {
			break
		}
		if time.Now().After(timeout) {
			t.Fatal("browser did not finish the save workflow")
		}
		time.Sleep(30 * time.Millisecond)
	}
	original, err := os.ReadFile(source)
	if err != nil || !bytes.Equal(data, original) {
		t.Fatal("input file changed during export", err)
	}
	updated, err := os.ReadFile(destination)
	if err != nil {
		t.Fatal(err)
	}
	if bytes.Equal(updated, original) {
		t.Fatal("file exported without any changes")
	}
	reopened, err := parseStory(updated)
	if err != nil {
		t.Fatal(err)
	}
	// walletFields checks consistency between the inventory stack, the stat
	// scoped to this character and the combined balance on the reopened file.
	rows, notes := walletFields(reopened)
	if len(notes) != 0 || len(rows) != 1 || rows[0].Jason == nil || rows[0].Lucia == nil ||
		*rows[0].Jason != 9999 || *rows[0].Lucia != 212 {
		t.Fatalf("unexpected exported wallet values or inconsistent records: %v, %v", rows, notes)
	}
}
