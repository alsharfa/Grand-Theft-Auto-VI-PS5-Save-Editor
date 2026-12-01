//go:build windows

package main

import "fmt"

var uiShowWindow = uiUser.NewProc("ShowWindow")

// One dialog handles a single selected layer and the whole wardrobe. Queue each
// selected layer separately so the regular review screen can undo any one choice.
func (a *uiEditor) clothesDialog(d *uiWindow, fields []Field, preferredWho string) {
	const (
		person      = 601
		slotLabel   = 602
		context     = 603
		personLabel = 604
		firstCheck  = 610
	)
	if a.document == nil {
		return
	}
	people := []string{"Lucia", "Jason"}
	choice := 0
	if preferredWho == "Jason" {
		choice = 1
	}
	var visible []Field
	omitted := map[[2]string]bool{}
	checked := func(r *uiWindow, id int) bool {
		value, _, _ := uiSend.Call(r.controls[id], 0xf0, 0, 0)
		return value == 1
	}
	fill := func(r *uiWindow) {
		who := people[choice]
		visible = a.clothesToRemove(who, fields)
		selectedCount := 0
		for i := range garmentLayers {
			id := firstCheck + i
			label := ""
			if i < len(visible) {
				f := visible[i]
				label = f.Name + "  ·  " + f.WornName[who]
			}
			r.set(id, label)
			uiShowWindow.Call(r.controls[id], uintptr(0))
			if label != "" {
				uiShowWindow.Call(r.controls[id], uintptr(5))
				var value uintptr
				if !omitted[[2]string{who, visible[i].ID}] {
					value = 1
					selectedCount++
				}
				uiSend.Call(r.controls[id], 0xf1, value, 0)
			}
		}
		note := "Select the clothes to unequip."
		if len(visible) == 0 {
			note = "No additional equipped clothing is available in these layers."
		}
		r.set(context, note)
		r.enable(1, selectedCount > 0)
	}
	uiDialog(d.h, "Unequip clothes", 348, 223, false, func(r *uiWindow, m uint32, w, l uintptr) uintptr {
		switch m {
		case uiWMInit:
			r.label(slotLabel, a.slot)
			r.label(personLabel, "Character")
			r.combo(person)
			r.combos(person, people, choice)
			r.label(context, "")
			cx, cy := r.bounds()
			r.at(slotLabel, 14, 10, cx-28, 20)
			r.at(personLabel, 14, 42, 83, 22)
			r.at(person, 103, 37, cx-117, 120)
			r.at(context, 14, 77, cx-28, 22)
			for i := range garmentLayers {
				id := firstCheck + i
				r.add(id, "BUTTON", "", uiTab|3)
				r.at(id, 14, 101+i*25, cx-28, 23)
			}
			r.add(1, "BUTTON", "&Queue selected", uiTab|1)
			r.button(2, "Cancel")
			r.at(1, cx-240, cy-42, 128, 30)
			r.at(2, cx-102, cy-42, 88, 30)
			fill(r)
			return 1
		case uiWMCommand:
			id, code := int(w&0xffff), int(w>>16)&0xffff
			switch {
			case id == person && code == 1:
				idx := r.comboIndex(person)
				if idx >= 0 && idx < len(people) {
					choice = idx
					fill(r)
				}
			case id >= firstCheck && id < firstCheck+len(visible):
				omitted[[2]string{people[choice], visible[id-firstCheck].ID}] = !checked(r, id)
				anySelected := false
				for i := range visible {
					if checked(r, firstCheck+i) {
						anySelected = true
						break
					}
				}
				r.enable(1, anySelected)
			case id == 1:
				changed := 0
				firstSelected := ""
				for i, f := range visible {
					if checked(r, firstCheck+i) {
						if changed == 0 {
							firstSelected = f.ID
						}
						a.queueValue(f, people[choice], 0, false)
						changed++
					}
				}
				if changed > 0 {
					a.refresh(d, firstSelected)
					d.set(uiStatus, fmt.Sprintf("%d clothing changes queued for %s · %s", changed, people[choice], a.slot))
					uiEndDialog.Call(r.h, 1)
				}
			case id == 2:
				uiEndDialog.Call(r.h, 0)
			default:
				return 0
			}
			return 1
		case uiWMClose:
			uiEndDialog.Call(r.h, 0)
			return 1
		}
		return 0
	})
}
