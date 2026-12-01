//go:build windows

package main

import "syscall"

// MoveFileW refuses to replace an existing path, including in a racing export.
func publishExclusive(from, to string) error {
	a, e := syscall.UTF16PtrFromString(from)
	if e != nil {
		return e
	}
	b, e := syscall.UTF16PtrFromString(to)
	if e != nil {
		return e
	}
	return syscall.MoveFile(a, b)
}
