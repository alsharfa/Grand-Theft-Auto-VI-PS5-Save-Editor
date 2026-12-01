"use strict";

(() => {
    const dialog = $("trophy-dialog");
    const storagePrefix = "gta-vi.trophy-checklist.v1.";
    const trophies = PROGRESS_CATALOG.filter(item => item.domain === "trophy").map((item, id) => ({
        id, name: item.name, grade: item.aliases[0][0].toUpperCase() + item.aliases[0].slice(1),
        hidden: item.aliases.includes("hidden"),
        objective: item.detail.replace(/^(?:Bronze|Silver|Gold|Platinum) PS5 trophy\. /, "")
    }));
    const relatedStats = {
        "Cunning Stunts": ["trophy-stunts", "trophy-stunt-jumps", "trophy-base-jumps", "trophy-knife-flights", "trophy-under-bridges"],
        "Don’t Touch My Deck": ["trophy-card-sets", "trophy-cards", "trophy-collectibles"],
        "One Last Thing": ["trophy-challenges"],
        "Maximum Withdrawal": ["trophy-vaults"]
    };
    const targets = {
        "a-long-road": 100, "cunning-stunts": 250, "whip-it-good": 100,
        "earn-cash-not-kudos": 20, "the-shootist": 42, "dime-on-the-dollar": 250000,
        "stick-fiddler": 1, "dont-touch-my-deck": 3, "one-last-thing": 50, "trophy-vaults": 5
    };
    let current = 0;
    let checked = new Set();
    let storageAvailable = true;
    let visible = [];
    let slot;
    let spotKey;
    let challengeKey;
    let fieldsByTrophy = new Map();

    function clean(text) {
        return text.toLowerCase().replace(/[’']/g, "").replace(/[^a-z0-9]+/g, " ").trim();
    }
    function node(tag, text, className) {
        const e = document.createElement(tag);
        if (text !== undefined) e.textContent = text;
        if (className) e.className = className;
        return e;
    }
    function status(text, error = false) {
        $("trophy-status").textContent = text;
        $("trophy-status").classList.toggle("error", error);
    }
    function loadChecks() {
        checked = new Set();
        try {
            for (const {id} of trophies) if (localStorage.getItem(storagePrefix + id) === "1") checked.add(id);
            storageAvailable = true;
        } catch {
            storageAvailable = false;
            status("The personal checklist could not be opened on this PC.", true);
        }
    }
    function draftKey(area, field) {
        return JSON.stringify([slot.id, area, field.key]);
    }
    function trophyFieldIndex(slot) {
        const result = new Map();
        if (slot) {
            const secretFields = new Map((slot.sections.secrets?.fields || []).map(f => [f.key,f]));
            const savedFields = slot.sections.trophies?.fields || [];
            for (const trophy of trophies) {
                const rows = [];
                const slug = clean(trophy.name).replaceAll(" ", "-");
                const mission = "trophy-mission-" + String(trophy.id).padStart(2,"0");
                for (const field of savedFields) {
                    const meditation = slug === "positive-mental-attitude" && /^meditation-[a-f0-9]{8}$/.test(field.key);
                    const challenge = slug === "one-last-thing" && /^challenge-[a-f0-9]{8}$/.test(field.key);
                    if (field.key === slug || field.key === mission || meditation || challenge) rows.push({area:"trophies",field});
                }
                for (const key of relatedStats[trophy.name] || []) {
                    const field = secretFields.get(key);
                    if (!field) continue;
                    if (key === "trophy-challenges") {
                        if (!rows.some(r=>r.field.key==="one-last-thing"))
                            rows.push({area:"secrets",field:{...field,kind:"info",detail:"Recorded story total. Individual challenge records are unavailable for editing in this slot."}});
                    } else rows.push({area:"secrets",field});
                }
                result.set(trophy.id, rows);
            }
        }
        return result;
    }
    window.editableTrophyNames = targetSlot => {
        const fields = trophyFieldIndex(targetSlot);
        return new Set(trophies.filter(t=>fields.get(t.id)?.some(r=>r.field.kind!=="info")).map(t=>t.name));
    };
    function collectFields() {
        slot = loaded?.report.slots.find(s => s.id === $("trophy-slot").value);
        fieldsByTrophy = trophyFieldIndex(slot);
    }
    const fieldsFor = id => fieldsByTrophy.get(id) || [];
    function pendingFor(rows) {
        return rows.some(({area,field}) => drafts.has(draftKey(area,field)));
    }
    function setChecklist() {
        const id = current;
        const requested = $("trophy-check").checked;
        try {
            if (requested) localStorage.setItem(storagePrefix + id, "1");
            else localStorage.removeItem(storagePrefix + id);
        } catch {
            $("trophy-check").checked = checked.has(id);
            status("Could not save this checklist change on this PC.", true);
            return;
        }
        if (requested) checked.add(id); else checked.delete(id);
        refreshChecklist();
        status(trophies[id].name + (requested ? " checked on your personal list." : " removed from your personal list."));
    }
    // Checklist updates can arrive while the user is entering a save value.
    // Rebuild the form only if a filter actually changes the selected trophy.
    function refreshChecklist() {
        const previous = current;
        list();
        if (current !== previous) detail();
        else {
            $("trophy-check").checked = checked.has(current);
            $("trophy-check").disabled = !storageAvailable;
        }
    }
    function filterRows() {
        const query = clean($("trophy-search").value);
        const grade = $("trophy-grade").value;
        const mode = $("trophy-filter").value;
        return trophies.filter(t => {
            if (grade && t.grade !== grade) return false;
            if (query && !clean(t.name + " " + t.objective).includes(query)) return false;
            const fields = fieldsFor(t.id);
            if (mode === "checked") return checked.has(t.id);
            if (mode === "unchecked") return !checked.has(t.id);
            if (mode === "editable") return fields.some(r => r.field.kind === "number" || r.field.kind === "choice");
            if (mode === "tracked") return fields.length > 0;
            if (mode === "queued") return pendingFor(fields);
            return true;
        });
    }
    function list() {
        visible = filterRows();
        if (!visible.some(trophy => trophy.id === current)) {
            current = visible[0]?.id ?? -1;
            dialog.querySelector(".trophy-detail").scrollTop = 0;
        }
        $("trophy-list").replaceChildren(...visible.map(t => {
            const option = node("div", t.name, "trophy-option");
            option.id = "trophy-option-" + t.id;
            option.dataset.trophy = t.id;
            option.setAttribute("role", "option");
            option.setAttribute("aria-selected", String(t.id === current));
            const rows = fieldsFor(t.id);
            const state = [t.grade];
            if (checked.has(t.id)) state.push("Checked");
            if (pendingFor(rows)) state.push("Queued");
            else if (rows.some(({field}) => field.kind === "choice" || field.kind === "number")) state.push("Editable");
            else if (slot) state.push(rows.length ? "Read-only save data" : "Checklist only");
            option.append(node("small",state.join(" · ")));
            return option;
        }));
        if (current >= 0) $("trophy-list").setAttribute("aria-activedescendant", "trophy-option-" + current);
        else $("trophy-list").removeAttribute("aria-activedescendant");
        $("trophy-count").textContent = visible.length + (visible.length === 1 ? " trophy" : " trophies");
        $("trophy-summary").textContent = checked.size + " of " + trophies.length + " checked on this PC";
    }
    function setDraft(trophy, area, field, value) {
        const key = draftKey(area,field);
        if (value === field.value) {
            drafts.delete(key);
        } else {
            drafts.set(key, {
                scope:slot.id, category:area, key:field.key, value,
                label:trophy.name + " · " + field.label, trophyName:trophy.name, old:pretty(field,field.value,area),
                display:pretty(field,value,area), invalid:false
            });
        }
    }
    function queue(trophy, area, field, value) {
        if (!drafts.has(draftKey(area,field)) && drafts.size >= 2048 && value !== field.value) {
            status("Save the current 2,048 pending changes before adding another.", true);
            return;
        }
        setDraft(trophy,area,field,value);
        render();
        const panel = $("trophy-fields").querySelector('[data-field="' + CSS.escape(field.key) + '"]');
        const next = panel?.querySelector("input, select") || (visible.length ? $("trophy-list") : $("trophy-reset"));
        next.focus({preventScroll:true});
        buttons();
        status(value === field.value ? "Saved value retained." : slotNames[slot.id] + " · " + field.label + " queued.");
    }
    function numberEditor(trophy, area, field, pending, goal) {
        const wrapper = node("div");
        const form = node("form", undefined, "trophy-edit");
        const label = node("label", "New value");
        const input = node("input");
        input.type = "text"; input.inputMode = "numeric"; input.autocomplete = "off";
        input.value = pending?.value ?? field.value;
        input.setAttribute("aria-label", "New " + field.label);
        input.oninput = () => {
            if (input.hasAttribute("aria-invalid")) { input.removeAttribute("aria-invalid"); status(""); }
        };
        const button = node("button", "Queue");
        button.type = "submit";
        label.append(input); form.append(label,button); wrapper.append(form);
        form.onsubmit = event => {
            event.preventDefault();
            const value = numberValue(input.value,[{field}]);
            if (value === null) {
                input.setAttribute("aria-invalid","true");
                status("Enter a whole number from " + field.min.toLocaleString("en-US") + " to " + field.max.toLocaleString("en-US") + ".", true);
                input.focus();
                return;
            }
            queue(trophy,area,field,value);
        };
        const tools = node("div",undefined,"trophy-presets");
        if (goal && goal - 1 >= field.min && goal <= field.max) {
            for (const [label,num] of [["One short",goal - 1],["Target",goal]]) {
                const preset = node("button", label + " (" + num.toLocaleString("en-US") + ")");
                preset.type = "button";
                preset.title = "Queue " + num.toLocaleString("en-US") + " for " + field.label;
                preset.onclick = () => queue(trophy,area,field,String(num));
                tools.append(preset);
            }
        }
        if (pending) {
            const undo = node("button", "Remove edit"); undo.type = "button";
            undo.onclick = () => queue(trophy,area,field,field.value);
            tools.append(undo);
        }
        if (tools.childElementCount) wrapper.append(tools);
        return wrapper;
    }
    function choiceEditor(trophy, area, field, pending) {
        const form = node("form",undefined,"trophy-edit");
        const label = node("label","New state");
        const select = node("select");
        select.setAttribute("aria-label", "New state for " + field.label);
        for (const option of field.options) select.add(new Option(option.label,option.value));
        select.value = pending?.value ?? field.value;
        label.append(select);
        const submit = node("button","Queue"); submit.type = "submit";
        form.append(label,submit);
        form.onsubmit = event => {
            event.preventDefault();
            if (field.options.some(o => o.value === select.value)) queue(trophy,area,field,select.value);
        };
        if (pending) {
            const undo = node("button","Remove edit"); undo.type = "button";
            undo.onclick = () => queue(trophy,area,field,field.value); form.append(undo);
        }
        return form;
    }
    function displayProgress(area, field, value) {
        if (field.key.startsWith("meditation-")) return value === "true" ? "Visited" : value === "false" ? "Unvisited" : value;
        if (field.key.startsWith("challenge-")) return value === "true" ? "Complete" : value === "false" ? "Incomplete" : value;
        if (field.key === "a-long-road" || field.key === "you-wainker") return String(value) + "%";
        if (field.key === "dime-on-the-dollar" && /^\d+$/.test(String(value))) return "$" + BigInt(value).toLocaleString("en-US");
        if (field.kind === "info" && /^\d+$/.test(String(value))) return BigInt(value).toLocaleString("en-US");
        return pretty(field,String(value),area);
    }
    function fieldPanel(trophy, {area,field}) {
        const box = node("div",undefined,"trophy-field");
        box.dataset.field = field.key;
        const pending = drafts.get(draftKey(area,field));
        const goal = targets[field.key];
        box.append(node("strong",(area === "secrets" ? "Story counter · " : "") + field.label));
        const reading = node("p", "Saved " + displayProgress(area,field,field.value), "trophy-save-reading");
        if (goal) reading.append(document.createTextNode(" · Objective " + displayProgress(area,field,goal)));
        if (field.kind === "info") reading.append(document.createTextNode(" · Read-only"));
        if (pending) reading.append(node("span"," · Queued " + displayProgress(area,field,pending.value),"trophy-queued"));
        box.append(reading);
        if (goal && Number.isFinite(Number(field.value))) {
            const bar = node("progress",undefined,"trophy-meter");
            bar.max = goal;
            bar.value = Math.min(goal, Number(field.value));
            bar.setAttribute("aria-label", "Saved " + field.label);
            bar.setAttribute("aria-valuetext",displayProgress(area,field,field.value) + " toward " + displayProgress(area,field,goal));
            box.append(bar);
        }
        const extra = {
            "trophy-vaults":"The trophy also requires escaping after the robberies.",
            "trophy-card-sets":"This total includes collectible sets of other types.",
            "trophy-collectibles":"This total includes collectibles of other types."
        }[field.key];
        if (field.detail || extra) box.append(node("p",[field.detail,extra].filter(Boolean).join(" "),"trophy-field-note"));
        if (field.kind === "number") box.append(numberEditor(trophy,area,field,pending,goal));
        if (field.kind === "choice") box.append(choiceEditor(trophy,area,field,pending));
        return box;
    }
    function challengePicker(trophy, entries, summary) {
        const wrap = node("div",undefined,"challenge-picker");
        const effective = ({area,field}) => drafts.get(draftKey(area,field))?.value ?? field.value;
        const category = ({field}) => field.label.match(/^(.+?)\s+\d+(?:\s|$)/)?.[1] ?? "Challenges";
        const groups = [...new Set(entries.map(category))];
        const firstAvailable = rows => rows.find(e => e.field.kind === "choice") || rows[0];
        const active = entries.find(e => e.field.key === challengeKey) || firstAvailable(entries);
        const group = category(active);
        const members = entries.filter(e => category(e) === group);
        const groupLabel = node("label","Category"), itemLabel = node("label","Challenge");
        const categoryMenu = node("select"), itemMenu = node("select");
        for (const name of groups) {
            const groupRows = entries.filter(row => category(row) === name);
            const recorded = groupRows.filter(row => row.field.value === "true").length;
            categoryMenu.add(new Option(name + " · " + recorded + "/" + groupRows.length + " saved",name));
        }
        for (const entry of members) {
            const field = entry.field;
            const note = drafts.has(draftKey(entry.area,field)) ? "Queued" : displayProgress(entry.area,field,field.value);
            itemMenu.add(new Option(field.label+" · "+note,field.key));
        }
        categoryMenu.value = group;
        itemMenu.value = challengeKey = active.field.key;
        function pick(key,which) {
            challengeKey=key;
            detail();
            dialog.querySelectorAll(".challenge-selects select")[which].focus();
        }
        categoryMenu.onchange = () => pick(firstAvailable(entries.filter(e => category(e) === categoryMenu.value)).field.key,0);
        itemMenu.onchange = () => pick(itemMenu.value,1);
        groupLabel.append(categoryMenu); itemLabel.append(itemMenu);
        const selects = node("div",undefined,"challenge-selects");
        selects.append(groupLabel,itemLabel);
        const savedCount = entries.filter(e => e.field.value === "true").length;
        const plannedCount = entries.filter(e => effective(e) === "true").length;
        const completeLayout = entries.length === 80 && entries.every(e => ["true","false"].includes(e.field.value))
            && summary?.value === String(savedCount);
        if (completeLayout && plannedCount !== savedCount)
            wrap.append(node("p","With queued edits, "+plannedCount+" of 80 challenges will be complete.","trophy-queued challenge-progress"));
        const needed = 49 - plannedCount;
        const available = entries.filter(e => effective(e) === "false" && e.field.kind === "choice"
            && e.field.options.some(o=>o.value === "true"));
        if (completeLayout && needed > 0 && available.length >= needed && drafts.size + needed <= 2048) {
            const plan = available.slice(0,needed);
            const preview = node("details",undefined,"challenge-preview");
            preview.append(node("summary","Prepare 49 of 50…"));
            const description = needed + (needed === 1 ? " challenge" : " challenges");
            preview.append(node("p","Review "+description+" in game-menu order. Queuing this list brings your total to 49. Complete one more in the game to reach 50."));
            const list = node("ul");
            for (const {field} of plan) list.append(node("li",field.label));
            const commit = node("button","Queue "+description);
            commit.type = "button";
            commit.onclick = () => {
                for (const {area,field} of plan) setDraft(trophy,area,field,"true");
                render(); buttons();
                $("trophy-review").focus({preventScroll:true});
                status(description+" queued for "+slotNames[slot.id]+".");
            };
            preview.append(list,commit); wrap.append(preview);
        }
        wrap.append(selects,fieldPanel(trophy,active));
        return wrap;
    }
    function detail() {
        $("trophy-slot-wrap").hidden = !loaded?.report.slots.length;
        const t = trophies[current];
        $("trophy-content").hidden = !t;
        $("trophy-empty").hidden = !!t;
        if (!t) return;
        $("trophy-name").textContent = t.name;
        $("trophy-meta").textContent = t.grade + (t.hidden ? " · Hidden trophy" : "");
        $("trophy-objective").textContent = t.objective;
        $("trophy-check").checked = checked.has(t.id);
        $("trophy-check").disabled = !storageAvailable;
        $("trophy-opensave").hidden = !!loaded;
        const entries = fieldsFor(t.id);
        const unavailable = slot ? "No verified save field is available for this trophy in the selected slot." :
            loaded ? "Choose a story slot to view or edit its trophy progress." : "Open a story save to inspect supported objectives.";
        const spots = entries.filter(e => e.field.key.startsWith("meditation-"));
        const challenges = entries.filter(e => e.field.key.startsWith("challenge-"));
        const panels = entries.filter(e => !/^(?:meditation|challenge)-/.test(e.field.key)).map(e => fieldPanel(t,e));
        if (challenges.length)
            panels.push(challengePicker(t,challenges,entries.find(e=>e.field.key==="one-last-thing")?.field));
        if (spots.length) {
            const label = node("label","Meditation spot","trophy-spot-picker");
            const pick = node("select");
            for (const {area,field} of spots) {
                const queued = drafts.has(draftKey(area,field));
                const state = queued ? "Queued visit" : displayProgress(area,field,field.value);
                pick.add(new Option(field.label + " · " + state,field.key));
            }
            if (spots.some(e => e.field.key === spotKey)) pick.value = spotKey;
            else pick.value = (spots.find(e => e.field.kind === "choice") || spots[0]).field.key;
            spotKey = pick.value;
            pick.onchange = () => {
                spotKey = pick.value; detail(); dialog.querySelector(".trophy-spot-picker select").focus();
            };
            label.append(pick);
            panels.push(label,fieldPanel(t,spots.find(e => e.field.key === spotKey)));
        }
        // A partially supported slot may still contain independent, usable fields.
        // Show the native diagnostic only for the trophy that needs the missing table.
        let section;
        if (clean(t.name) === "positive mental attitude") section = "meditations";
        else if (clean(t.name) === "one last thing") section = "challenges";
        else if ([1,2,3,4,5,6,7,8,9,10,11,12,21,22,23,25,26].includes(t.id)) section = "missions";
        else if (Object.hasOwn(targets,clean(t.name).replaceAll(" ","-")) || clean(t.name) === "you wainker") section = "statistics";
        const diagnostics = slot?.sections.trophies?.fields || [];
        const diagnostic = diagnostics.find(f => f.key === "layout-" + clean(t.name).replaceAll(" ","-"))
            || diagnostics.find(f => f.key === "layout-" + section);
        if (diagnostic) panels.push(node("p",diagnostic.detail,"trophy-layout-note"));
        $("trophy-fields").replaceChildren(...(panels.length ? panels : [node("p",unavailable,"trophy-note")]));
    }
    function render() {
        list(); detail();
        const choices = $("trophy-filter").options;
        for (const [key,label] of [["editable","Editable in slot"],["tracked","With save data"],["queued","Queued edits"]]) {
            const option = Array.from(choices).find(o => o.value === key);
            const rows = [...fieldsByTrophy.values()];
            const total = key === "queued" ? rows.filter(pendingFor).length
                : key === "tracked" ? rows.filter(fields => fields.length > 0).length
                : rows.filter(fields => fields.some(({field}) => field.kind !== "info")).length;
            option.disabled = !slot;
            option.textContent = slot ? label + " (" + total + ")" : label;
        }
        $("trophy-review").hidden = $("trophy-export").hidden = !loaded;
        $("trophy-review").disabled = $("trophy-export").disabled = !drafts.size;
        if ([...drafts.values()].some(d => d.invalid)) $("trophy-export").disabled = true;
        $("trophy-review").textContent = "Review changes (" + drafts.size + ")";
    }
    function open(name, scope, fieldKey) {
        if (busy) return;
        status("");
        spotKey = fieldKey?.startsWith("meditation-") ? fieldKey : undefined;
        challengeKey = fieldKey?.startsWith("challenge-") ? fieldKey : undefined;
        loadChecks();
        configureSlots(scope);
        $("trophy-grade").value = $("trophy-filter").value = $("trophy-search").value = "";
        current = trophies.find(t => t.name === name)?.id ?? 0;
        collectFields();
        render();
        dialog.showModal();
        $("trophy-list").querySelector('[aria-selected="true"]')?.scrollIntoView({block:"nearest"});
        const fieldControl=fieldKey && $("trophy-fields").querySelector('[data-field="'+CSS.escape(fieldKey)+'"] :is(input,select,button):enabled');
        (fieldControl || $("trophy-search")).focus();
    }
    function configureSlots(scope) {
        const availableSlots = loaded?.report.slots || [];
        const picker = $("trophy-slot");
        const activeScope=scope ?? $("scope").value;
        const options=availableSlots.map(s => new Option(slotNames[s.id],s.id));
        if(availableSlots.length>1 && !availableSlots.some(s=>s.id===activeScope)) {
            const placeholder=new Option("Choose a story slot…","");
            placeholder.disabled=true;
            options.unshift(placeholder);
        }
        picker.replaceChildren(...options);
        if(options.some(o=>o.value==="")) picker.value="";
        else if(availableSlots.some(s=>s.id===activeScope)) picker.value=activeScope;
        picker.disabled = availableSlots.length < 2;
    }
    function select(id) {
        if (!visible.some(t => t.id === id)) return;
        const list = $("trophy-list");
        const old = $("trophy-option-" + current);
        old?.setAttribute("aria-selected","false");
        current = id;
        const option = $("trophy-option-" + current);
        option.setAttribute("aria-selected","true");
        list.setAttribute("aria-activedescendant",option.id);
        option.scrollIntoView({block:"nearest"});
        detail(); status("");
        dialog.querySelector(".trophy-detail").scrollTop = 0;
    }
    $("trophy-list").onclick = event => {
        const option = event.target.closest("[data-trophy]");
        if (option) { $("trophy-list").focus({preventScroll:true}); select(Number(option.dataset.trophy)); }
    };
    $("trophy-list").onkeydown = event => {
        const i = visible.findIndex(t => t.id === current);
        const offsets = {ArrowUp: i - 1, ArrowDown: i + 1, Home: 0, End: visible.length - 1};
        if (!(event.key in offsets) || !visible.length) return;
        event.preventDefault();
        select(visible[Math.max(0,Math.min(visible.length - 1,offsets[event.key]))].id);
    };
    $("trophy-slot").onchange = () => { status(""); collectFields(); render(); };
    for (const name of ["grade","filter","search"]) {
        $(`trophy-${name}`).addEventListener(name === "search" ? "input" : "change", () => {
            status(""); render();
            const list = $("trophy-list");
            list.querySelector('[aria-selected="true"]')?.scrollIntoView({block:"nearest"});
            dialog.querySelector(".trophy-detail").scrollTop = 0;
        });
    }
    $("trophy-reset").onclick = () => {
        $("trophy-search").value = $("trophy-grade").value = $("trophy-filter").value = "";
        render();
        $("trophy-search").focus();
        status("");
    };
    $("trophy-check").onchange = setChecklist;
    window.addEventListener("storage", event => {
        if (dialog.open && (!event.key || event.key.startsWith(storagePrefix))) { loadChecks(); refreshChecklist(); }
    });
    $("trophies-start").onclick = () => open();
    $("trophies-open").onclick = () => open(undefined,$("scope").value);
    document.addEventListener("show-trophy-tracker", e => open(e.detail.name,e.detail.slot,e.detail.field));
    $("trophy-done").onclick = () => dialog.close();
    $("trophy-opensave").onclick = async () => {
        dialog.close();
        await openFile();
        const follow = document.querySelector("#profile-dialog[open], #pair-dialog[open]");
        if (follow) await new Promise(resolve => follow.addEventListener("close", resolve, {once:true}));
        if (document.querySelector("dialog[open]")) return;
        configureSlots($("scope").value);
        resume();
        if ($("message").classList.contains("error")) status($("message").textContent, true);
    };
    function resume() {
        if (dialog.open || busy) return;
        collectFields();
        if ($("trophy-filter").value === "queued" && !filterRows().length) $("trophy-filter").value = "";
        render();
        dialog.showModal();
        $("trophy-search").focus({preventScroll:true});
        $("trophy-list").querySelector('[aria-selected="true"]')?.scrollIntoView({block:"nearest"});
    }
    $("trophy-review").onclick = () => {
        dialog.close();
        review("review");
        $("review").addEventListener("close", () => {
            if ($("review").returnValue === "edit-field") return;
            if ($("slot-review").open) $("slot-review").addEventListener("close",resume,{once:true});
            else resume();
        }, {once:true});
    };
    $("trophy-export").onclick = async () => {
        dialog.close();
        await exportFile();
        if ($("slot-review").open) {
            $("slot-review").addEventListener("close",resume,{once:true});
        } else {
            resume();
        }
        status($("message").textContent,$("message").classList.contains("error"));
    };
    dialog.addEventListener("close", () => { if (loaded) refresh(); });
})();
