package main

import (
	"fmt"
	"os"
	"os/exec"
	"runtime"
	"strconv"
	"strings"
	"testing"
)

func TestWaitForEditorExitStatus(t *testing.T) {
	const helper = "GTA_TEST_EDITOR_CHILD_STATUS"
	if raw := os.Getenv(helper); raw != "" {
		code, err := strconv.Atoi(raw)
		if err != nil {
			t.Fatal(err)
		}
		os.Exit(code)
	}

	codes := []int{0, 7, 42}
	if runtime.GOOS == "windows" && strconv.IntSize == 64 {
		highStatus := uint32(0xC0000005)
		codes = append(codes, int(highStatus))
	}
	for _, want := range codes {
		t.Run(fmt.Sprintf("status_%d", want), func(t *testing.T) {
			child := exec.Command(os.Args[0], "-test.run=^TestWaitForEditorExitStatus$")
			child.Env = append(os.Environ(), helper+"="+strconv.Itoa(want))
			if err := child.Start(); err != nil {
				t.Fatal(err)
			}
			if code, err := waitForEditor(child); err != nil || code != want {
				t.Fatalf("waitForEditor returned (%d, %v), want (%d, nil)", code, err, want)
			}
		})
	}
}

func TestWaitForEditorReportsWaitFailure(t *testing.T) {
	cmd := exec.Command(os.Args[0])
	code, err := waitForEditor(cmd)
	if code == 0 || err == nil || !strings.Contains(err.Error(), "retrieve the editor's exit status") {
		t.Fatalf("unstarted process returned (%d, %v)", code, err)
	}
}

func TestEditorExitMessages(t *testing.T) {
	for _, test := range []struct {
		code uint32
		want string
	}{
		{0, ""},
		{7, "The editor exited with status 7 (0x00000007)."},
		{0xC0000005, "The editor exited with status 3221225477 (0xC0000005)."},
	} {
		if got := editorExitMessage(int(test.code)); got != test.want {
			t.Errorf("message for %08X: got %q, want %q", test.code, got, test.want)
		}
	}
}
