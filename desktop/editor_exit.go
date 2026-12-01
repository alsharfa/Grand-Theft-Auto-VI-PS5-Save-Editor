package main

import (
	"errors"
	"fmt"
	"os/exec"
)

// Preserve the exit status chosen by the editor. A nonzero status alone
// gives the launcher no information about why that process ended.
func waitForEditor(cmd *exec.Cmd) (int, error) {
	err := cmd.Wait()
	var exit *exec.ExitError
	if errors.As(err, &exit) {
		return exit.ExitCode(), nil
	}
	if err != nil {
		return 1, fmt.Errorf("could not retrieve the editor's exit status: %w", err)
	}
	return 0, nil
}

// Windows process exit codes are unsigned 32-bit values. Include the hex
// representation because that is how system status codes are documented.
func editorExitMessage(code int) string {
	if code == 0 {
		return ""
	}
	status := uint32(code)
	return fmt.Sprintf("The editor exited with status %d (0x%08X).", status, status)
}
