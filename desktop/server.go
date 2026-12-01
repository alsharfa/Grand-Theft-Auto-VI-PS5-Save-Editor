package main

import (
	"crypto/subtle"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"strings"
	"sync"
)

// The single desktop window is the only browser origin that may call the
// loopback service. File access is exclusively through native user dialogs.
func newOneHandler(authority, token, origin string, handle func(bridgeRequest) (any, error)) http.Handler {
	var lock sync.Mutex
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Cache-Control", "no-store")
		w.Header().Set("X-Content-Type-Options", "nosniff")
		if r.Host != authority || r.URL.Path != "/editor" || r.URL.RawQuery != "" || r.Header.Get("Origin") != origin {
			http.Error(w, "Unavailable", http.StatusForbidden)
			return
		}
		w.Header().Set("Vary", "Origin")
		w.Header().Set("Access-Control-Allow-Origin", origin)
		if r.Method == http.MethodOptions {
			if r.Header.Get("Access-Control-Request-Method") != "POST" {
				http.Error(w, "Method unavailable", 405)
				return
			}
			w.Header().Set("Access-Control-Allow-Methods", "POST")
			w.Header().Set("Access-Control-Allow-Headers", "Authorization, Content-Type")
			w.Header().Set("Access-Control-Allow-Private-Network", "true")
			w.WriteHeader(204)
			return
		}
		if r.Method != http.MethodPost {
			http.Error(w, "Method unavailable", 405)
			return
		}
		if subtle.ConstantTimeCompare([]byte(r.Header.Get("Authorization")), []byte("Bearer "+token)) != 1 {
			http.Error(w, "Unavailable", 403)
			return
		}
		if strings.TrimSpace(strings.Split(r.Header.Get("Content-Type"), ";")[0]) != "application/json" {
			http.Error(w, "Expected JSON", 415)
			return
		}
		body := http.MaxBytesReader(w, r.Body, bridgeMaxLine)
		defer body.Close()
		decoder := json.NewDecoder(body)
		decoder.DisallowUnknownFields()
		var q bridgeRequest
		var extra json.RawMessage
		if err := decoder.Decode(&q); err != nil || q.ID <= 0 || decoder.Decode(&extra) != io.EOF {
			http.Error(w, "Invalid request", 400)
			return
		}
		// A second in-flight command cannot replace the document while an OS dialog
		// is open. No queued requests are replayed after a save picker closes.
		if !lock.TryLock() {
			http.Error(w, "Finish the current editor action first", 409)
			return
		}
		defer lock.Unlock()
		v, err := handle(q)
		rep := bridgeReply{ID: q.ID, Result: v, OK: err == nil}
		if err != nil {
			rep.Error = err.Error()
		}
		w.Header().Set("Content-Type", "application/json")
		if e := json.NewEncoder(w).Encode(rep); e != nil && !errors.Is(e, http.ErrHandlerTimeout) {
			return
		}
	})
}
