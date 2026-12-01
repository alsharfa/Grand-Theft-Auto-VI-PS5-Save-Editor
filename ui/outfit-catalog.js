"use strict";

const OutfitCatalog = (() => {
    const garments = new Map(ITEM_CATALOG.filter(item => item.domain === "wardrobe").map(item => [item.id, item]));
    const outfits = new Map(ITEM_CATALOG.filter(item => item.domain === "outfit").map(item => [item.id, item]));
    const kits = new WeakMap();
    const panels = new WeakMap();
    let slot, wardrobes = [], currentReport;
    const chosenOwners = new Map();

    function members(item) {
        if (kits.has(item)) return kits.get(item);
        const pieces = new Set();
        const visiting = new Set([item.id]);
        function include(id) {
            const nested = outfits.get(id);
            if (!nested?.members?.length || visiting.has(id)) {
                // Keep unresolved references visible as unavailable pieces.
                pieces.add(id);
                return;
            }
            visiting.add(id);
            for (const child of nested.members) include(child);
            visiting.delete(id);
        }
        for (const id of item.members || []) include(id);
        const result = [...pieces];
        kits.set(item, result);
        return result;
    }
    function setSlot(selected) {
        if (currentReport !== loaded?.report) {
            currentReport = loaded?.report;
            chosenOwners.clear();
        }
        slot = selected;
        wardrobes = (slot?.inventories || []).map(inv => ({
            owned: new Set(inv.wardrobe_kits || []),
            grants: new Map()
        }));
        for (const field of slot?.sections.wardrobe?.fields || []) {
            const match = /^garment-([01])-([0-9a-f]{8})$/.exec(field.key);
            if (match && field.kind === "choice" && field.value === "absent" && field.options?.some(option => option.value === "owned"))
                wardrobes[Number(match[1])]?.grants.set(match[2], field);
        }
    }
    function searchText(item) {
        const ids = new Set([...(item.members || []), ...members(item)]);
        return [...ids].map(id => ["0x" + id, garments.get(id)?.name, garments.get(id)?.internal].filter(Boolean).join(" ")).join(" ");
    }
    function pieceState(id, wardrobe) {
        if (!wardrobe) return "offline";
        if (wardrobe.owned.has(id)) return "owned";
        const field = wardrobe.grants.get(id);
        if (!field) return "unavailable";
        const draft = drafts.get(JSON.stringify([slot.id, "wardrobe", field.key]));
        if (draft) return !draft.invalid && draft.value === "owned" ? "queued" : "unavailable";
        return "addable";
    }
    function counts(item, wardrobe) {
        const result = {owned:0, addable:0, queued:0, unavailable:0};
        for (const id of members(item)) result[pieceState(id,wardrobe)]++;
        return result;
    }
    // Check all the members against the same owner. Pieces from two wardrobes cannot complete one outfit.
    function canFinish(item) {
        return wardrobes.some(wardrobe => {
            const c = counts(item, wardrobe);
            return c.unavailable === 0 && c.addable + c.queued > 0;
        });
    }
    function hasEdit(item) {
        return wardrobes.some(wardrobe => members(item).some(id => wardrobe.grants.has(id)));
    }
    function isOwned(item) {
        const ids = members(item);
        return ids.length > 0 && wardrobes.some(wardrobe => ids.every(id => wardrobe.owned.has(id)));
    }
    function ownerFor(item) {
        const results = wardrobes.map(wardrobe => counts(item, wardrobe));
        // A complete or completable wardrobe takes priority over a partial match.
        return results.reduce((best, c, i) => {
            const previous = results[best];
            if (c.unavailable !== previous.unavailable) return c.unavailable < previous.unavailable ? i : best;
            if (Boolean(c.addable) !== Boolean(previous.addable)) return c.addable ? i : best;
            return c.owned + c.queued > previous.owned + previous.queued ? i : best;
        }, 0);
    }
    function element(tag, value, cls) {
        const el = document.createElement(tag);
        if (value != null) el.textContent = value;
        if (cls) el.className = cls;
        return el;
    }
    function preview(item, afterQueue, onReview) {
        const panel = element("section", null, "outfit-preview");
        panel.dataset.outfit = item.id;
        const title = element("h4", "Outfit pieces");
        const ids = members(item);
        panel.append(title);
        if (item.members?.some(id => outfits.has(id)))
            panel.append(element("p", ids.length + " distinct pieces across this outfit and its nested kits.", "detail"));
        if (!ids.length) {
            panel.append(element("p", "The archive lists no member kits for this outfit."));
            return panel;
        }

        const selector = element("select", null, "outfit-owner");
        if (wardrobes.length) {
            const label = element("label", "Wardrobe ");
            for (const [index] of wardrobes.entries()) selector.add(new Option("Inventory " + (index + 1), String(index)));
            const chosen = chosenOwners.get(item.id);
            if (chosen !== undefined && chosen >= wardrobes.length) {
                selector.add(new Option("Choose a wardrobe…",""),0);
                selector.value = "";
            } else selector.value = String(chosen ?? ownerFor(item));
            label.append(selector);
            panel.append(label);
        }

        const summary = element("p", null, "outfit-summary");
        const list = element("ul", null, "outfit-pieces");
        const queue = element("button", null, "outfit-queue");
        const review = element("button", "Review changes", "outfit-review");
        queue.type = review.type = "button";
        queue.title = "Save an edited copy to add the queued pieces as unequipped garments.";
        const actions = element("div", null, "outfit-actions");
        actions.append(queue, review);
        const status = element("p", null, "outfit-status");
        status.setAttribute("role", "status");
        panel.append(summary, actions, status, list);
        const labels = {owned:"Owned", addable:"Can add", queued:"Queued", unavailable:"Unavailable"};
        const draw = () => {
            const wardrobe = selector.value === "" ? null : wardrobes[Number(selector.value)];
            const c = wardrobe ? counts(item, wardrobe) : null;
            list.replaceChildren(...ids.map(id => {
                const entry = garments.get(id);
                const row = element("li");
                const state = pieceState(id, wardrobe);
                row.dataset.kit = id;
                row.dataset.state = state;
                const name = entry && !entry.hashOnly ? entry.name : entry?.section || "Unidentified kit";
                const identity = element("span", name);
                identity.append(element("code", "0x" + id.toUpperCase()));
                row.append(identity);
                if (state === "addable" && c.addable > 1) {
                    const button = element("button","Add piece","outfit-add-piece");
                    button.type = "button";
                    button.setAttribute("aria-label","Add " + name + " to Inventory " + (Number(selector.value)+1));
                    button.onclick = () => queueMembers([id]);
                    row.append(button);
                } else if (wardrobe) row.append(element("small", labels[state]));
                return row;
            }));
            actions.hidden = !wardrobe;
            if (!wardrobe) {
                summary.textContent = wardrobes.length ? "The previously selected inventory is unavailable in this slot. Choose a wardrobe." :
                    ids.length + (ids.length === 1 ? " piece." : " pieces.") + (slot ? " This slot has no readable wardrobe." : " Open a story save to check your wardrobe.");
                return;
            }
            summary.textContent = slotNames[slot.id] + " · " + c.owned + " owned · " + c.addable + " can add · " + c.queued + " queued · " + c.unavailable + " unavailable";
            queue.textContent = c.addable ? (c.unavailable ? "Add " + c.addable + " available " + (c.addable === 1 ? "piece" : "pieces") + " to my save" : "Add to my save") :
                c.queued ? "No more pieces to queue" : c.owned === ids.length ? "All pieces owned" : "No pieces to add";
            queue.disabled = !c.addable || busy;
            review.hidden = !c.queued;
        };
        selector.onchange = () => {
            if (selector.value !== "") chosenOwners.set(item.id,Number(selector.value));
            status.textContent = "";
            draw();
        };
        function queueMembers(requested) {
            const owner = Number(selector.value), wardrobe = wardrobes[owner];
            if (!panel.isConnected || selector.value === "" || !wardrobe || busy) return;
            const fields = requested.filter(id => pieceState(id, wardrobe) === "addable").map(id => wardrobe.grants.get(id));
            if (!fields.length) { draw(); return; }
            if (drafts.size + fields.length > 2048) {
                status.textContent = "This outfit would exceed 2,048 pending fields. Save or remove some changes first.";
                return;
            }
            for (const field of fields) {
                const key = JSON.stringify([slot.id, "wardrobe", field.key]);
                drafts.set(key, {scope:slot.id, category:"wardrobe", key:field.key, value:"owned", label:field.label,
                    old:pretty(field,field.value,"wardrobe"), display:pretty(field,"owned","wardrobe"), invalid:false});
            }
            afterQueue();
            status.textContent = "Queued " + fields.length + (fields.length === 1 ? " piece" : " pieces") + " for Inventory " + (owner + 1) + " · " + slotNames[slot.id] + ".";
            review.focus({preventScroll:true});
        }
        queue.onclick = () => queueMembers(ids);
        review.onclick = onReview;
        panels.set(panel, draw);
        draw();
        return panel;
    }
    function refreshOpen() {
        for (const panel of document.querySelectorAll(".outfit-preview")) panels.get(panel)?.();
    }
    return {setSlot, searchText, hasEdit, isOwned, canFinish, preview, refreshOpen};
})();
