"use strict";
(() => {
    const supplies = [
        {suffix:"d140c7b7-eb2f2d22", name:"Coffee", storage:"Safehouse"},
        {suffix:"d140c7b7-2beda44a", name:"Fuel Tank Protein Bar", storage:"Safehouse"},
        {suffix:"dfb35a06-11b52f05", name:"Adrenaline", storage:"Pocket"}
    ];
    const dialog = $("recovery-dialog"), target = $("recovery-target"), minimum = $("recovery-min");
    const queue = $("recovery-queue"), status = $("recovery-status");
    let groups = [], rows = [];

    function targets() {
        const result = [];
        for (const slot of slots()) {
            const fields = new Map((slot.sections.supplies?.fields || []).map(f => [f.key, f]));
            const forSlot = [];
            for (const owner of [0, 1]) {
                const items = supplies.map(item => ({...item, field:fields.get(`stack-${owner}-${item.suffix}`)}));
                if (items.some(item => item.field)) {
                    forSlot.push({slot, owner, name:slotNames[slot.id] + " · Inventory " + (owner + 1), items});
                }
            }
            result.push(...(forSlot.length ? forSlot : [{slot, name:slotNames[slot.id] + " · No supported inventory", items:supplies}]));
        }
        return result;
    }
    function buildRows() {
        const group = target.value === "" ? null : groups[Number(target.value)];
        rows = [];
        $("recovery-rows").replaceChildren();
        for (const item of group?.items || []) {
            const tr = document.createElement("tr");
            const head = document.createElement("th");
            head.scope = "row";
            const label = document.createElement("label"), box = document.createElement("input");
            box.type = "checkbox";
            const title = document.createElement("span"), note = document.createElement("small");
            title.textContent = item.name;
            title.append(note);
            label.append(box, title);
            head.append(label);
            tr.append(head);
            const saved = tr.insertCell(), pending = tr.insertCell(), proposed = tr.insertCell();
            saved.textContent = item.field?.value ?? "—";
            const row = {slot:group.slot, item, box, note, pending, proposed, selected:true};
            box.addEventListener("change", () => { row.selected = box.checked; update(); });
            rows.push(row);
            $("recovery-rows").append(tr);
        }
        update();
    }
    function update() {
        const raw = minimum.value, amount = Number(raw);
        const valid = /^\d+$/.test(raw) && amount >= 1 && amount <= 99;
        minimum.setAttribute("aria-invalid", String(!valid));
        const planned = [];
        for (const row of rows) {
            const {slot, item, box, note, pending, proposed} = row;
            const field = item.field;
            const draft = field && drafts.get(address(slot, field));
            const saved = Number(field?.value);
            const higher = valid && amount > saved;
            const withinRange = field?.kind === "number" && amount >= field.min && amount <= field.max;
            const canChange = !draft && higher && withinRange;
            box.disabled = !canChange;
            box.checked = canChange && row.selected;
            pending.textContent = draft?.value ?? "—";
            proposed.textContent = draft?.invalid ? "—" : (draft?.value ?? (box.checked ? raw : field?.value) ?? "—");
            let detail = item.storage;
            if (!field) detail += " · Unavailable";
            else if (draft) detail += draft.invalid ? " · Fix queued value in Review" : " · Keeping queued value";
            else if (field.kind !== "number") detail += " · Read only";
            else if (valid && !higher) detail += " · Already stocked";
            else if (valid && !withinRange) detail += " · Allowed " + field.min + "–" + field.max;
            note.textContent = detail;
            if (box.checked) planned.push({slot, field});
        }
        const overLimit = drafts.size + planned.length > 2048;
        queue.disabled = !planned.length || overLimit || busy;
        queue.textContent = planned.length ? "Queue " + planned.length + (planned.length === 1 ? " change" : " changes") : "Queue changes";
        status.classList.toggle("error", !valid || overLimit);
        if (target.value === "") status.textContent = "Choose the story slot and inventory to stock.";
        else if (!valid) status.textContent = "Enter a whole number from 1 to 99.";
        else if (overLimit) status.textContent = "This selection would exceed 2,048 pending fields. Save or remove other changes first.";
        else if (!rows.some(r => r.item.field?.kind === "number")) status.textContent = "This inventory has no editable recovery supplies.";
        else if (!planned.length) status.textContent = "No stock increase selected for this inventory.";
        else status.textContent = "Selected stacks will be raised to at least " + amount + ".";
        return planned;
    }

    $("recovery-open").onclick = () => {
        if (!loaded || busy || page !== "supplies") return;
        groups = targets();
        target.replaceChildren(...groups.map((g, index) => new Option(g.name, String(index))));
        const selected=slots();
        const owner=$("entry").value.match(/^(?:stack|tool)-([01])-/)?.[1];
        const index=groups.findIndex(group=>selected.length===1 && group.slot.id===selected[0].id && group.owner===Number(owner));
        if(index>=0) target.value=String(index);
        else if(groups.length>1) {
            const prompt=new Option("Choose a slot and inventory…","");
            prompt.disabled=true;
            target.prepend(prompt);
            target.value="";
        }
        minimum.value = "5";
        buildRows();
        dialog.showModal();
        target.focus();
    };
    target.addEventListener("change", buildRows);
    minimum.addEventListener("input", update);
    $("recovery-cancel").onclick = () => dialog.close();
    queue.onclick = () => {
        if (!dialog.open || busy || page !== "supplies") return;
        const planned = update();
        if (queue.disabled) return;
        for (const pair of planned) record(String(Number(minimum.value)), [pair]);
        const count = planned.length, name = groups[Number(target.value)].name;
        dialog.close();
        render();
        message("Queued " + count + (count === 1 ? " recovery supply change" : " recovery supply changes") + " for " + name + ". Use Save edited copy to export.", "success");
    };
})();
