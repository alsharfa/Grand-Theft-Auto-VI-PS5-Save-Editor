"use strict";
let inventoryMode = "gear";
let componentWeapon = "";

function inventoryNode(tag, text, cls) {
    const element = document.createElement(tag);
    if (text !== undefined) element.textContent = text;
    if (cls) element.className = cls;
    return element;
}

function chooseWeaponField(slot, key) {
    $("scope").value = slot.id;
    remembered.set(slot.id + ":weapons", key);
    $("tabs").querySelector('[data-page="weapons"]').click();
    $("amount")?.focus();
}

function inventoryAction(text, title, action) {
    const button = inventoryNode("button", text, "inventory-link");
    button.type = "button";
    button.disabled = busy;
    button.setAttribute("aria-label", title);
    button.title = title;
    button.onclick = action;
    return button;
}

function selectComponent(id) {
    componentWeapon = id;
    inventoryMode = "parts";
    renderInventories(slots());
    $("part-weapon").focus();
}

function gearMap(inventory) {
    const map = new Map();
    for (const weapon of inventory.gear) {
        if (!map.has(weapon.id)) map.set(weapon.id, []);
        map.get(weapon.id).push(weapon);
    }
    return map;
}

function partMap(weapons) {
    const map = new Map();
    for (const weapon of weapons) {
        for (const part of weapon.parts) {
            const current = map.get(part.path);
            if (current) current.count++;
            else map.set(part.path, {...part, count:1});
        }
    }
    return map;
}

function gearSignature(weapons) {
    return JSON.stringify(weapons.map(w => w.parts.map(p => p.path).sort()).map(paths=>JSON.stringify(paths)).sort());
}

function es9PresetSummary(slot, owners, copies) {
    const panel = inventoryNode("div", undefined, "preset-grid");
    owners.forEach((owner, index)=>{
        const cell = inventoryNode("section", undefined, "preset-cell");
        cell.append(inventoryNode("small","Inventory " + (index+1) + " · ES9 part set"));
        const descriptions = copies[index].map(weapon=>weapon.preset || "Unmatched part set");
        const value = owner.note ? "Unavailable" : descriptions.length ? descriptions.join(", ") : "No ES9";
        cell.append(inventoryNode("strong",value));
        const key = "es9-jason-part-" + index;
        const field = slot.sections.weapons?.fields.find(f=>f.key===key && f.kind==="choice");
        if (field) cell.append(inventoryAction("Copy Jason 01 decoration…",
            "Copy Jason 01 ES9 decoration to Inventory " + (index+1) + ", " + slotNames[slot.id],
            ()=>chooseWeaponField(slot,key)));
        panel.append(cell);
    });
    return panel;
}

function inventoryTable(slot, owners, mode, diff, showSlot) {
    const area = inventoryNode("section", undefined, "inventory-section");
    if (showSlot) area.append(inventoryNode("h3", slotNames[slot.id]));
    const weaponMaps = owners.map(gearMap);
    const copies = weaponMaps.map(m=>m.get(componentWeapon) || []);
    const maps = mode==="gear" ? weaponMaps : mode==="parts" ? copies.map(partMap) :
        owners.map(owner=>new Map(owner.ammo.map(stack=>[stack.id,stack])));
    const who = owners.map((_,i)=>"Inventory " + (i+1));
    if (mode==="parts") {
        const weapon = copies.flat()[0];
        if (weapon) {
            const notes = ["Weapon ID 0x" + weapon.id];
            if (weapon.alias) notes.push("common.rpf · " + weapon.alias);
            area.append(inventoryNode("p", notes.join("  ·  "), "inventory-id"));
            if (componentWeapon==="362c337e") area.append(es9PresetSummary(slot,owners,copies));
            if(copies.some(items=>items.length>1)) area.append(inventoryNode("p","Component counts include every saved copy of this item in each inventory.","detail"));
        }
    }
    owners.forEach((owner,i)=>{
        if (owner.note) area.append(inventoryNode("p",who[i] + " unavailable. " + owner.note,"detail"));
    });
    const table = inventoryNode("table", undefined, "inventory-table");
    table.setAttribute("aria-label", slotNames[slot.id] + " " + ({gear:"equipment",ammo:"ammunition",parts:"linked components"})[mode]);
    const head = table.createTHead().insertRow();
    for (const label of [({gear:"Weapon or tool",ammo:"Ammunition stack",parts:"Component / slot"})[mode], ...who]) {
        const th = inventoryNode("th",label); th.scope="col"; head.append(th);
    }
    const items = new Map(maps.flatMap(map=>[...map]));
    const keys = [...items.keys()].sort((a,b)=>{
        if (mode==="parts") return a.localeCompare(b);
        const label = key=>mode==="gear" ? items.get(key)[0].label : items.get(key).label;
        return label(a).localeCompare(label(b)) || a.localeCompare(b);
    });
    const body = table.createTBody();
    for (const key of keys) {
        const values = maps.map(map=>map.get(key));
        const ammoDrafts = mode==="ammo" ? owners.map((_,i) =>
            drafts.get(JSON.stringify([slot.id,"weapons","ammo-"+i+"-"+key]))) : [];
        const sig = values.map((value,i) => mode==="gear" ? gearSignature(value || []) :
            mode==="parts" ? value?.count || 0 : ammoDrafts[i]?.value ?? value?.quantity ?? null);
        if (diff && owners.every(owner=>!owner.note) && !ammoDrafts.some(d=>d?.invalid) && sig[0]===sig[1]) continue;
        const tr = body.insertRow();
        const item = items.get(key);
        if (mode !== "gear") tr.tabIndex = 0;
        const heading = inventoryNode("th"); heading.scope="row";
        if (mode==="gear") {
            const {label} = item[0];
            ItemPictures.bind(tr,"workspace-picture",ItemPictures.lookup("weapon",key) || ItemPictures.byId("supply",key,label));
            heading.append(inventoryAction(label,"View saved components for " + label,()=>selectComponent(key)));
        } else if (mode==="ammo") {
            ItemPictures.bind(tr,"workspace-picture",ItemPictures.byId("ammo",key,item.label));
            heading.append(inventoryNode("span",item.label));
            if (item.alias) heading.append(inventoryNode("small",item.alias));
        } else {
            ItemPictures.bind(tr,"workspace-picture",ItemPictures.byId("part",item.id,item.label));
            const id = inventoryNode("span","0x" + item.id,"hash");
            const ancestors=item.path.split("/").filter(Boolean).slice(0,-1);
            const partName = ItemNames.name("component",item.id);
            if (partName || item.catalog_attachment) {
                let name = partName || item.catalog_slot || "ES9 catalog part";
                if (item.id==="fdd8b912" && item.catalog_slot==="Decoration") name = "Jason 01 decoration";
                if (item.id==="599a84fe" && item.catalog_slot==="Kit") name = "Jason bonus kit";
                heading.append(inventoryNode("span",name,"part-name"));
            }
            const slotName=ItemNames.name("slot",item.slot);
            heading.append(id, inventoryNode("small",(slotName ? slotName + " · " : "Slot ") + "0x" + item.slot));
            if (ancestors.length) heading.append(inventoryNode("small","Under 0x" + ancestors.at(-1).split("@")[0]));
            heading.title = item.id==="599a84fe" && item.catalog_slot==="Kit"
                ? "WEAPONKIT_PISTOL_MILITARY_BONUS_JASON_01 · " + item.path : item.path;
        }
        tr.append(heading);
        values.forEach((v,i)=>{
            const cell = tr.insertCell();
            if (owners[i].note) {cell.textContent="Unavailable";return;}
            if (mode==="ammo") {
                const fieldKey = "ammo-" + i + "-" + key;
                const field = slot.sections.weapons?.fields.find(f=>f.key===fieldKey && f.kind==="number");
                const value = v ? BigInt(v.quantity).toLocaleString("en-US") : "No stack";
                if (field) cell.append(inventoryAction(value,(v?"Edit ":"Add ") + item.label + " in " + who[i] + ", " + slotNames[slot.id],()=>chooseWeaponField(slot,fieldKey)));
                else cell.textContent = value;
                const draft = ammoDrafts[i];
                if (draft) {
                    const text = draft.invalid ? "Invalid queued value" : "Queued " + BigInt(draft.value).toLocaleString("en-US");
                    cell.append(inventoryNode("small",text,draft.invalid ? "error" : "trophy-queued"));
                }
            } else if (mode==="gear" && v) {
                const count = v.reduce((n,w)=>n+w.parts.length,0);
                cell.append(inventoryNode("span",v.length===1?"Present":v.length+" copies"), inventoryNode("small",count+" linked record"+(count===1?"":"s")));
            } else if (mode==="parts" && v) cell.textContent=v.count===1?"Present":v.count+" records";
            else {cell.textContent="Absent";cell.className="absent";}
        });
    }
    if (body.rows.length) area.append(table);
    else {
        const allKnown = owners.every(owner=>!owner.note);
        let empty = mode==="parts" ? "No linked component records for this item in this slot." : "No saved entries in this view.";
        if (diff && allKnown && keys.length) empty="The two inventories match in this view.";
        if (!allKnown && !keys.length) empty="Comparison unavailable for this view.";
        area.append(inventoryNode("p",empty,"detail"));
    }
    return area;
}

function renderInventories(chosen) {
    const fallback = () => ({gear:[],ammo:[],note:"The save contains no supported inventory data."});
    const reports = chosen.map(slot=>[0,1].map(i=>slot.inventories?.[i] || fallback()));
    const weapons = new Map(reports.flat(1).flatMap(owner=>owner.gear).map(w=>[w.id,w.label]));
    if (!weapons.has(componentWeapon)) componentWeapon=weapons.has("362c337e")?"362c337e":weapons.keys().next().value || "";
    for (const btn of $("inventory-modes").querySelectorAll("button")) {
        btn.setAttribute("aria-pressed",String(btn.dataset.mode===inventoryMode));
        btn.disabled=busy;
        btn.onclick=()=>{inventoryMode=btn.dataset.mode;renderInventories(slots());};
    }
    $("part-picker").hidden=inventoryMode!=="parts" || !weapons.size;
    const select=$("part-weapon");
    select.replaceChildren(...[...weapons].sort((a,b)=>a[1].localeCompare(b[1])).map(([id,label])=>new Option(label,id)));
    select.value=componentWeapon; select.disabled=busy;
    select.onchange=()=>{componentWeapon=select.value;renderInventories(slots());};
    $("workspace-picture").hidden=false;
    ItemPictures.show("workspace-picture",inventoryMode==="parts" ? (ItemPictures.lookup("weapon",componentWeapon) || ItemPictures.byId("supply",componentWeapon,weapons.get(componentWeapon))) : null);
    $("inventory-diff").disabled=busy;
    $("inventory-diff").onchange=()=>renderInventories(slots());
    const visibleIds=new Set(chosen.map(slot=>slot.id));
    const relevant=[...drafts.values()].filter(d=>visibleIds.has(d.scope) && (d.category==="weapons" || d.category==="loadout"));
    const hasAmmo=relevant.some(d=>d.category==="weapons" && d.key.startsWith("ammo-"));
    $("inventory-pending").hidden=inventoryMode==="ammo" ? !hasAmmo : !relevant.some(d=>!d.key.startsWith("ammo-"));
    $("inventory-pending").textContent=inventoryMode==="ammo" ? "Saved quantities are shown first. Differences include queued quantities." :
        "Equipment and components show the saved records. Export to see your pending equipment changes here.";
    $("inventory-tables").replaceChildren(...chosen.map((slot,i)=>inventoryTable(slot,reports[i],inventoryMode,$("inventory-diff").checked,chosen.length>1)));
}
