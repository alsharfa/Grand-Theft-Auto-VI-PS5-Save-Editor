//go:build !windows

package main

import (
	"errors"
	"os"
)

func runCharacterBridge() error {
	return serveCharacterBridge(os.Stdin, os.Stdout, func(*Document) (string, error) { return "", errors.New("native file dialogs require Windows") })
}
