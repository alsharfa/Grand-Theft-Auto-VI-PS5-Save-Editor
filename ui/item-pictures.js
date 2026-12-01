"use strict";
const ItemPictures = (() => {
    const panels = new Map();
    const identities = new Map();
    let indexed = false;

    function catalogIdentity(item) {
        if (item.domain === "hat-photo-reference" && /^hat:shop:[a-z0-9-]+$/.test(item.pictureKey)) {
            return {key:item.pictureKey,name:item.name};
        }
        const section = item.section || "", id = item.id;
        let kind = item.domain;
        if (section === "Wardrobe · Hats") kind = "hat";
        else if (section.startsWith("Wardrobe · ")) kind = "garment";
        else if (section === "Vehicles" || section === "Vehicle inventory items") kind = "vehicle";
        else if (section === "Weapons" || section === "Weapon kits") kind = "weapon";
        else if (section === "Weapon components") kind = "part";
        else if (section === "Ammunition") kind = "ammo";
        else if (item.domain === "item" || (item.domain === "spec" && (section === "Tools" || section === "Fishing gear"))) kind = "supply";
        else if (item.domain === "outfit") kind = "outfit";
        else kind = "catalog:" + (item.domain || "entry");
        if (/^[0-9a-f]{8}$/.test(id)) {
            const identity = {key:kind + ":" + id, packKey:item.domain + "/" + id, name:item.name};
            // Older builds used different catalogue and save-field keys for these two kinds of kit.
            if (item.domain === "wardrobe" && section === "Wardrobe kits") identity.legacyPhotoKey = "garment:" + id;
            if (item.domain === "component" && section === "Weapon kits") identity.legacyPhotoKey = "part:" + id;
            return identity;
        }
        if (kind === "weapon" && /^weaponspec_[a-z0-9_]+$/i.test(item.internal)) {
            return {key:"weapon:internal:" + item.internal.toLowerCase(), packKey:item.domain + "/internal:" + item.internal.toLowerCase(), name:item.name};
        }
        // A name-only catalog reference can be previewed without guessing which saved item owns a photo.
        const key = "label:" + JSON.stringify([item.domain,section,item.name]);
        // A reference with no ID can have its own artwork. Keep custom photos bound to stable item IDs.
        const packKey = item.internal ? item.domain + "/internal:" + item.internal.toLowerCase() : key;
        return {key,packKey,name:item.name,labelOnly:true};
    }
    function index() {
        if (indexed) return;
        for (const item of ITEM_CATALOG) {
            const identity = catalogIdentity(item);
            if (identity.labelOnly) continue;
            identities.set(identity.key,identity);
            if (identity.legacyPhotoKey) identities.set(identity.legacyPhotoKey,identity);
        }
        indexed = true;
    }
    function lookup(kind, id) {
        index();
        return identities.get(kind + ":" + id) || null;
    }
    function byId(kind, id, name) {
        if (!/^[0-9a-f]{8}$/.test(id)) return null;
        const known = lookup(kind,id);
        if (known) return name && /0x[0-9a-f]{8}$/i.test(known.name) ? {...known,name} : known;
        const domain = {vehicle:"vehicle",hat:"wardrobe",garment:"wardrobe",weapon:"spec",ammo:"ammo",part:"component",supply:"item",outfit:"outfit"}[kind] || kind.replace(/^catalog:/,"");
        return {key:kind + ":" + id,packKey:domain + "/" + id,name:name || "0x" + id.toUpperCase()};
    }
    function fieldIdentity(area, field, value = field?.value) {
        if (!field) return null;
        const key = field.key, chunks = key.split("-");
        const name = field.label.replace(/^Inventory [12] · (?:add )?/i,"");
        if (area === "cars") {
            if (key.startsWith("replace-") && /^model-[a-f0-9]{8}$/.test(value)) return byId("vehicle",value.slice(6),field.options?.find(o=>o.value===value)?.label);
            if (/^(model|record|discovery)-[a-f0-9]{8}$/.test(key)) return byId("vehicle",chunks[1],name);
        }
        if (area === "loadout") {
            if (/^(weapon|copyweapon)-[01]-[a-f0-9]{8}$/.test(key)) return byId("weapon",chunks[2],name);
            if (key.startsWith("component-")) return byId("part",chunks.at(-1),name.split(" · ").at(-1));
        }
        if (area === "weapons") {
            if (/^es9-jason-part-[01]$/.test(key)) return byId("part","fdd8b912","Jason 01 ES9 decoration");
            if (/^knife-[01]$/.test(key)) return byId("weapon","6b992eee",name);
            if (key.startsWith("ammo-")) return byId("ammo",chunks.at(-1),name);
        }
        if (area === "supplies" && /^(stack|tool)-/.test(key)) return byId("supply",chunks.at(-1),name);
        if (area === "secrets" && /^tracked-[a-f0-9]{8}$/.test(key)) {
            return byId("catalog:collectible-progress-key",chunks[1],name);
        }
        if (area === "wardrobe") {
            // Preferred outfit values name per-actor save slots; they are not archive outfit-kit IDs.
            if (key.startsWith("outfit-preferred-")) return null;
            if (key.startsWith("garment-")) return lookup("hat",chunks[2]) || byId("garment",chunks[2],name);
            if (key.startsWith("wear-")) return lookup("hat",value) || byId("garment",value,field.options?.find(o=>o.value===value)?.label);
            if (key.startsWith("outfit-")) return byId("outfit",value,field.options?.find(o=>o.value===value)?.label);
        }
        return null;
    }
    function hasLocal(identity, keys) {
        return !!identity && (keys.has(identity.key) || (!!identity.legacyPhotoKey && keys.has(identity.legacyPhotoKey)));
    }
    async function localPicture(identity) {
        for (const key of [identity.key, identity.legacyPhotoKey]) {
            if (!key) continue;
            const blob = await window.ItemPhotoStore.get(key);
            if (blob) return {blob,key};
        }
        return null;
    }
    function bundled(identity) {
        if (!identity) return null;
        const pack = window.ITEM_PICTURE_PACK;
        const record = pack?.entries?.[identity.packKey] || pack?.entries?.[identity.key];
        if (record) {
            const src = pack.images[record.image];
            if (src) return {src,source:record.source,match:record.match,note:record.note};
        }
        return window.ITEM_PICTURES?.[identity.key] || null;
    }
    function matchNote(picture, identity) {
        if (picture.note) return picture.note;
        if (picture.match === "subject") return "Subject reference";
        if (picture.match === "model") {
            if (identity.key.startsWith("hat:")) return "Hat model · colour may differ";
            if (identity.key.startsWith("vehicle:")) return "Vehicle body model · may omit wheels or trim";
            if (identity.key.startsWith("weapon:")) return "Weapon model · finish may differ";
            return "Base model · variant may differ";
        }
        return "";
    }
    function panel(id) {
        if (panels.has(id)) return panels.get(id);
        const root = document.getElementById(id);
        root.append(document.getElementById("picture-panel-template").content.cloneNode(true));
        const state = {
            root, identity:null, revision:0, objectURL:null,
            title:root.querySelector("strong"), text:root.querySelector("p"), match:root.querySelector(".picture-match"),
            image:root.querySelector("img"), choose:root.querySelector(".picture-choose"),
            remove:root.querySelector(".picture-remove"), zoom:root.querySelector(".picture-media"),
            browse:root.querySelector(".picture-browse")
        };
        panels.set(id,state);
        state.zoom.onclick = () => {
            if (!state.identity || state.image.hidden) return;
            const detail = document.getElementById("picture-detail");
            const large = document.getElementById("picture-detail-image");
            document.getElementById("picture-detail-name").textContent = state.identity.name;
            document.getElementById("picture-detail-source").textContent = state.match.hidden
                ? state.text.textContent : state.match.textContent + " · " + state.text.textContent;
            large.src = state.image.src;
            large.alt = state.identity.name;
            document.getElementById("picture-detail-close").onclick = () => detail.close();
            detail.onclose = () => large.removeAttribute("src");
            detail.showModal();
        };
        state.browse.onclick = () => {
            if (id === "add-picture") document.getElementById("add-items").close();
            document.dispatchEvent(new Event("browse-hat-photos"));
        };
        state.choose.onclick = () => {
            const selected = state.identity;
            if (!selected) return;
            // Capture the intended item before opening the native file chooser.
            const picker = document.createElement("input");
            picker.type = "file";
            picker.accept = "image/png,image/jpeg,image/webp";
            picker.onchange = async () => {
                const file = picker.files?.[0];
                if (!file) return;
                try {
                    await window.ItemPhotoStore.put(selected.key,file);
                    refreshKey(selected);
                } catch (error) {
                    if (state.identity?.key === selected.key) state.text.textContent = "Could not save this picture. " + String(error.message || error);
                }
            };
            picker.click();
        };
        state.remove.onclick = async () => {
            const selected = state.identity;
            const key = state.customKey;
            if (!selected || !key) return;
            try {
                // Remove only the displayed file when both legacy locations hold a picture.
                await window.ItemPhotoStore.remove(key);
                refreshKey(selected);
            } catch (error) {
                if (state.identity?.key === selected.key) state.text.textContent = "Could not remove this picture. " + String(error.message || error);
            }
        };
        return state;
    }
    function refreshKey(selected) {
        const key = selected.key;
        document.dispatchEvent(new CustomEvent("item-picture-changed",{detail:selected}));
        for (const [id,state] of panels) {
            if (key === state.identity?.key) show(id,state.identity,true);
        }
    }
    function setImage(state, identity, src, caption, revision) {
        state.image.alt = identity.name;
        state.image.onerror = () => {
            if (state.revision !== revision) return;
            state.image.hidden = true;
            state.zoom.hidden = true;
            state.text.textContent = "This picture could not be displayed.";
        };
        state.image.onload = () => {
            if (state.revision === revision) {
                state.image.hidden = false;
                state.zoom.hidden = false;
            }
        };
        state.image.src = src;
        state.text.textContent = caption;
    }
    async function show(id, identity, force = false) {
        const state = panel(id), present = !!identity;
        if (!force && state.ready && state.identity?.key === identity?.key &&
            state.identity?.packKey === identity?.packKey && state.identity?.name === identity?.name) return;
        state.ready = true;
        state.identity = identity || null;
        state.customKey = null;
        const revision = ++state.revision;
        state.image.onload = null;
        state.image.onerror = null;
        state.image.hidden = true;
        state.zoom.hidden = true;
        state.image.removeAttribute("src");
        if (state.objectURL) {
            URL.revokeObjectURL(state.objectURL);
            state.objectURL = null;
        }
        state.root.hidden = !present && id === "workspace-picture" && !state.root.classList.contains("inventory-picture");
        state.root.dataset.itemKey = identity?.key || "";
        state.choose.hidden = !present || !!identity?.labelOnly;
        state.choose.textContent = "Add picture…";
        state.remove.hidden = true;
        state.browse.hidden = !(identity?.key.startsWith("hat:") && !identity.key.startsWith("hat:shop:") && window.HAT_PHOTO_REFERENCES?.length);
        state.match.hidden = true;
        state.title.textContent = identity?.name || "Item picture";
        state.text.textContent = present ? "No picture for this item." : "Highlight an item to see its preview.";
        if (!present) return;

        const picture = bundled(identity);
        if (picture) {
            const note = matchNote(picture,identity);
            state.match.textContent = note;
            state.match.hidden = !note;
            setImage(state,identity,picture.src,picture.source,revision);
        }
        if (identity.labelOnly) return;
        try {
            const local = await localPicture(identity);
            if (revision !== state.revision || !local) return;
            state.customKey = local.key;
            state.objectURL = URL.createObjectURL(local.blob);
            state.choose.textContent = "Replace picture…";
            state.remove.hidden = false;
            state.match.hidden = true;
            setImage(state,identity,state.objectURL,"Your picture",revision);
        } catch (error) {
            if (revision === state.revision && !picture) state.text.textContent = "Could not read your local pictures. " + String(error.message || error);
        }
    }
    function bind(el, id, identity) {
        const highlight = () => show(id,identity);
        // Scrolling a focused row into view can move another row under a still mouse.
        // Update on actual pointer movement so keyboard focus keeps its preview.
        el.addEventListener("pointermove",highlight);
        el.addEventListener("focusin",highlight);
        el.addEventListener("click",highlight);
    }
    // Keep native Enter/Space on summaries and native keys on row controls.
    function navigate(listId, selector) {
        const list = document.getElementById(listId);
        if (!list) return;
        list.addEventListener("keydown",event=>{
            if (!event.target.matches(selector) || !["ArrowUp","ArrowDown","Home","End"].includes(event.key)) return;
            const rows = Array.from(list.querySelectorAll(selector));
            const pos = rows.indexOf(event.target);
            const last = rows.length - 1;
            const index = event.key === "Home" ? 0 : event.key === "End" ? last
                : Math.max(0,Math.min(last,pos+(event.key==="ArrowDown" ? 1 : -1)));
            event.preventDefault();
            rows[index].focus();
        });
    }
    if (typeof document !== "undefined") {
        navigate("catalog-results","summary");
        navigate("add-list",".add-row[tabindex]");
    }
    return {catalogIdentity, fieldIdentity, lookup, byId, bundled, hasLocal, localPicture, matchNote, show, bind};
})();
