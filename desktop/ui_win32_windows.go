//go:build windows

package main

import (
	"encoding/binary"
	"fmt"
	"path/filepath"
	"runtime"
	"strings"
	"syscall"
	"unicode/utf16"
	"unsafe"
)

// The standard dialog manager handles focus, mnemonics, Escape and Tab navigation.
// Using dialog units and the system's Segoe UI dialog font keeps text usable at
// higher display scaling. Client layouts use logical 96-DPI pixels.
var (
	uiUser      = syscall.NewLazyDLL("user32")
	uiKernel    = syscall.NewLazyDLL("kernel32")
	uiCommon    = syscall.NewLazyDLL("comctl32")
	uiFiles     = syscall.NewLazyDLL("comdlg32")
	uiDialogBox = uiUser.NewProc("DialogBoxIndirectParamW")
	uiEndDialog = uiUser.NewProc("EndDialog")
	uiCreate    = uiUser.NewProc("CreateWindowExW")
	uiSend      = uiUser.NewProc("SendMessageW")
	uiSetText   = uiUser.NewProc("SetWindowTextW")
	uiGetText   = uiUser.NewProc("GetWindowTextW")
	uiTextLen   = uiUser.NewProc("GetWindowTextLengthW")
	uiEnable    = uiUser.NewProc("EnableWindow")
	uiMove      = uiUser.NewProc("MoveWindow")
	uiClient    = uiUser.NewProc("GetClientRect")
	uiDpi       = uiUser.NewProc("GetDpiForWindow")
	uiMsg       = uiUser.NewProc("MessageBoxW")
	uiSetFocus  = uiUser.NewProc("SetFocus")
	uiModule    uintptr
	uiCallback  = syscall.NewCallback(uiDispatch)
)

const (
	uiWMInit            = 0x110
	uiWMCommand         = 0x111
	uiWMNotify          = 0x4e
	uiWMSize            = 5
	uiWMClose           = 0x10
	uiWMMinMax          = 0x24
	uiTab               = 0x10000
	uiBorder            = 0x800000
	uiVScroll           = 0x200000
	uiListNotifyChanged = -101
	uiClick             = -2
	uiDoubleClick       = -3
	uiLVM               = 0x1000
)

func uiStr(s string) *uint16 { return &uiUTF(s)[0] }
func uiUTF(s string) []uint16 {
	return append(utf16.Encode([]rune(strings.ReplaceAll(s, "\x00", " "))), 0)
}

type uiPoint struct{ X, Y int32 }
type uiRect struct{ Left, Top, Right, Bottom int32 }
type uiMinMaxInfo struct{ Reserved, MaxSize, MaxPosition, MinTrack, MaxTrack uiPoint }
type uiNMHeader struct {
	From, ID uintptr
	Code     int32
}

// Field layout up to ptAction in the Win32 NMITEMACTIVATE structure.
type uiItemActivate struct {
	Header                      uiNMHeader
	Item, Sub                   int32
	NewState, OldState, Changed uint32
	Action                      uiPoint
}
type uiHitTest struct {
	Point            uiPoint
	Flags            uint32
	Item, Sub, Group int32
}

func (d *uiWindow) hitCell(id int, p uiPoint) (int, int) {
	hit := uiHitTest{Point: p, Item: -1, Sub: -1}
	row, _, _ := uiSend.Call(d.controls[id], uiLVM+57, 0, uintptr(unsafe.Pointer(&hit)))
	if int(row) < 0 {
		return -1, -1
	}
	return int(hit.Item), int(hit.Sub)
}

type uiLVItem struct {
	Mask             uint32
	Item, Sub        int32
	State, StateMask uint32
	Text             *uint16
	TextMax, Image   int32
	Param            uintptr
	Indent, Group    int32
	Columns          uint32
	Col              *uint32
	Fmt              *int32
	iGroup           int32
}
type uiLVCol struct {
	Mask                                            uint32
	Fmt, Width                                      int32
	Text                                            *uint16
	TextMax, Sub, Image, Order, Min, Default, Ideal int32
}
type uiOpenFile struct {
	Size                 uint32
	Owner, Instance      uintptr
	Filter, CustomFilter *uint16
	MaxCustom, Index     uint32
	File                 *uint16
	MaxFile              uint32
	FileTitle            *uint16
	MaxFileTitle         uint32
	Dir, Title           *uint16
	Flags                uint32
	Offset, Extension    uint16
	DefaultExt           *uint16
	Cust, Hook           uintptr
	Template             *uint16
	Reserved             uintptr
	Reserved2, FlagsEx   uint32
}

type uiWindow struct {
	h        uintptr
	controls map[int]uintptr
	on       func(*uiWindow, uint32, uintptr, uintptr) uintptr
}

var uiWindows = map[uintptr]*uiWindow{}
var uiInitWindows = map[uintptr]*uiWindow{}
var uiNextID uintptr

func uiDispatch(h uintptr, m uint32, w, l uintptr) uintptr {
	d := uiWindows[h]
	if m == uiWMInit {
		d = uiInitWindows[l]
		if d != nil {
			d.h = h
			uiWindows[h] = d
		}
	}
	if d == nil {
		return 0
	}
	result := d.on(d, m, w, l)
	if m == 0x82 {
		delete(uiWindows, h)
	}
	return result
}

func uiDialogTemplate(title string, cx, cy uint16, resize bool) []byte {
	style := uint32(0x80000000 | 0xc00000 | 0x80000 | 0x02000000 | 0x800 | 0x40 | 0x80)
	if resize {
		style |= 0x40000 | 0x20000 | 0x10000
	}
	d := binary.LittleEndian.AppendUint32(nil, style)
	d = binary.LittleEndian.AppendUint32(d, 0)
	for _, u := range []uint16{0, 0, 0, cx, cy, 0, 0} {
		d = binary.LittleEndian.AppendUint16(d, u)
	}
	for _, u := range uiUTF(title) {
		d = binary.LittleEndian.AppendUint16(d, u)
	}
	d = binary.LittleEndian.AppendUint16(d, 9)
	for _, u := range uiUTF("Segoe UI") {
		d = binary.LittleEndian.AppendUint16(d, u)
	}
	return d
}
func uiDialog(owner uintptr, title string, cx, cy uint16, resize bool, fn func(*uiWindow, uint32, uintptr, uintptr) uintptr) uintptr {
	uiNextID++
	token := uiNextID
	d := &uiWindow{controls: make(map[int]uintptr), on: fn}
	uiInitWindows[token] = d
	t := uiDialogTemplate(title, cx, cy, resize)
	ret, _, err := uiDialogBox.Call(uiModule, uintptr(unsafe.Pointer(&t[0])), owner, uiCallback, token)
	runtime.KeepAlive(t)
	delete(uiInitWindows, token)
	if ret == ^uintptr(0) {
		uiMessage(owner, fmt.Sprintf("Windows could not open this window.\n\n%v", err), 0x10)
	}
	return ret
}
func uiMessage(h uintptr, s string, flags uintptr) uintptr {
	ret, _, _ := uiMsg.Call(h, uintptr(unsafe.Pointer(uiStr(s))), uintptr(unsafe.Pointer(uiStr("Jason and Lucia Editor"))), flags)
	return ret
}
func (d *uiWindow) scale(n int) int {
	dpi := uintptr(96)
	if uiDpi.Find() == nil {
		if v, _, _ := uiDpi.Call(d.h); v != 0 {
			dpi = v
		}
	}
	return (n*int(dpi) + 48) / 96
}
func (d *uiWindow) bounds() (int, int) {
	var r uiRect
	uiClient.Call(d.h, uintptr(unsafe.Pointer(&r)))
	dpi := d.scale(96)
	return int(r.Right) * 96 / dpi, int(r.Bottom) * 96 / dpi
}
func (d *uiWindow) add(id int, class, caption string, style uint32) uintptr {
	h, _, _ := uiCreate.Call(0, uintptr(unsafe.Pointer(uiStr(class))), uintptr(unsafe.Pointer(uiStr(caption))), uintptr(style|0x50000000), 0, 0, 1, 1, d.h, uintptr(id), uiModule, 0)
	d.controls[id] = h
	font, _, _ := uiSend.Call(d.h, 0x31, 0, 0)
	uiSend.Call(h, 0x30, font, 1)
	return h
}
func (d *uiWindow) at(id, x, y, w, h int) {
	if w < 1 {
		w = 1
	}
	if h < 1 {
		h = 1
	}
	uiMove.Call(d.controls[id], uintptr(d.scale(x)), uintptr(d.scale(y)), uintptr(d.scale(w)), uintptr(d.scale(h)), 1)
}
func (d *uiWindow) label(id int, s string)  { d.add(id, "STATIC", s, 0x80) }
func (d *uiWindow) button(id int, s string) { d.add(id, "BUTTON", s, uiTab) }
func (d *uiWindow) combo(id int)            { d.add(id, "COMBOBOX", "", uiTab|uiVScroll|0x3) }
func (d *uiWindow) enable(id int, on bool) {
	v := uintptr(0)
	if on {
		v = 1
	}
	uiEnable.Call(d.controls[id], v)
}
func (d *uiWindow) set(id int, s string) {
	uiSetText.Call(d.controls[id], uintptr(unsafe.Pointer(uiStr(s))))
}
func (d *uiWindow) get(id int) string {
	h := d.controls[id]
	n, _, _ := uiTextLen.Call(h)
	b := make([]uint16, n+1)
	return readControlText(h, b, uiGetText.Call)
}
func (d *uiWindow) combos(id int, values []string, sel int) {
	h := d.controls[id]
	uiSend.Call(h, 0x14b, 0, 0)
	for _, s := range values {
		uiSend.Call(h, 0x143, 0, uintptr(unsafe.Pointer(uiStr(s))))
	}
	uiSend.Call(h, 0x14e, uintptr(sel), 0)
}
func (d *uiWindow) comboIndex(id int) int {
	i, _, _ := uiSend.Call(d.controls[id], 0x147, 0, 0)
	return int(i)
}
func (d *uiWindow) list(id int, names []string) {
	h := d.add(id, "SysListView32", "", uiBorder|uiTab|1|4|8)
	flags := uintptr(0x20 | 0x10000 | 1) // full row selection, double buffering, grid
	uiSend.Call(h, uiLVM+54, flags, flags)
	for i, n := range names {
		col := uiLVCol{Mask: 1 | 2 | 4, Width: 96, Text: uiStr(n)}
		uiSend.Call(h, uiLVM+97, uintptr(i), uintptr(unsafe.Pointer(&col)))
	}
}
func (d *uiWindow) cols(id int, widths ...int) {
	for i, n := range widths {
		uiSend.Call(d.controls[id], uiLVM+30, uintptr(i), uintptr(d.scale(n)))
	}
}
func (d *uiWindow) rows(id int, rows [][]string, sel int) {
	h := d.controls[id]
	uiSend.Call(h, 0xb, 0, 0)
	uiSend.Call(h, uiLVM+9, 0, 0)
	for i, row := range rows {
		for j, s := range row {
			it := uiLVItem{Mask: 1, Item: int32(i), Sub: int32(j), Text: uiStr(s)}
			if j == 0 {
				uiSend.Call(h, uiLVM+77, 0, uintptr(unsafe.Pointer(&it)))
			} else {
				uiSend.Call(h, uiLVM+116, uintptr(i), uintptr(unsafe.Pointer(&it)))
			}
		}
	}
	if sel >= 0 && sel < len(rows) {
		it := uiLVItem{StateMask: 3, State: 3}
		uiSend.Call(h, uiLVM+43, uintptr(sel), uintptr(unsafe.Pointer(&it)))
		uiSend.Call(h, uiLVM+19, uintptr(sel), 0)
	}
	uiSend.Call(h, 0xb, 1, 0)
	uiUser.NewProc("InvalidateRect").Call(h, 0, 1)
}
func (d *uiWindow) selected(id int) int {
	i, _, _ := uiSend.Call(d.controls[id], uiLVM+12, ^uintptr(0), 2)
	return int(i)
}
func (d *uiWindow) minSize(l uintptr, w, h int) {
	p := (*uiMinMaxInfo)(unsafe.Pointer(l))
	p.MinTrack = uiPoint{int32(d.scale(w)), int32(d.scale(h))}
}

func (d *uiWindow) fitWorkArea() {
	monitor, _, _ := uiUser.NewProc("MonitorFromWindow").Call(d.h, 2)
	type info struct {
		Size          uint32
		Monitor, Work uiRect
		Flags         uint32
	}
	mi := info{}
	mi.Size = uint32(unsafe.Sizeof(mi))
	ok, _, _ := uiUser.NewProc("GetMonitorInfoW").Call(monitor, uintptr(unsafe.Pointer(&mi)))
	if ok == 0 {
		return
	}
	var r uiRect
	ok, _, _ = uiUser.NewProc("GetWindowRect").Call(d.h, uintptr(unsafe.Pointer(&r)))
	if ok == 0 {
		return
	}
	width, height := r.Right-r.Left, r.Bottom-r.Top
	workW, workH := mi.Work.Right-mi.Work.Left, mi.Work.Bottom-mi.Work.Top
	if width <= workW && height <= workH {
		return
	}
	if width > workW {
		width = workW
	}
	if height > workH {
		height = workH
	}
	uiMove.Call(d.h, uintptr(mi.Work.Left+(workW-width)/2), uintptr(mi.Work.Top+(workH-height)/2), uintptr(width), uintptr(height), 1)
}

func uiPickFile(owner uintptr, document *Document) (string, error) {
	b := make([]uint16, 32768)
	var title string
	filter := []string{"Decoded story save or ZIP", "*.zip;SARC*;memory*;*.jsav;*.dat", "All files", "*.*"}
	proc := uiFiles.NewProc("GetOpenFileNameW")
	flags := uint32(0x80000 | 0x800 | 0x8 | 0x1000)
	dir := ""
	if document != nil {
		title = "Save an edited copy with a new name"
		proc = uiFiles.NewProc("GetSaveFileNameW")
		flags = 0x80000 | 0x800 | 0x8
		dir = filepath.Dir(document.path)
		copy(b, uiUTF(document.suggestedCopyName()))
		filter = []string{"Save copy", "*.*"}
	} else {
		title = "Open a decoded manual save, autosave, or ZIP"
	}
	raw := make([]uint16, 0)
	for _, s := range filter {
		raw = append(raw, uiUTF(s)...)
	}
	raw = append(raw, 0)
	d := uiOpenFile{Owner: owner, Filter: &raw[0], Index: 1, File: &b[0], MaxFile: uint32(len(b)), Title: uiStr(title), Flags: flags}
	if dir != "" {
		d.Dir = uiStr(dir)
	}
	d.Size = uint32(unsafe.Sizeof(d))
	ret, _, _ := proc.Call(uintptr(unsafe.Pointer(&d)))
	runtime.KeepAlive(raw)
	if ret == 0 {
		code, _, _ := uiFiles.NewProc("CommDlgExtendedError").Call()
		if code != 0 {
			return "", fmt.Errorf("file dialog error 0x%X", code)
		}
		return "", nil
	}
	return syscall.UTF16ToString(b), nil
}

func uiStart() {
	uiModule, _, _ = uiKernel.NewProc("GetModuleHandleW").Call(0)
	aware := uiUser.NewProc("SetProcessDpiAwarenessContext")
	if aware.Find() == nil {
		aware.Call(^uintptr(3))
	} else {
		uiUser.NewProc("SetProcessDPIAware").Call()
	}
	init := struct{ Size, Flags uint32 }{8, 1}
	uiCommon.NewProc("InitCommonControlsEx").Call(uintptr(unsafe.Pointer(&init)))
}
