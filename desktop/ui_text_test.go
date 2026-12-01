package main

import (
	"testing"
	"unicode/utf16"
	"unsafe"
)

func TestGetWindowTextWCallLayoutAndUTF16(t *testing.T) {
	const window = uintptr(0x1234)
	for _, text := range []string{"146", "9999", "", "Lucia 🪙"} {
		chars := utf16.Encode([]rune(text))
		buf := make([]uint16, len(chars)+1)
		calls := 0
		invoke := func(args ...uintptr) (uintptr, uintptr, error) {
			calls++
			if len(args) != 3 || args[0] != window || args[1] != uintptr(unsafe.Pointer(&buf[0])) || args[2] != uintptr(len(buf)) {
				t.Fatalf("wrong GetWindowTextW arguments for %q: %x", text, args)
			}
			copy(buf, chars)
			buf[len(chars)] = 0
			return uintptr(len(chars)), 0, nil
		}
		if got := readControlText(window, buf, invoke); got != text || calls != 1 {
			t.Fatalf("read %q, called %d times, want %q once", got, calls, text)
		}
	}
}
