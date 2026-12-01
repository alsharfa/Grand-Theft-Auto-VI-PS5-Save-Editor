//go:build windows

package main

import (
	"os"
	"runtime"
)

func runCharacterBridge() error {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	uiStart()
	return serveCharacterBridge(os.Stdin, os.Stdout, func(doc *Document) (string, error) { return uiPickFile(0, doc) })
}
