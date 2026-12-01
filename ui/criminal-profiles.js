/* The main workspace supplies the document identity for reviewed profile exports. */
;(() => {
    "use strict";
    const el = id => document.getElementById("cp-" + id);
    const launch = document.getElementById("criminal-profiles-open");
    const dialog = document.getElementById("criminal-profiles-dialog");
    const people = ["Jason", "Lucia"];
    const inputFor = name => el(name.toLowerCase());
    const drafts = new Map();
    let source = null, file = null, opened = null, scores = null;
    let prepared = null, working = false, finished = false;
    const codec = () => window.CriminalProfile;
    const conflict = () => Boolean(window.hasPendingVehicleExportConflict?.());
    const current = () => source && loaded === source.doc;
    const slotLabel = id => slotNames[id] || id;

    function status(text, error = false) {
        el("status").textContent = text;
        el("status").classList.toggle("error", error);
    }

    function resetReview() {
        prepared = null;
        el("review").textContent = "";
        el("review").hidden = true;
    }

    function clearScores() {
        opened = null;
        scores = null;
        resetReview();
        el("values").hidden = true;
        for (const name of people) {
            inputFor(name).value = "";
            inputFor(name).removeAttribute("aria-invalid");
        }
    }

    function changed() {
        if (working || finished || !scores) return;
        resetReview();
        const slot = el("slot").value, entries = {};
        for (const name of people) {
            const input = inputFor(name), value = input.valueAsNumber;
            if (Number.isFinite(scores[name]) && value !== scores[name]) {
                entries[name] = {text:input.value, value, original:scores[name]};
            }
        }
        if (Object.keys(entries).length) drafts.set(slot, entries);
        else drafts.delete(slot);
        status("");
        refresh();
    }

    function validationMessage() {
        for (const [slot, entries] of drafts) {
            for (const [name, draft] of Object.entries(entries)) {
                const issue = codec().scoreIssue(draft.value);
                if (issue) return slotLabel(slot) + " · " + name + ". " + issue;
            }
        }
        return "";
    }

    function refresh() {
        const issue = validationMessage(), locked = working || finished, blocked = conflict();
        let changes = 0;
        for (const entries of drafts.values()) changes += Object.keys(entries).length;
        window.SaveCloseGuard?.syncTool("criminal-profiles", changes, working);
        const slot = el("slot"), entries = drafts.get(slot.value) || {};
        dialog.setAttribute("aria-busy", String(working));
        slot.disabled = locked || slot.options.length < 2;
        for (const option of slot.options) {
            option.textContent = slotLabel(option.value) + (drafts.has(option.value) ? " · edited" : "");
        }
        const needsZip = Boolean(source && requiresWorkspaceZip(source.doc));
        el("choose").hidden = needsZip;
        el("choose").disabled = locked || needsZip;
        el("close").disabled = working;
        el("close").textContent = finished ? "Close" : drafts.size ? "Discard changes" : "Cancel";
        for (const name of people) {
            const input = inputFor(name);
            input.disabled = locked || blocked || !Number.isFinite(scores?.[name]);
            input.setAttribute("aria-invalid", String(Boolean(entries[name] && codec().scoreIssue(entries[name].value))));
        }
        const target = el("target");
        for (const option of target.options) {
            const names = option.value === "both" ? people : [option.value];
            option.disabled = !names.every(name => Number.isFinite(scores?.[name]));
        }
        if (scores && target.selectedOptions[0]?.disabled) {
            target.value = people.find(name => Number.isFinite(scores[name])) || "";
        }
        target.disabled = locked || blocked || !scores;
        el("professional").disabled = locked || blocked || !scores || !target.value;
        el("prepare").hidden = finished || Boolean(prepared);
        el("prepare").disabled = locked || !opened || Boolean(issue) || !drafts.size || blocked;
        el("save").hidden = finished || !prepared;
        el("save").disabled = locked || blocked;
        if (scores && !locked) {
            if (issue) status(issue, true);
            else if (blocked) status("You can view these scores. Save or clear pending edits in the main editor and Characters to change them.");
        }
    }

    function showScores(verified) {
        const next = codec().inspect(verified.story);
        if (!people.some(name => Number.isFinite(next[name]))) throw Error("No supported character temperament scores were found in this slot.");
        opened = verified;
        scores = next;
        const entries = drafts.get(el("slot").value) || {};
        for (const name of people) {
            const value = scores[name], input = inputFor(name);
            input.min = String(codec().min);
            input.max = String(codec().max);
            input.value = entries[name]?.text ?? (Number.isFinite(value) ? String(value) : "");
            el(name.toLowerCase() + "-current").textContent = Number.isFinite(value) ? "Saved " + value : "Unavailable in this slot";
        }
        el("hint").textContent = el("slot").options.length > 1
            ? "Changes from all edited slots will be reviewed and saved in one copy."
            : "Choose a preset or enter a score, then review your changes.";
        el("range").textContent = "Manual score range " + codec().min + " to +" + codec().max + ". Professional uses 0.";
        el("values").hidden = false;
    }

    async function readFile() {
        if (working || finished || !source || requiresWorkspaceZip(source.doc)) return;
        clearScores();
        if (!file) { refresh(); return; }
        working = true;
        refresh();
        status("Verifying the file and reading this slot…");
        try {
            if (!current()) throw Error("The active workspace changed. Reopen Criminal profiles.");
            const verified = await window.VehicleFiles.open(file, el("slot").value, source);
            if (!current()) throw Error("The active workspace changed. Reopen Criminal profiles.");
            showScores(verified);
            status("");
        } catch (e) {
            clearScores();
            el("hint").textContent = "Choose the same decoded story file or ZIP that you opened in the editor.";
            status(e.message || String(e), true);
        } finally { working = false; refresh(); }
    }

    function open() {
        if (dialog.open || busy || !loaded?.report?.slots?.length) return;
        const doc = loaded;
        source = {doc, fingerprint:doc.report.fingerprint, sourceFiles:doc.files, feature:"profiles"};
        const needsZip = requiresWorkspaceZip(doc);
        file = needsZip ? null : window.VehicleFiles.sourceFor?.(source.fingerprint) || null;
        finished = false;
        drafts.clear();
        el("file").value = "";
        el("target").value = "Jason";
        clearScores(); status("");
        el("source").textContent = doc.name;
        const options = doc.report.slots.map(slot => new Option(slotLabel(slot.id), slot.id));
        const selected = document.getElementById("scope").value;
        el("slot").replaceChildren(...options);
        if (options.some(option => option.value === selected)) el("slot").value = selected;
        el("hint").textContent = needsZip
            ? "Save a workspace copy from the main editor, then open Criminal profiles in that ZIP. This includes all selected files."
            : "Choose the same decoded story file or ZIP that you opened in the editor.";
        el("guide").open = false;
        refresh(); dialog.showModal();
        if (file) readFile();
        else (needsZip ? el("close") : el("choose")).focus();
    }

    async function review() {
        if (working || finished || !opened || validationMessage() || !drafts.size || conflict()) return;
        resetReview(); working = true; refresh(); status("Preparing and verifying the edited copy…");
        try {
            if (!current()) throw Error("The active workspace changed. Reopen Criminal profiles.");
            const lines = [];
            prepared = await opened.editSlots([...drafts.keys()], (slot, story) => {
                const original = codec().inspect(story), changes = {};
                for (const [name, draft] of Object.entries(drafts.get(slot))) {
                    if (original[name] !== draft.original) throw Error(slotLabel(slot) + " · the saved " + name + " score changed.");
                    changes[name] = draft.value;
                }
                let edited;
                try { edited = codec().edit(story, changes); }
                catch (e) { throw Error(slotLabel(slot) + " · " + (e.message || String(e))); }
                const after = codec().inspect(edited);
                for (const name of people) {
                    if (after[name] !== (changes[name] ?? original[name])) throw Error(slotLabel(slot) + " · " + name + " failed read-back verification.");
                }
                const items = Object.keys(changes).map(name => name + " " + original[name] + " → " + after[name] + (after[name] === 0 ? " (Professional)" : ""));
                lines.push(slotLabel(slot) + " · " + items.join(" · "));
                return edited;
            });
            if (!current()) throw Error("The active workspace changed. Reopen Criminal profiles.");
            el("review").textContent = lines.join("\n");
            el("review").hidden = false;
            status("The edited copy is ready.");
        } catch (e) { resetReview(); status(e.message || String(e), true); }
        finally { working = false; refresh(); if (prepared) el("save").focus(); }
    }

    async function save() {
        if (working || finished || !prepared || conflict()) return;
        working = true; refresh();
        try {
            if (!current()) throw Error("The active workspace changed. Reopen Criminal profiles.");
            const outcome = await window.VehicleFiles.save(prepared, opened);
            if (outcome.mode === "cancelled") status("Save canceled. You can choose a destination again.");
            else {
                finished = true;
                drafts.clear();
                const lead = outcome.mode === "saved" ? "Saved and verified " : "Download requested for ";
                status(lead + outcome.name + ". Open that copy to continue editing.");
            }
        } catch (e) { status(e.message || String(e), true); }
        finally { working = false; refresh(); if (finished) el("close").focus(); }
    }

    function close() {
        if (working) return;
        dialog.close(); file = null; source = null; drafts.clear(); clearScores();
        window.SaveCloseGuard?.syncTool("criminal-profiles", 0, false);
        launch.focus();
    }
    launch.onclick = open;
    el("choose").onclick = () => { el("file").value = ""; el("file").click(); };
    el("file").onchange = () => {
        if (working || finished || !el("file").files.length) return;
        file = el("file").files[0];
        readFile();
    };
    el("slot").onchange = readFile;
    for (const name of people) inputFor(name).oninput = changed;
    el("professional").onclick = () => {
        if (working || finished || !scores) return;
        const target = el("target").value, names = target === "both" ? people : [target];
        if (!names.every(name => Number.isFinite(scores[name]))) return;
        for (const name of names) inputFor(name).value = "0";
        changed();
    };
    el("prepare").onclick = review;
    el("save").onclick = save;
    el("close").onclick = close;
    dialog.addEventListener("cancel", event => {
        event.preventDefault();
        if (drafts.size && !finished) status("Choose Discard changes to close without saving.");
        else close();
    });
})();
