/* Check every registration against the open document before offering removal. */
(() => {
    "use strict";
    let state = null, active = null;

    function stateFor(doc) {
        if (state?.doc !== doc) state = {doc, file:null, attempted:null, checking:false, slots:new Map(), revision:0};
        return state;
    }
    function updated(s) {
        s.revision++;
        if (s.doc === loaded) updateStoredVehicles();
    }
    async function check(doc, file) {
        if (!doc || loaded !== doc || !file || requiresWorkspaceZip(doc)) return;
        const s = stateFor(doc);
        if (s.checking) return;
        s.attempted = file;
        s.checking = true;
        s.slots.clear();
        s.file = null;
        updated(s);
        try {
            for (const slot of doc.report.slots) {
                if (s !== state || loaded !== doc) return;
                try {
                    const source = await window.VehicleFiles.open(file, slot.id, {
                        fingerprint:doc.report.fingerprint, sourceFiles:doc.files
                    });
                    if (s !== state || loaded !== doc) return;
                    const rows = window.VehicleRemoval.inspect(source.story);
                    s.file = file;
                    s.slots.set(slot.id, {rows});
                } catch (error) {
                    s.slots.set(slot.id, {error:error.message || String(error)});
                }
            }
        } finally {
            s.checking = false;
            updated(s);
        }
    }
    function inspection(doc) {
        const s = stateFor(doc);
        if (requiresWorkspaceZip(doc)) return s;
        const file = window.VehicleFiles.sourceFor?.(doc.report.fingerprint);
        if (file && s.attempted !== file && !s.checking) {
            // The caller is rendering the garage. Start inspection after that render.
            s.attempted = file;
            queueMicrotask(() => { if (s === state && loaded === doc) check(doc, file); });
        }
        return s;
    }

    function open(context) {
        const {doc, name, slotId, link, model} = context;
        const file = state?.file;
        if (active || state?.doc !== doc || loaded !== doc || !file || requiresWorkspaceZip(doc) ||
                window.hasPendingVehicleExportConflict?.()) return;
        const checked = state.slots.get(slotId)?.rows?.find(row => row.link === link && row.model === model);
        if (!checked?.canRemove) return;

        const dialog = document.createElement("dialog");
        dialog.id = "vehicle-remove-dialog";
        dialog.setAttribute("aria-labelledby", "vehicle-remove-heading");
        dialog.innerHTML = '<div class="dialog-body"><h2 id="vehicle-remove-heading"></h2><p class="detail"></p>' +
            '<p class="vehicle-remove-summary"></p><p role="status" aria-live="polite"></p><div class="dialog-buttons">' +
            '<button type="button">Cancel</button><button class="primary" type="button" disabled>Save copy without this car…</button></div></div>';
        const [cancel, save] = dialog.querySelectorAll("button");
        const [source, summary, status] = dialog.querySelectorAll("p");
        const opener = document.activeElement;
        dialog.querySelector("h2").textContent = "Remove " + name;
        source.textContent = doc.name + " · " + (slotNames[slotId] || slotId) + " · Registration 0x" + link.toUpperCase();
        summary.textContent = "The edited copy will omit this vehicle body and its registration.";
        status.textContent = "Checking this registration and preparing the copy…";
        active = {dialog, doc};
        let prepared = null, opened = null, saving = false;
        function close() {
            if (saving) return;
            dialog.close();
            dispose();
        }
        function fail(error) {
            status.textContent = error.message || String(error);
            status.classList.add("error");
        }
        function dispose() {
            if (active?.dialog !== dialog) return;
            active = null;
            dialog.remove();
            if (opener?.isConnected) opener.focus();
        }
        dialog.addEventListener("close", dispose, {once:true});
        dialog.addEventListener("cancel", event => { event.preventDefault(); close(); });
        cancel.onclick = close;
        save.onclick = async () => {
            if (saving || !prepared || !opened || !dialog.open) return;
            if (loaded !== doc || window.hasPendingVehicleExportConflict?.()) {
                fail(Error("Reopen Saved vehicles in the current workspace after finishing pending edits."));
                return;
            }
            saving = true; save.disabled = true; cancel.disabled = true;
            window.SaveCloseGuard?.syncTool("vehicle-removal", 0, true);
            try {
                const outcome = await window.VehicleFiles.save(prepared, opened);
                if (outcome.mode === "cancelled") status.textContent = "Save canceled. You can choose a destination again.";
                else {
                    save.hidden = true; cancel.textContent = "Close";
                    const lead = outcome.mode === "saved" ? "Saved and verified " : "Download requested for ";
                    status.textContent = lead + outcome.name + ". Open that copy to continue editing it.";
                }
            } catch (error) { fail(error); }
            finally {
                saving = false;
                window.SaveCloseGuard?.syncTool("vehicle-removal", 0, false);
                save.disabled = false; cancel.disabled = false;
                if (save.hidden) cancel.focus();
            }
        };
        document.body.append(dialog);
        dialog.showModal(); cancel.focus();
        (async () => {
            try {
                opened = await window.VehicleFiles.open(file, slotId, {fingerprint:doc.report.fingerprint, sourceFiles:doc.files});
                if (!dialog.open || loaded !== doc) return;
                // The writer independently verifies that this exact link is still eligible.
                prepared = await opened.pack(window.VehicleRemoval.remove(opened.story, link));
                if (!dialog.open || loaded !== doc) return;
                status.textContent = "The edited copy is ready.";
                save.disabled = false; save.focus();
            } catch (error) { if (dialog.open) fail(error); }
        })();
    }

    window.VehicleRemovalFlow = {check, inspection, open};
    document.addEventListener("editor-save-loaded", () => {
        if (state && state.doc !== loaded) state = null;
        if (active && active.doc !== loaded && active.dialog.open) active.dialog.close();
    });
    document.addEventListener("vehicle-source-ready", event => {
        if (loaded && event.detail?.fingerprint === loaded.report.fingerprint) updateStoredVehicles();
    });
})();
