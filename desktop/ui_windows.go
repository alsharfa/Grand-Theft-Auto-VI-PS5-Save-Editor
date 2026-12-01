//go:build windows

package main

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"unsafe"
)

const (
	uiOpen = 101 + iota
	uiFull
	uiSource
	uiSlotLabel
	uiSlot
	uiGroupLabel
	uiGroup
	uiList
	uiNote
	uiEdit
	uiCopy
	uiReview
	uiStatus
	uiDetails
	uiClothes
)

func (a *uiEditor) load(h uintptr, path string) bool {
	doc, err := OpenDocument(path)
	if err != nil {
		uiMessage(h, err.Error(), 0x10)
		return false
	}
	if err = a.useDocument(doc, path, uiViewContext{}); err != nil {
		uiMessage(h, err.Error(), 0x10)
		return false
	}
	return true
}
func (a *uiEditor) setGroups(d *uiWindow) {
	selected := a.updateGroups()
	d.combos(uiGroup, a.groups, selected)
}
func (a *uiEditor) selected(d *uiWindow) (Field, bool) {
	i := d.selected(uiList)
	if i < 0 || i >= len(a.view) {
		return Field{}, false
	}
	return a.view[i], true
}
func (a *uiEditor) showSelection(d *uiWindow) {
	if a.filling {
		return
	}
	f, ok := a.selected(d)
	d.enable(uiEdit, ok && a.canEditRow(f))
	d.set(uiEdit, "&Edit values…")
	if ok && f.Group == wornClothesGroup {
		d.set(uiEdit, "Unequip…")
	}
	note := ""
	if ok {
		note = f.Note
		if f.Write == nil {
			note = "Read only. " + note
		}
		if f.Jason == nil && f.Lucia != nil {
			note = "Jason’s value is unavailable in this slot. " + note
		}
		if f.Lucia == nil && f.Jason != nil {
			note = "Lucia’s value is unavailable in this slot. " + note
		}
	}
	d.set(uiNote, note)
}
func (a *uiEditor) summary() string {
	if a.document == nil {
		return "Open a decoded save to compare Jason and Lucia."
	}
	s := fmt.Sprintf("%s  ·  %d fields shown  ·  %d pending across all slots", a.slot, len(a.view), len(a.queue))
	if len(a.warnings) > 0 {
		s += fmt.Sprintf("  ·  %d slot notes", len(a.warnings))
	}
	return s
}
func (a *uiEditor) refresh(d *uiWindow, selectedID string) {
	a.filling = true
	sel := a.selectView(selectedID)
	rows := make([][]string, 0, len(a.view))
	for _, f := range a.view {
		rows = append(rows, []string{f.Group, f.Name, a.display(f, "Jason"), a.display(f, "Lucia")})
	}
	d.rows(uiList, rows, sel)
	a.filling = false
	upgrades := a.visibleUpgrades()
	d.enable(uiCopy, len(upgrades) > 0)
	if a.document != nil {
		d.set(uiCopy, fmt.Sprintf("Copy &upgrades to Lucia (%d)…", len(upgrades)))
	}
	d.enable(uiReview, len(a.queue) > 0)
	d.enable(uiSlot, a.document != nil)
	d.enable(uiGroup, a.document != nil)
	d.enable(uiClothes, a.document != nil)
	d.enable(uiDetails, len(a.warnings) > 0)
	d.set(uiReview, fmt.Sprintf("&Review changes (%d)…", len(a.queue)))
	d.set(uiStatus, a.summary())
	a.showSelection(d)
}
func (a *uiEditor) showDoc(d *uiWindow, selectedID string) {
	d.set(uiSource, a.source)
	for i, s := range a.slots {
		if s == a.slot {
			d.combos(uiSlot, a.slots, i)
			break
		}
	}
	a.setGroups(d)
	a.refresh(d, selectedID)
}
func (a *uiEditor) switchSlot(d *uiWindow) {
	idx := d.comboIndex(uiSlot)
	if idx < 0 || idx >= len(a.slots) {
		return
	}
	next := a.slots[idx]
	if next == a.slot {
		return
	}
	fs, notes, err := a.document.Fields(next)
	if err != nil {
		for i, s := range a.slots {
			if s == a.slot {
				d.combos(uiSlot, a.slots, i)
				break
			}
		}
		uiMessage(d.h, err.Error(), 0x10)
		return
	}
	a.slot = next
	a.fields = fs
	a.warnings = notes
	a.setGroups(d)
	a.refresh(d, "")
}
func (a *uiEditor) discard(h uintptr) bool {
	if len(a.queue) == 0 {
		return true
	}
	return uiMessage(h, fmt.Sprintf("Discard %d pending changes?", len(a.queue)), 0x134) == 6
}
func (a *uiEditor) open(d *uiWindow) {
	path, err := uiPickFile(d.h, nil)
	if err != nil {
		uiMessage(d.h, err.Error(), 0x10)
		return
	}
	if path != "" && a.discard(d.h) && a.load(d.h, path) {
		a.showDoc(d, "")
	}
}
func uiLaunchFull(h uintptr) {
	self, err := os.Executable()
	if err == nil {
		p := filepath.Join(filepath.Dir(self), "GTA VI Save Editor.exe")
		cmd := exec.Command(p)
		cmd.Dir = filepath.Dir(self)
		err = cmd.Start()
		if err == nil {
			_ = cmd.Process.Release()
			return
		}
	}
	uiMessage(h, "Could not start GTA VI Save Editor.exe. Extract the entire release to one folder.\n\n"+err.Error(), 0x10)
}
func (a *uiEditor) editSelected(d *uiWindow) {
	if f, ok := a.selected(d); ok {
		a.edit(d, f, a.preferredCharacter(f))
	}
}
func (a *uiEditor) edit(d *uiWindow, f Field, preferred string) {
	if !a.canEditRow(f) || preferred != "" && !a.canEditFor(f, preferred) {
		return
	}
	if f.Group == wornClothesGroup {
		if preferred == "" && !a.canEditFor(f, "Lucia") {
			preferred = "Jason"
		}
		a.clothesDialog(d, []Field{f}, preferred)
		return
	}
	const (
		heading    = 201
		note       = 202
		jLabel     = 203
		jVal       = 204
		lLabel     = 205
		lVal       = 206
		rangeLabel = 207
		jRepair    = 208
		lRepair    = 209
	)
	chars := []string{"Jason", "Lucia"}
	ids := []int{jVal, lVal}
	repairs := []int{jRepair, lRepair}
	uiDialog(d.h, "Edit character values", 316, 187, false, func(e *uiWindow, m uint32, w, l uintptr) uintptr {
		switch m {
		case uiWMInit:
			e.label(heading, f.Group+"  /  "+f.Name)
			e.label(note, f.Note)
			e.add(jLabel, "STATIC", "&Jason", 0)
			e.add(jVal, "EDIT", "", uiTab|uiBorder|0x80)
			e.add(lLabel, "STATIC", "&Lucia", 0)
			e.add(lVal, "EDIT", "", uiTab|uiBorder|0x80)
			e.label(rangeLabel, uiAllowedValues(f))
			if f.Reapply {
				for i, who := range chars {
					e.add(repairs[i], "BUTTON", "Reapply for "+who, uiTab|3)
					p := amount(f, who)
					if v, yes := a.draft(f, who); yes && p != nil && v == *p {
						uiSend.Call(e.controls[repairs[i]], 0xf1, 1, 0)
					}
					e.enable(repairs[i], p != nil && f.RepairFor(who))
				}
			}
			e.add(1, "BUTTON", "&Queue edits", uiTab|1)
			e.button(2, "Cancel")
			cx, cy := e.bounds()
			w2 := (cx - 46) / 2
			e.at(heading, 14, 13, cx-28, 24)
			e.at(note, 14, 42, cx-28, 55)
			e.at(jLabel, 14, 103, w2, 18)
			e.at(lLabel, 30+w2, 103, w2, 18)
			e.at(jVal, 14, 126, w2, 28)
			e.at(lVal, 30+w2, 126, w2, 28)
			e.at(rangeLabel, 14, 163, cx-28, 26)
			if f.Reapply {
				e.at(jRepair, 14, 191, w2, 26)
				e.at(lRepair, 30+w2, 191, w2, 26)
			}
			e.at(1, cx-220, cy-43, 108, 30)
			e.at(2, cx-104, cy-43, 90, 30)
			focus := uintptr(0)
			focusWho := uiFocusCharacter(f, preferred)
			for i, who := range chars {
				p := amount(f, who)
				s := uiAmount(p)
				if v, yes := a.draft(f, who); yes {
					s = strconv.FormatInt(v, 10)
				}
				e.set(ids[i], s)
				e.enable(ids[i], p != nil)
				uiSend.Call(e.controls[ids[i]], 0xc5, 24, 0)
				if who == focusWho {
					focus = e.controls[ids[i]]
				}
			}
			if focus != 0 {
				uiSetFocus.Call(focus)
				uiSend.Call(focus, 0xb1, 0, ^uintptr(0))
				return 0
			}
			return 1
		case uiWMCommand:
			switch int(w & 0xffff) {
			case 1:
				values := map[string]int64{}
				for i, who := range chars {
					base := amount(f, who)
					if base == nil {
						continue
					}
					v, err := uiFieldValue(e.get(ids[i]), f, who)
					if err != nil {
						uiMessage(e.h, err.Error(), 0x30)
						uiSetFocus.Call(e.controls[ids[i]])
						return 1
					}
					values[who] = v
				}
				for i, who := range chars {
					v, ok := values[who]
					if !ok {
						continue
					}
					reapply := false
					if f.RepairFor(who) {
						on, _, _ := uiSend.Call(e.controls[repairs[i]], 0xf0, 0, 0)
						reapply = on == 1
					}
					a.queueValue(f, who, v, reapply)
				}
				uiEndDialog.Call(e.h, 1)
				return 1
			case 2:
				uiEndDialog.Call(e.h, 0)
				return 1
			}
		case uiWMClose:
			uiEndDialog.Call(e.h, 0)
			return 1
		}
		return 0
	})
	a.refresh(d, f.ID)
}
func (a *uiEditor) copyRows(d *uiWindow) {
	proposed := a.visibleUpgrades()
	fields := make(map[string]Field, len(a.view))
	for _, f := range a.view {
		fields[f.ID] = f
	}
	revised := 0
	for _, p := range proposed {
		if _, ok := a.queue[uiChangeKey{p.Slot, p.ID, p.Who}]; ok {
			revised++
		}
	}
	desc := fmt.Sprintf("%s  ·  %s\n\n%d of %d shown fields have an upgrade for Lucia. The comparison includes pending edits. Lucia keeps her larger quantities, higher progression and exclusive items.", a.slot, a.group, len(proposed), len(a.view))
	if len(proposed) == 0 {
		uiMessage(d.h, desc, 0x40)
		return
	}
	if revised > 0 {
		desc += fmt.Sprintf("\n\n%d existing Lucia edits would be revised.", revised)
	}
	desc += "\n\nQueue these upgrades for review?"
	if uiMessage(d.h, desc, 0x124) != 6 {
		return
	}
	keep, _ := a.selected(d)
	for _, p := range proposed {
		a.queueValue(fields[p.ID], p.Who, p.Value, false)
	}
	a.refresh(d, keep.ID)
}

func (a *uiEditor) review(d *uiWindow) {
	const (
		list   = 301
		remove = 302
		save   = 303
		desc   = 304
	)
	keep, _ := a.selected(d)
	preferred := uiViewContext{a.slot, a.group, keep.ID}
	var pending []uiDraft
	fill := func(r *uiWindow, sel int) {
		pending = a.orderedDrafts()
		rows := make([][]string, 0, len(pending))
		for _, q := range pending {
			requested := strconv.FormatInt(q.Value, 10)
			if q.saved == q.Value {
				requested += " (reapply)"
			}
			saved := strconv.FormatInt(q.saved, 10)
			if q.group == wornClothesGroup {
				requested = "Unequip"
				saved = "Equipped"
			}
			rows = append(rows, []string{q.Slot, q.Who, q.group + " / " + q.name, saved, requested})
		}
		if sel >= len(rows) {
			sel = len(rows) - 1
		}
		r.rows(list, rows, sel)
		r.enable(save, len(rows) > 0)
		r.enable(remove, len(rows) > 0)
		r.set(desc, fmt.Sprintf("%d pending changes across all save slots", len(pending)))
	}
	layout := func(r *uiWindow) {
		cx, cy := r.bounds()
		r.at(desc, 12, 12, cx-24, 24)
		r.at(list, 12, 40, cx-24, cy-98)
		r.at(remove, 12, cy-44, 143, 31)
		r.at(2, cx-265, cy-44, 93, 31)
		r.at(save, cx-162, cy-44, 150, 31)
		fieldWidth := cx - 24 - 351
		if fieldWidth < 115 {
			fieldWidth = 115
		}
		r.cols(list, 97, 65, fieldWidth, 83, 80)
	}
	uiDialog(d.h, "Review pending changes", 502, 278, true, func(r *uiWindow, m uint32, w, l uintptr) uintptr {
		switch m {
		case uiWMInit:
			r.label(desc, "")
			r.list(list, []string{"Save slot", "Character", "Field", "Saved", "Requested"})
			r.button(remove, "&Remove selected")
			r.button(2, "&Back")
			r.button(save, "&Save edited copy…")
			r.fitWorkArea()
			layout(r)
			fill(r, 0)
			return 1
		case uiWMSize:
			if r.controls[list] != 0 {
				layout(r)
			}
			return 1
		case uiWMMinMax:
			r.minSize(l, 500, 285)
			return 1
		case uiWMCommand:
			switch int(w & 0xffff) {
			case 2:
				uiEndDialog.Call(r.h, 0)
				return 1
			case remove:
				i := r.selected(list)
				if i >= 0 && i < len(pending) {
					q := pending[i]
					delete(a.queue, uiChangeKey{q.Slot, q.ID, q.Who})
					fill(r, i)
				}
				return 1
			case save:
				path, err := uiPickFile(r.h, a.document)
				if err != nil {
					uiMessage(r.h, err.Error(), 0x10)
					return 1
				}
				if path == "" {
					return 1
				}
				changes := make([]Change, 0, len(pending))
				for _, q := range pending {
					changes = append(changes, q.Change)
				}
				verified, err := a.document.ExportCopy(path, changes)
				if err != nil {
					uiMessage(r.h, err.Error(), 0x10)
					return 1
				}
				clear(a.queue)
				if err = a.useDocument(verified, path, preferred); err == nil {
					a.showDoc(d, preferred.field)
					uiMessage(r.h, "The verified edited copy is now open:\n\n"+path, 0x40)
				} else {
					uiMessage(r.h, "Saved and verified the edited copy at:\n\n"+path+"\n\nCould not open its selected view: "+err.Error(), 0x40)
				}
				uiEndDialog.Call(r.h, 1)
				return 1
			}
		case uiWMClose:
			uiEndDialog.Call(r.h, 0)
			return 1
		}
		return 0
	})
	a.refresh(d, preferred.field)
}
func (a *uiEditor) slotNotes(d *uiWindow) {
	const notes = 401
	layout := func(r *uiWindow) {
		cx, cy := r.bounds()
		r.at(notes, 12, 12, cx-24, cy-67)
		r.at(2, cx-100, cy-43, 88, 30)
	}
	uiDialog(d.h, a.slot+" – field notes", 405, 210, true, func(r *uiWindow, m uint32, w, l uintptr) uintptr {
		switch m {
		case uiWMInit:
			r.add(notes, "EDIT", strings.Join(a.warnings, "\r\n\r\n"), uiTab|uiBorder|uiVScroll|4|0x40|0x800)
			r.button(2, "&Close")
			r.fitWorkArea()
			layout(r)
			return 1
		case uiWMSize:
			if r.controls[notes] != 0 {
				layout(r)
			}
			return 1
		case uiWMMinMax:
			r.minSize(l, 380, 230)
			return 1
		case uiWMClose:
			uiEndDialog.Call(r.h, 0)
			return 1
		case uiWMCommand:
			if id := int(w & 0xffff); id == 1 || id == 2 {
				uiEndDialog.Call(r.h, 0)
				return 1
			}
		}
		return 0
	})
}

func (a *uiEditor) layout(d *uiWindow) {
	cx, cy := d.bounds()
	d.at(uiOpen, 12, 12, 110, 31)
	d.at(uiFull, cx-156, 12, 144, 31)
	d.at(uiClothes, cx-265, 12, 99, 31)
	d.at(uiSource, 133, 18, cx-407, 25)
	d.at(uiSlotLabel, 12, 58, 63, 21)
	d.at(uiSlot, 78, 53, 150, 215)
	d.at(uiGroupLabel, 250, 58, 45, 21)
	d.at(uiGroup, 298, 53, cx-310, 270)
	d.at(uiList, 12, 92, cx-24, cy-238)
	d.at(uiNote, 12, cy-139, cx-24, 48)
	d.at(uiEdit, 12, cy-87, 110, 31)
	d.at(uiCopy, 130, cy-87, 193, 31)
	d.at(uiReview, cx-175, cy-87, 163, 31)
	d.at(uiStatus, 12, cy-39, cx-131, 29)
	d.at(uiDetails, cx-106, cy-45, 94, 30)
	cash := (cx - 24) * 19 / 100
	group := (cx - 24) * 19 / 100
	field := cx - 24 - 2*cash - group - 22
	d.cols(uiList, group, field, cash, cash)
}
func runGUI(initialPath string) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	uiStart()
	a := uiEditor{queue: make(map[uiChangeKey]uiDraft), group: uiAllGroups}
	uiDialog(0, "Jason and Lucia Editor", 523, 313, true, func(d *uiWindow, m uint32, w, l uintptr) uintptr {
		switch m {
		case uiWMInit:
			d.button(uiOpen, "&Open save…")
			d.add(uiSource, "STATIC", "No save selected", 0x8000|0x80)
			d.button(uiFull, "Open &full editor")
			d.button(uiClothes, "&Clothes…")
			d.label(uiSlotLabel, "Save slot")
			d.combo(uiSlot)
			d.label(uiGroupLabel, "Group")
			d.combo(uiGroup)
			d.list(uiList, []string{"Group", "Field", "Jason", "Lucia"})
			d.label(uiNote, "")
			d.button(uiEdit, "&Edit values…")
			d.button(uiCopy, "Copy &upgrades to Lucia…")
			d.button(uiReview, "&Review changes…")
			d.label(uiStatus, "")
			d.button(uiDetails, "Slot &notes…")
			d.fitWorkArea()
			a.layout(d)
			a.refresh(d, "")
			if initialPath != "" && a.load(d.h, initialPath) {
				a.showDoc(d, "")
			}
			return 1
		case uiWMSize:
			if d.controls[uiList] != 0 {
				a.layout(d)
			}
			return 1
		case uiWMMinMax:
			d.minSize(l, 565, 405)
			return 1
		case uiWMClose:
			if a.discard(d.h) {
				uiEndDialog.Call(d.h, 0)
			}
			return 1
		case uiWMCommand:
			id, code := int(w&0xffff), int(w>>16)&0xffff
			switch id {
			case uiOpen:
				a.open(d)
			case uiClothes:
				a.clothesDialog(d, a.fields, "Lucia")
			case uiFull:
				uiLaunchFull(d.h)
			case uiSlot:
				if code == 1 {
					a.switchSlot(d)
				}
			case uiGroup:
				idx := d.comboIndex(uiGroup)
				if code == 1 && idx >= 0 && idx < len(a.groups) {
					a.group = a.groups[idx]
					a.refresh(d, "")
				}
			case uiEdit, 1:
				a.editSelected(d)
			case uiCopy:
				a.copyRows(d)
			case uiReview:
				a.review(d)
			case uiDetails:
				a.slotNotes(d)
			case 2:
				if a.discard(d.h) {
					uiEndDialog.Call(d.h, 0)
				}
			default:
				return 0
			}
			return 1
		case uiWMNotify:
			n := (*uiNMHeader)(unsafe.Pointer(l))
			if int(n.ID) == uiList {
				switch n.Code {
				case uiListNotifyChanged:
					a.showSelection(d)
				case uiClick, uiDoubleClick:
					activation := (*uiItemActivate)(unsafe.Pointer(l))
					row, col := d.hitCell(uiList, activation.Action)
					f, who, ok := a.cellTarget(row, col)
					if n.Code == uiDoubleClick && ok {
						a.edit(d, f, who)
					}
				}
			}
		}
		return 0
	})
}
