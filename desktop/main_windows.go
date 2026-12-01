//go:build windows

package main

import (
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"sync/atomic"
	"syscall"
	"time"
	"unsafe"
)

func chooseEdition(owner uintptr) (string, error) {
	buffer := make([]uint16, 32768)
	copy(buffer, uiUTF("GTA VI Save Editor - Custom.exe"))
	filter := append(uiUTF("Windows application"), uiUTF("*.exe")...)
	filter = append(filter, 0)
	dialog := uiOpenFile{Owner: owner, Filter: &filter[0], Index: 1, File: &buffer[0], MaxFile: uint32(len(buffer)), Title: uiStr("Save a new single-file editor with the imported presets"), DefaultExt: uiStr("exe"), Flags: 0x80000 | 0x800 | 0x8}
	dialog.Size = uint32(unsafe.Sizeof(dialog))
	ok, _, _ := uiFiles.NewProc("GetSaveFileNameW").Call(uintptr(unsafe.Pointer(&dialog)))
	runtime.KeepAlive(filter)
	if ok == 0 {
		code, _, _ := uiFiles.NewProc("CommDlgExtendedError").Call()
		if code != 0 {
			return "", fmt.Errorf("file dialog error 0x%X", code)
		}
		return "", nil
	}
	return syscall.UTF16ToString(buffer), nil
}

func localSession() (net.Listener, string, error) {
	for i := 0; i < 16; i++ {
		l, e := net.Listen("tcp4", "127.0.0.1:0")
		if e != nil {
			return nil, "", e
		}
		p := l.Addr().(*net.TCPAddr).Port
		if p >= 10000 && p != 10080 {
			return l, strconv.Itoa(p), nil
		}
		l.Close()
	}
	return nil, "", errors.New("could not open a local editor session")
}

func runOne() (int, error) {
	self, err := os.Executable()
	if err != nil {
		return 1, err
	}
	info, err := os.Stat(self)
	if err != nil {
		return 1, err
	}
	if info.Size() > sizeLimit {
		return 1, errors.New("unsupported single-file editor size")
	}
	data, err := os.ReadFile(self)
	if err != nil {
		return 1, err
	}
	bundle, err := readOne(data)
	if err != nil {
		return 1, err
	}
	listener, port, err := localSession()
	if err != nil {
		return 1, err
	}
	defer listener.Close()
	var secret [32]byte
	if _, err = rand.Read(secret[:]); err != nil {
		return 1, err
	}
	token := hex.EncodeToString(secret[:])
	engine, err := configuredEngine(bundle.files[engineName], port, token)
	if err != nil {
		return 1, err
	}
	folder, err := os.MkdirTemp("", "GTA-VI-Editor-")
	if err != nil {
		return 1, err
	}
	defer os.RemoveAll(folder)
	for _, name := range payloadNames {
		bin := bundle.files[name]
		if name == engineName {
			bin = engine
		}
		if err = os.WriteFile(filepath.Join(folder, name), bin, 0600); err != nil {
			return 1, err
		}
	}
	var pid atomic.Uint32
	owner := func() uintptr {
		hwnd, _, _ := uiUser.NewProc("GetForegroundWindow").Call()
		var fg uint32
		uiUser.NewProc("GetWindowThreadProcessId").Call(hwnd, uintptr(unsafe.Pointer(&fg)))
		if fg != 0 && fg == pid.Load() {
			return hwnd
		}
		return 0
	}
	state := bridgeState{pick: func(d *Document) (string, error) { return uiPickFile(owner(), d) }}
	server := http.Server{ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 30 * time.Second, IdleTimeout: 30 * time.Second, MaxHeaderBytes: 32 << 10, Handler: newOneHandler(listener.Addr().String(), token, "http://tauri.localhost", func(q bridgeRequest) (any, error) {
		runtime.LockOSThread()
		defer runtime.UnlockOSThread()
		if q.Op == "vehicle" {
			window := owner()
			return vehicleEdition(bundle, func() (string, error) { return uiPickFile(window, nil) },
				func() (string, error) { return chooseEdition(window) })
		}
		return state.handle(q)
	})}
	go server.Serve(listener)
	defer server.Close()
	command := exec.Command(filepath.Join(folder, engineName), os.Args[1:]...)
	command.Dir = filepath.Dir(self)
	command.Env = append(os.Environ(), "GTA_VI_EDITOR_HOME="+filepath.Dir(self))
	if err = command.Start(); err != nil {
		return 1, fmt.Errorf("Windows could not launch the editor: %w", err)
	}
	pid.Store(uint32(command.Process.Pid))
	return waitForEditor(command)
}

func main() {
	code, err := runOne()
	message := editorExitMessage(code)
	flags := uintptr(0x40) // MB_ICONINFORMATION
	if err != nil {
		message = err.Error()
		flags = 0x10 // MB_ICONERROR
	}
	if message != "" {
		uiMsg.Call(0, uintptr(unsafe.Pointer(uiStr(message))), uintptr(unsafe.Pointer(uiStr("GTA VI Save Editor"))), flags)
	}
	os.Exit(code)
}
