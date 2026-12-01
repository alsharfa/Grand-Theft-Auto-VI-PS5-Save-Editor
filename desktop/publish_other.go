//go:build !windows

package main

import "os"

func publishExclusive(from, to string) error { return os.Link(from, to) }
func runGUI(initialPath string)              { println("Use the Windows x64 build for the desktop interface.") }
