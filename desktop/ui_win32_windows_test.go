//go:build windows

package main

import (
	"runtime"
	"testing"
	"unsafe"
)

// Exercise a real native EDIT control so an argument-order regression in
// GetWindowTextW cannot pass as a successful empty read.
func TestWindowsEditControlReadback(t *testing.T) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	uiStart()
	hwnd, _, err := uiCreate.Call(0, uintptr(unsafe.Pointer(uiStr("EDIT"))), uintptr(unsafe.Pointer(uiStr("146"))), 0x80000000, 0, 0, 200, 30, 0, 0, uiModule, 0)
	if hwnd == 0 {
		t.Fatal("CreateWindowExW", err)
	}
	defer uiUser.NewProc("DestroyWindow").Call(hwnd)
	w := uiWindow{controls: map[int]uintptr{7: hwnd}}
	if actual := w.get(7); actual != "146" {
		t.Fatalf("native control initial value = %q", actual)
	}
	for _, s := range []string{"9999", "20", "Lucia 🪙", ""} {
		w.set(7, s)
		if actual := w.get(7); actual != s {
			t.Fatalf("native control read %q, want %q", actual, s)
		}
	}
}

func TestWindowsReportViewCharacterCellHitTest(t *testing.T) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	uiStart()
	h, _, e := uiCreate.Call(0, uintptr(unsafe.Pointer(uiStr("STATIC"))), uintptr(unsafe.Pointer(uiStr(""))), 0x80000000, 0, 0, 500, 220, 0, 0, uiModule, 0)
	if h == 0 {
		t.Fatal(e)
	}
	defer uiUser.NewProc("DestroyWindow").Call(h)
	w := uiWindow{h: h, controls: map[int]uintptr{}}
	w.list(10, []string{"Group", "Field", "Jason", "Lucia"})
	w.at(10, 0, 0, 480, 180)
	w.cols(10, 100, 100, 100, 100)
	w.rows(10, [][]string{{"A", "Unrelated", "3", "4"}, {"B", "Pocket cash", "9999", "146"}}, 0)
	// LVM_GETSUBITEMRECT fills client coordinates for the second row's Lucia cell.
	r := uiRect{Top: 3}
	ok, _, _ := uiSend.Call(w.controls[10], uiLVM+56, 1, uintptr(unsafe.Pointer(&r)))
	if ok == 0 || r.Right <= r.Left {
		t.Fatal("could not retrieve Lucia cell", r)
	}
	row, col := w.hitCell(10, uiPoint{(r.Left + r.Right) / 2, (r.Top + r.Bottom) / 2})
	if row != 1 || col != 3 {
		t.Fatalf("hit row %d column %d", row, col)
	}
	if row, _ = w.hitCell(10, uiPoint{20, 150}); row != -1 {
		t.Fatal("blank area reused a row", row)
	}
}
