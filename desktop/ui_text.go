package main

import (
	"runtime"
	"unicode/utf16"
	"unsafe"
)

// GetWindowTextW takes the edit control, destination pointer and capacity in
// UTF-16 code units (including space for the terminator). Keep that ABI at the
// shared, tested boundary. Windows supplies the actual syscall procedure.
func readControlText(window uintptr, buffer []uint16, call func(...uintptr) (uintptr, uintptr, error)) string {
	if len(buffer) == 0 {
		return ""
	}
	var pin runtime.Pinner
	pin.Pin(&buffer[0])
	defer pin.Unpin()
	copied, _, _ := call(window, uintptr(unsafe.Pointer(&buffer[0])), uintptr(len(buffer)))
	if copied >= uintptr(len(buffer)) {
		return ""
	}
	return string(utf16.Decode(buffer[:copied]))
}
