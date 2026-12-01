"use strict";

window.SaveCloseGuard = (() => {
    const native = window.__TAURI__?.window?.getCurrentWindow();
    const dialog = document.getElementById("close-guard");
    const keep = document.getElementById("close-guard-keep");
    const discard = document.getElementById("close-guard-discard");
    const note = document.getElementById("close-guard-text");
    const activities = new Map();
    let pending = 0, working = false;

    function describe() {
        document.getElementById("close-guard-heading").textContent = working ? "File operation in progress" : "Close the editor?";
        note.textContent = working ? "Wait for the current file operation to finish before closing the editor."
            : pending === 1 ? "You have 1 pending change. Closing now will discard it."
            : "You have " + pending + " pending changes. Closing now will discard them.";
        discard.hidden = working;
        keep.textContent = working ? "Return to editor" : "Keep editing";
    }
    keep.onclick = () => dialog.close();
    discard.onclick = async () => {
        if (working || discard.disabled || !native) return;
        discard.disabled = true;
        try { await native.destroy(); }
        catch { note.textContent = "Windows could not close the editor. Your changes are still here."; }
        finally { discard.disabled = false; }
    };
    if (native) native.onCloseRequested(event => {
        if (!pending && !working) return;
        event.preventDefault();
        describe();
        if (!dialog.open) { dialog.showModal(); keep.focus(); }
    }).catch(() => {
        document.getElementById("message").textContent = "The close confirmation is unavailable. Save your changes before closing the editor.";
    });
    function update(area, count, busy) {
        if (count || busy) activities.set(area, {count, busy});
        else activities.delete(area);
        pending = 0;
        working = false;
        for (const activity of activities.values()) {
            pending += activity.count;
            if (activity.busy) working = true;
        }
        if (!dialog.open) return;
        if (pending || working) describe();
        else dialog.close();
    }
    return {sync: (count, busy) => update("workspace", count, busy), syncTool: update};
})();

;
"use strict";
const $ = id => document.getElementById(id);
const pages = {bank:"Bank", skills:"Skills", cars:"Cars", weapons:"Weapons", loadout:"Loadout", wardrobe:"Wardrobe", supplies:"Supplies", inventories:"Inventories", secrets:"Secrets", progress:"Progress", trophies:"Trophy progress"};
const slotNames = {manual:"Manual save", autosave:"Autosave", raw:"Save file", both:"Both slots"};
const money = new Intl.NumberFormat("en-US", {style:"currency", currency:"USD", minimumFractionDigits:0, maximumFractionDigits:0});
const bankReadings = [
    {key:"checking", label:"Checking", value:slot=>slot.bank},
    {key:"pocket", label:"Jason’s pocket cash", value:slot=>slot.pocket},
    {key:"stash", label:"Stash cash", value:slot=>slot.stash},
    {key:"family-savings", label:"Family Savings", value:slot=>slot.sections.bank?.fields.find(f=>f.key==="family-savings")?.value},
    {key:"total", label:"Tracked cash total", value:slot=>slot.total}
];
const drafts = new Map();
const experimentalCapacities = new Set();
const remembered = new Map();
const sectionButtons=[...$("tabs").querySelectorAll("[data-page]")];
const sectionPicker=$("section-switch");
const sectionLinks=sectionButtons.map(button=>{
    const label=button.textContent;
    const badge=document.createElement("span");
    badge.className="section-pending";
    badge.setAttribute("aria-hidden","true");
    badge.hidden=true;
    button.append(badge);
    const option=new Option(label,button.dataset.page);
    sectionPicker.add(option);
    return {button,label,badge,option};
});
sectionPicker.onchange=()=>sectionButtons.find(b=>b.dataset.page===sectionPicker.value)?.click();

let loaded, busy = false, page = "bank", reviewMode = "review";

function message(text, style="") {
    $("message").textContent = text;
    $("message").className = style;
}
function slots() {
    return (loaded?.report.slots || []).filter(s => $("scope").value==="both" || s.id===$("scope").value);
}
// A paired report uses its decoded reference's fingerprint. Only the native
// workspace export also includes the packed original's companion files.
function requiresWorkspaceZip(doc) {
    return doc.files?.length > 1 || Boolean(doc.reference || doc.report.packed_fingerprint);
}
function rows(s) {
    const fields=s.sections[page]?.fields || [];
    return page==="cars" ? fields.filter(f=>!f.key.startsWith("placement-") && !["street-purchase-slots","replacement-purchase-slots","available-street-models","preset-models"].includes(f.key)) : fields;
}
function vehicleRecords(slot) {
    const fields=new Map((slot?.sections.cars?.fields || []).map(f=>[f.key,f]));
    const presets=fields.get("preset-models");
    const keys=presets ? new Set(JSON.parse(presets.value)) : null;
    return id=>{
        const model=fields.get("model-"+id);
        const registered=model?.kind==="info" && /^(?:outside|garage-[0-9a-f]{8})$/.test(model.value);
        const body=fields.get("record-"+id);
        let saved="";
        if(registered) saved="Already registered in this slot · "+pretty(model,model.value,"cars");
        else if(model?.kind==="info" && model.value!=="unavailable") saved=model.detail;
        else if(body) saved=body.detail;
        const missingPreset=keys && !keys.has("model-"+id);
        return {registered,location:registered ? model.value : null,saved,missingPreset,discovery:fields.get("discovery-"+id)?.value,placement:model?.value==="unavailable"?model.detail:fields.get("placement-"+id)?.value};
    };
}
// Select a concrete slot before exposing replacement choices. The native writer
// addresses the outgoing registration by its link, independently of its model.
function selectSavedVehicleField(slot, key, focusId) {
    if (busy) return;
    $("scope").value = slot.id;
    $("filter").value = "";
    remembered.set(slot.id + ":cars", key);
    $("stored-vehicles").open = false;
    message("");
    refresh();
    $(focusId).focus();
}

function vehicleAction(label, description, handler) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.setAttribute("aria-label", description);
    button.onclick = handler;
    return button;
}

function syncRemovalButtons() {
    const panel = $("stored-vehicles");
    if (panel.hidden || !panel.open) return;
    const blocked = Boolean(window.hasPendingVehicleExportConflict?.());
    $("vehicle-removal-pending").hidden = !blocked;
    for (const button of panel.querySelectorAll("[data-remove-vehicle]")) {
        button.disabled = blocked || button.dataset.removeVehicle !== "eligible";
        if (blocked) button.setAttribute("aria-describedby", "vehicle-removal-pending");
        else button.removeAttribute("aria-describedby");
    }
}

// Each replace key and each inspected removal row identifies one registration.
// A model may have multiple registrations, including some with no replacement writer.
function garageRegistrations(records, inspected) {
    const byModel = new Map();
    function registration(model, link) {
        if (!byModel.has(model)) byModel.set(model, new Map());
        const byLink = byModel.get(model);
        if (!byLink.has(link)) byLink.set(link, {link});
        return byLink.get(link);
    }
    for (const f of records) {
        if (/^replace-[0-9a-f]{8}$/.test(f.key) && /^model-[0-9a-f]{8}$/.test(f.value)) {
            registration(f.value, f.key.slice(8)).target = f;
        }
    }
    for (const car of inspected || []) {
        registration("model-" + car.model, car.link).check = car;
    }
    return byModel;
}

function vehicleDetail(row, text) {
    const detail = document.createElement("small");
    detail.className = "vehicle-action-reason";
    detail.textContent = text;
    row.append(detail);
}

function ownedCarActions(row, slot, field, registration, assessment, multiple) {
    const {target, check, link} = registration;
    const doc = loaded;
    const id = multiple && link ? " · Registration 0x" + link.toUpperCase() : "";
    const name = field.label + id + " · " + slotNames[slot.id];
    const replace = vehicleAction("Replace…", "Replace " + name, () => {
        if (target) selectSavedVehicleField(slot, target.key, "amount");
    });
    replace.disabled = !target || target.kind !== "choice" ||
        !target.options.some(option => option.value !== target.value && /^model-[0-9a-f]{8}$/.test(option.value));
    const remove = vehicleAction("Remove…", "Remove " + name, () => {
        if (!check?.canRemove || window.hasPendingVehicleExportConflict()) return;
        window.VehicleRemovalFlow.open({doc, slotId:slot.id, link, model:field.key.slice(6), name:field.label});
    });
    remove.dataset.removeVehicle = check?.canRemove ? "eligible" : "unavailable";
    remove.disabled = !check?.canRemove;
    remove.setAttribute("aria-haspopup", "dialog");
    row.append(replace,remove);
    if (check) vehicleDetail(row, check.canRemove ? "Can remove" : "Cannot remove · " + check.reason);
    else if (assessment?.rows) vehicleDetail(row, "Removal unavailable · No matching registration in the checked file.");
    if (replace.disabled) vehicleDetail(row, target?.detail || "No compatible replacement was reported for this registration.");
}

let visibleVehicleDoc, visibleVehicleScope, visibleVehicleRevision;
function filterSavedVehicles() {
    const query = $("garage-query").value.trim().toLowerCase();
    const words = query.split(/\s+/);
    let total = 0, matched = 0, assessed = 0, removable = 0;
    for (const section of $("stored-vehicle-list").children) {
        let shown = 0;
        for (const row of section.querySelectorAll("[data-vehicle-search]")) {
            total++;
            row.hidden = !words.every(word => row.dataset.vehicleSearch.includes(word));
            if (!row.hidden) {
                shown++;
                if (row.hasAttribute("data-can-remove")) assessed++;
                if (row.dataset.canRemove === "true") removable++;
            }
        }
        matched += shown;
        section.hidden = Boolean(query) && !shown;
    }
    $("garage-find").hidden = !total && !query;
    $("garage-clear").hidden = !query;
    const count = total + " vehicle record" + (total === 1 ? "" : "s");
    const summary = query ? (matched ? matched + " of " + count : "No matching vehicles.") : total ? count : "";
    $("garage-count").textContent = summary + (assessed ? " · " + removable + " eligible for removal" : "");
}
$("garage-query").oninput = filterSavedVehicles;
$("garage-clear").onclick = () => {
    $("garage-query").value = "";
    filterSavedVehicles();
    $("garage-query").focus();
};
function updateStoredVehicles() {
    const view=$("stored-vehicles");
    view.hidden=page!=="cars" || !loaded;
    if(view.hidden || !view.open)return;
    const scope=$("scope").value, chosen=slots();
    const queued=[...drafts.values()].filter(d=>d.category==="cars" && chosen.some(s=>s.id===d.scope || d.scope==="both"));
    const queueNote=$("stored-vehicle-queue");
    queueNote.hidden=!queued.length;
    if(queued.length)queueNote.textContent=queued.length+" pending vehicle "+(queued.length===1?"edit":"edits")+". The list shows the vehicles in the current save.";
    const checks = window.VehicleRemovalFlow.inspection(loaded);
    if(visibleVehicleDoc===loaded && visibleVehicleScope===scope && visibleVehicleRevision===checks.revision) {
        syncRemovalButtons();
        return;
    }
    if (visibleVehicleDoc !== loaded) $("garage-query").value = "";
    visibleVehicleDoc=loaded;visibleVehicleScope=scope;visibleVehicleRevision=checks.revision;
    const panels=[];
    let needsCheck = false;
    const errors = new Set();
    for(const slot of chosen) {
        const section=document.createElement("section"), heading=document.createElement("strong");
        heading.textContent=slotNames[slot.id];section.append(heading);
        const records=slot.sections.cars?.fields || [];
        const assessment = checks.slots.get(slot.id);
        const registrationsByModel = garageRegistrations(records, assessment?.rows);
        const registeredModels = new Map(records.filter(f=>f.kind==="info" && /^model-[a-f0-9]{8}$/.test(f.key) &&
            /^(?:outside|garage-[a-f0-9]{8})$/.test(f.value)).map(f=>[f.key,f]));
        // The native report can know a registration without a catalogue location.
        for (const f of records) {
            if (/^replace-[a-f0-9]{8}$/.test(f.key) && /^model-[a-f0-9]{8}$/.test(f.value) && !registeredModels.has(f.value))
                registeredModels.set(f.value,{key:f.value,label:f.label.replace(/^Replace /,""),inspectKey:f.key});
        }
        for (const car of assessment?.rows || []) {
            const key="model-"+car.model;
            if (registeredModels.has(key)) continue;
            const body=records.find(f=>f.key==="record-"+car.model);
            registeredModels.set(key,{key,label:body?.label || ItemNames.name("vehicle",car.model) || "Vehicle 0x"+car.model.toUpperCase(),
                inspectKey:body?.key});
        }
        const groups=[
            ["Registered",[...registeredModels.values()]],
            ["Saved body only",records.filter(f=>/^record-[a-f0-9]{8}$/.test(f.key) && !registeredModels.has("model-"+f.key.slice(7)))],
            ["Unlinked inventory row",records.filter(f=>/^model-[a-f0-9]{8}$/.test(f.key) && f.value==="Unlinked inventory row")],
        ];
        for(const [state,fields] of groups) {
            const registered = state === "Registered";
            if (registered && !assessment?.rows) {
                needsCheck = true;
                if (assessment?.error) errors.add((slotNames[slot.id] || slot.id) + " · " + assessment.error);
            }
            for(const f of fields) {
                const registrations = registered && registrationsByModel.has(f.key) ?
                    [...registrationsByModel.get(f.key).values()] : [{}];
                const multiple = registrations.length > 1;
                for (const registration of registrations) {
                    const row=document.createElement("div"), note=document.createElement("span");
                    const identity = multiple ? " · Registration 0x" + registration.link.toUpperCase() : "";
                    let inspectKey = "inspectKey" in f ? f.inspectKey : f.key;
                    if (multiple && (registration.target || inspectKey?.startsWith("replace-"))) {
                        inspectKey = registration.target?.key;
                    }
                    const inspect = inspectKey ? vehicleAction(f.label,"Inspect "+f.label+identity+" · "+state+" · "+slotNames[slot.id],
                        ()=>selectSavedVehicleField(slot,inspectKey,"entry")) : document.createElement("span");
                    if (!inspectKey) inspect.textContent = f.label;
                    note.textContent = multiple ? "Registration 0x" + registration.link.toUpperCase() :
                        state + (registered && f.value ? " · "+pretty(f,f.value,"cars") : "");
                    row.dataset.vehicleSearch = [f.label, "0x" + f.key.split("-")[1],
                        registration.link ? "0x" + registration.link : "", state, slotNames[slot.id]].join(" ").toLowerCase();
                    if (registration.check) row.dataset.canRemove = String(registration.check.canRemove);
                    row.append(inspect,note);
                    if (registered) ownedCarActions(row,slot,f,registration,assessment,multiple);
                    section.append(row);
                }
            }
        }
        if(!groups.some(([,fields])=>fields.length)) {
            const empty=document.createElement("span");
            empty.textContent=assessment?.rows ? "No saved vehicle records found." : "No vehicles listed in the current report.";
            section.append(empty);
        }
        panels.push(section);
    }
    const combined = requiresWorkspaceZip(loaded);
    $("vehicle-check-controls").hidden = !needsCheck;
    $("vehicle-check").hidden = combined;
    $("vehicle-check").disabled = checks.checking;
    const status = $("vehicle-check-status");
    status.textContent = checks.checking ? "Checking garage registrations…" : errors.size ? [...errors].join(" ") :
        combined ? "Export this workspace as a decoded ZIP, then reopen that ZIP to check removal." :
        "Choose the original save once to see which cars you can remove.";
    status.classList.toggle("error", errors.size > 0);
    $("stored-vehicle-list").replaceChildren(...panels);
    filterSavedVehicles();
    syncRemovalButtons();
}
let vehicleCheckDoc;
$("vehicle-check").onclick = () => {
    vehicleCheckDoc = loaded;
    $("vehicle-check-file").value = "";
    $("vehicle-check-file").click();
};
$("vehicle-check-file").onchange = () => {
    const file = $("vehicle-check-file").files[0];
    if (file && loaded && loaded === vehicleCheckDoc) window.VehicleRemovalFlow.check(loaded, file);
};
$("stored-vehicles").addEventListener("toggle",updateStoredVehicles);

function experimentalPlacement(field,value) {
    return field?.key.startsWith("model-") && field.options?.some(o=>o.value===value && o.label.startsWith("Experimental · "));
}
const garagePresetModels = new Set(["04ce68ac", "067bc037", "1044926f", "14d69010", "20fe4623", "23ca25f2", "2ef89e46", "3dee5eda", "3e3d1f59", "4dc079d7", "4e4efe36", "4ee74355", "56d42971", "734c5e50", "7eaac5f4", "81634188", "8a6354b8", "8ef5e388", "ae679517", "ba5334ac", "cc8a305c", "cfb3870c", "cff986eb", "d3be5f0c", "d757d97d", "e8ee6ce3", "f3a5f200", "fdaebf27", "fefd644f"]);
const importableRoadModels=new Set(["00675ed7", "00abb0c0", "00e83c17", "015e402d", "0239e390", "03e5f6b8", "0443b4f4", "047a6bc1", "04ce68ac", "05283265", "0535315e", "05852838", "0612f4b6", "067bc037", "06ff6914", "070da056", "08852855", "08a1e122", "09b56631", "09d80f93", "0a90ed5c", "0aaa8b43", "0afd22a6", "0b6cd7a4", "0bba2261", "0bfb4e82", "0c5e290f", "0d4e5f4d", "0dc60d2b", "0e512e79", "1004eda4", "1044926f", "1149422f", "11598105", "12516aec", "132d5a1a", "13b57d8a", "13c39a28", "142e0dc3", "14d69010", "1573422d", "16186345", "161e4432", "1635c007", "1644d1b5", "1677cbb9", "16c43d15", "16e478c1", "17420102", "174cb172", "1779bdf3", "17b17bf8", "185e2ff3", "196f9418", "1a144f2a", "1a7fcefa", "1aba13b5", "1b8165d3", "1bb290bc", "1c534995", "1cbdc10b", "1dc0ba53", "1ed0a534", "1f3d44b5", "1f52a43f", "20898aff", "20fe4623", "21d730b8", "21eee87d", "22eddc30", "2318bf19", "23ca25f2", "250b0c5e", "2560b2fc", "25676eaf", "258c9364", "26321e67", "264d9262", "2714aa93", "276d98a3", "27816b7e", "28b67aca", "28eab80f", "2954a08a", "29b0da97", "2a083060", "2a72beab", "2ae524a8", "2b0c4dcd", "2b26f456", "2b7f9de3", "2bd3b846", "2be8b90a", "2bec3cbe", "2c1fea99", "2c33b46e", "2c509634", "2c75f0dd", "2d6d913b", "2db8d1aa", "2dff622f", "2ec385fe", "2ef89e46", "30ff0190", "31c5de04", "31f0b376", "32ad622c", "32b91ae8", "32f45821", "33b98fe2", "33c9e158", "33f2dea5", "3412ae2d", "34cfa6fa", "34dd8aa1", "35ed670b", "360a438e", "362cac6d", "364e9b28", "36848602", "36a9de7c", "36b4a8a9", "36dcff98", "36e13b7a", "36f2d2cf", "375e35b9", "378236e1", "3944d5a0", "39d6e83f", "39da2754", "39dd8bb8", "39f9c898", "3a196cea", "3a23b2a1", "3adb9758", "3c4e2113", "3c8e7b9d", "3cc7f596", "3d29cd2b", "3d6aaa9b", "3d8bfbdc", "3d8fa25c", "3da47243", "3dee5eda", "3e3d1f59", "3e5bd8d9", "3e5dc117", "3fc5d440", "412f2f22", "41d149aa", "4240b7e9", "42cb66d8", "42f2ed16", "432aa566", "4339cd69", "43779c54", "440851d8", "443aefb6", "44546439", "44623884", "448bc5ec", "4543b74d", "457926d1", "45d56ada", "462fe277", "46699f47", "47bbcf2e", "48434af0", "48ceced3", "496732fa", "49863e9c", "4abebf23", "4b70d427", "4c3fff49", "4c80eb0e", "4c8dba51", "4dc079d7", "4e393796", "4e4efe36", "4ec25b53", "4ee74355", "4fb1a214", "4ff77e37", "50732c82", "50a8bee2", "51d83328", "5255a737", "52db01e0", "56cdee7d", "56d42971", "578d6513", "57a536c6", "57f682af", "58949d00", "58cf185c", "58e49664", "58faf090", "5974e8e5", "59a9e570", "59b35f0c", "59e0fbf3", "5a82f9ae", "5a9ec131", "5b42a5c4", "5b531351", "5c23af9b", "5c3f6caf", "5c54030c", "5c55cb39", "5d0aac8f", "5dbbf4ba", "5e4327c8", "5f1cde43", "5f8f10b7", "615872f5", "6165a8d8", "61fe4d6a", "6210cbb0", "62d848c4", "63171d46", "6322b39a", "640c504d", "64c2dcaf", "64de07a1", "65770e12", "65bca221", "66b4fc45", "679450af", "6827cf72", "6882fa73", "68a5d1ef", "69f06b57", "6a4bd8f6", "6bddd83c", "6d19ccbc", "6d6f8f43", "6dbd6c0a", "6e7590fc", "6e8da4f7", "6ef89ccc", "6f946279", "6fd95f68", "707e63a4", "70cb15b3", "711d4738", "71cb2ffb", "71fa16ea", "722c3ff0", "72435a19", "72935408", "7324e3d9", "734c5e50", "737daec2", "73920f8e", "73b1c3cb", "744ca80d", "77f52591", "782a236d", "7836ce2f", "78529595", "794cb30c", "7980bdd5", "79fbb0c5", "7a61b330", "7b406efb", "7b8ab45f", "7bbdbe95", "7c034b63", "7dd049a4", "7de35e7d", "7e1a8722", "7e84a23f", "7eaac5f4", "7f2153df", "7f5c91f1", "7fc98542", "806efbee", "809683a6", "809aa4cb", "8125bcf9", "812a4f6f", "81634188", "817afaad", "81a9cddf", "81e38f7f", "83070b62", "831a21d5", "843b73de", "84718d34", "84ce5517", "8548036d", "857b214f", "85e8e76b", "8682a85c", "86fe0b60", "875550ce", "8777ee43", "88093e1b", "8830c741", "885f3671", "889aa45e", "8911b9f5", "898eccea", "89ba59f5", "8a6354b8", "8a7c7ac3", "8b13f083", "8b327f73", "8ba251f2", "8cb29a14", "8cf5cae1", "8e08ec82", "8ef5e388", "8f0e3594", "8f6c3d51", "9114eada", "91373058", "91ca96ee", "92f5024e", "94114926", "9472cd24", "94b395c5", "9628879c", "97553c28", "98f65a5e", "991efc04", "99cff534", "9a9fd3df", "9ae6dda1", "9b909c94", "9bbba264", "9c429b6a", "9c46d824", "9c669788", "9cfffc56", "9d45fc69", "9defbd5d", "9f05f101", "9f4b77be", "9f6ed5a2", "9fd6ba58", "a0c2e195", "a1b3a871", "a29d6d10", "a42ece8c", "a42fc3a5", "a4a4e453", "a4d99b7d", "a5325278", "a5be6c3c", "a6297cc8", "a6a7128a", "a774b5a6", "a7ce1bc5", "a7ede74d", "a85f3a53", "a8e38b01", "a91f52d1", "a988d3a2", "a9cd7aa5", "aa699bb6", "ab092c04", "ac0ebe9c", "ac33179c", "acabec80", "ad862623", "ae2bfe94", "ae2cc02a", "ae679517", "af599f01", "af62f6b2", "afbb2ca4", "afca1a4f", "b0fa08f4", "b12314e0", "b18b6fb0", "b1d95da0", "b2a716a3", "b3206692", "b328b188", "b44e0dd1", "b472d2b5", "b5d306a4", "b6410173", "b802dd46", "b820ed5e", "b822a1aa", "b8d657ad", "b8e2ae18", "b98738f8", "b9ab1496", "b9c8d333", "ba5334ac", "baa51c4b", "bb6b404f", "bb78956a", "bc993509", "bd1b39c3", "be819c63", "bfe85b67", "c0240885", "c05db7e1", "c189e231", "c1e908d2", "c2186e87", "c29f8f4e", "c38b84ed", "c3ddfdce", "c4a0e84a", "c52c6b93", "c575df11", "c58da34a", "c69dd688", "c703db5f", "c7824e5e", "c7e55211", "ca62927a", "caeaccef", "cb44b1ca", "cb84df29", "cbb2be0e", "cc891feb", "cc8a305c", "cd935ef9", "ce0b9f22", "cec6b9b7", "cf37bcc3", "cfb3870c", "cfcfeb3b", "cff986eb", "d09e6bcd", "d0cac6ca", "d138a6bb", "d1abb666", "d1ad4937", "d227bdbb", "d2389392", "d2d5e00e", "d37b7976", "d3be5f0c", "d3d366b1", "d45d8697", "d46f4737", "d577c962", "d7278283", "d756460c", "d757d97d", "d77e5276", "d7855a4d", "d7c56d39", "d7c7b446", "d80f4a44", "d9484c05", "d9927fe3", "dba9dbfc", "dc434e51", "dcbcbe48", "dcbe2e3f", "dce1d9f7", "ddc0337e", "de05fb87", "de3d9d22", "dff0594c", "e1b7c320", "e1c03ab0", "e1ffe934", "e2234987", "e2504942", "e2e7d4ab", "e3788bb1", "e43c11e5", "e4507252", "e4ac4905", "e4c4429a", "e54f5509", "e550775b", "e5a2d6c6", "e5b3aca1", "e5ba6858", "e644e480", "e6e967f8", "e78cc3d9", "e82ae656", "e878877d", "e8a8bda8", "e8ee6ce3", "e9805550", "ea6a047f", "ea794ba2", "eb298297", "eb48b5ca", "eb70965f", "ec3e3404", "eca6b6a3", "ed552c74", "ed7eada4", "edb3aebd", "edd516c6", "ee16036a", "eef345ec", "ef2295c9", "f01cc557", "f1b44f44", "f26ceff9", "f34dfb25", "f38c4245", "f3a5f200", "f4ad296a", "f4e1aa15", "f55d2f7a", "f57463bb", "f589baf2", "f71d9e82", "f77ade32", "f8c2e0e7", "f8d48e7a", "f8de29a8", "f9e67c05", "fa9d4065", "faad85ee", "fc878c91", "fcc2f483", "fd128dfd", "fd231729", "fd707ede", "fdaebf27", "fdefaec3", "fe6d9e0b", "fefd644f", "ff22d208", "ff2cd77b", "ffb15b5e"]);
function missingVehiclePreset(item) {
    if(!importableRoadModels.has(item.id.toLowerCase()))return `${item.name} (0x${item.id.toUpperCase()}) is catalogue-only in this edition. The preset importer supports identified road vehicles and motorcycles.`;
    return `${item.name} (0x${item.id.toUpperCase()}) has no complete saved preset in this edition. Import a decoded donor save in which this vehicle is registered outside or in the supported owned garage, using Vehicle presets at the top of this window.`;
}
function openVehicleGarage(slotId) {
    document.dispatchEvent(new CustomEvent('prepare-vehicle-garage',{detail:{slotId}}));
}
function garageSetupButton(slotId){
    const button=document.createElement('button');button.type='button';button.textContent='Prepare garage copy…';
    button.onclick=()=>openVehicleGarage(slotId);return button;
}
function garageTrialNote(model,location) {
    return location==="garage-85e736e9" && garagePresetModels.has(model) ? 'Uses the complete saved vehicle. Placement in this garage still needs a PS5 check.' : '';
}
const garageSourceTypes={"81634188":{"6b73f22b":"b614395b/48c26615"},"0bba2261":{"72254fb4":"87d55cde/48c26615"},"cff986eb":{"6b73f22b":"b614395b/48c26615"},"fefd644f":{"a5e222d4":"b614395b/48c26615"},"ab092c04":{"2bfc1c7d":"87d55cde/48c26615"},"734c5e50":{"4035403b":"b614395b/48c26615"},"56d42971":{"6b73f22b":"b614395b/48c26615"},"8ef5e388":{"6b73f22b":"b614395b/48c26615"},"3dee5eda":{"242f09fb":"b614395b/48c26615"},"11cbc051":{"2bfc1c7d":"87d55cde/48c26615"},"14d69010":{"6b73f22b":"b614395b/48c26615"},"cc8a305c":{"d11302f8":"b614395b/48c26615"},"d757d97d":{"25797657":"b614395b/48c26615"},"0d4e5f4d":{"01c675fb":"fb904456/48c26615"},"067bc037":{"6b73f22b":"b614395b/48c26615"},"e8ee6ce3":{"846ae545":"b614395b/48c26615"},"b802dd46":{"2bfc1c7d":"87d55cde/48c26615"},"d3be5f0c":{"a5e222d4":"b614395b/48c26615"},"2ef89e46":{"3ce76600":"b614395b/48c26615"},"8a6354b8":{"6b73f22b":"b614395b/48c26615"},"4e4efe36":{"a5e222d4":"b614395b/48c26615"},"1044926f":{"1d2920c4":"b614395b/48c26615"},"ba5334ac":{"6b73f22b":"b614395b/48c26615"},"440851d8":{"01c675fb":"fb904456/48c26615"},"4dc079d7":{"03a8c82a":"b614395b/48c26615"},"3944d5a0":{"01c675fb":"fb904456/48c26615"},"4ee74355":{"846ae545":"b614395b/48c26615"},"20fe4623":{"6b73f22b":"b614395b/48c26615"},"ae679517":{"82398b06":"b614395b/48c26615"},"3e3d1f59":{"d11302f8":"b614395b/48c26615"},"fdaebf27":{"6b73f22b":"b614395b/48c26615"},"f3a5f200":{"4035403b":"b614395b/48c26615"},"04ce68ac":{"3a65e599":"b614395b/48c26615"},"23ca25f2":{"3ce76600":"b614395b/48c26615"},"cfb3870c":{"6b73f22b":"b614395b/48c26615"},"7eaac5f4":{"7223969a":"b614395b/48c26615"},"fc878c91":{"3bbf01dd":"87d55cde/48c26615"}};
// Keep the original report so a later check of this same ZIP can reveal eligible donor garages.
const VehicleDestinations = (() => {
    const fields = new WeakMap(), checkedFiles = new Map();
    const cacheKey='gta6.garage-ownership.v1';
    try {
        for(const [hash,slots] of JSON.parse(localStorage.getItem(cacheKey)||'[]').slice(-8)) {
            if(/^[a-f0-9]{64}$/.test(hash))checkedFiles.set(hash,new Map(slots));
        }
    } catch {checkedFiles.clear();}
    const safehouse = 'garage-85e736e9';
    const originalVitello = 'model-78529595/garage-bb1c2bf6';
    function apply(report) {
        for(const slot of report.slots) {
            for(const f of slot.sections.cars?.fields || []) {
                if(!fields.has(f)) fields.set(f,{options:f.options,kind:f.kind,value:f.value,detail:f.detail});
                const raw=fields.get(f);
                if(raw.kind!=='choice')continue;
                if(f.key.startsWith('replace-')) {
                    f.options=Array.from(new Map(raw.options.map(o=>[o.value,o])).values());
                    continue;
                }
                if(!f.key.startsWith('model-') || raw.value!=='absent')continue;
                Object.assign(f,raw);
                const cache=checkedFiles.get(report.fingerprint);
                // A loose JSAV has one story. Its filename may change the native slot label.
                const loose=!report.zipped && report.slots.length===1;
                const known=(loose ? cache?.get('raw') || cache?.get(slot.id) || cache?.get('manual') || cache?.get('autosave') : cache?.get(slot.id)) || [];
                const id=f.key.slice(6);
                const locations=garageSourceTypes[id] || {};
                f.options=raw.options.flatMap(o=>{
                    if(!o.value.startsWith('garage-'))return [o];
                    const g=o.value.slice(6);
                    if(o.value===safehouse) {
                        if(garagePresetModels.has(id) && !o.label.startsWith('Experimental · ')) {
                            if(!known.some(k=>k.garage==='85e736e9' && k.sourceTag==='b614395b' && k.sourceKind==='48c26615'))return [];
                            return [{...o,label:'Owned garage 0x85E736E9 · trial placement'}];
                        }
                        return [o];
                    }
                    if(f.key+'/'+o.value===originalVitello || o.label.startsWith('Experimental · '))return [o];
                    const source=locations[g];
                    if(!known.some(k=>k.garage===g && (!source || source===k.sourceTag+'/'+k.sourceKind)))return [];
                    return [{...o,label:'Verified owned garage 0x'+g.toUpperCase()}];
                });
                if(!f.options.some(o=>o.value!=='absent')) {
                    f.kind='info';f.value='unavailable';f.options=[];
                    f.detail='Open Prepare garage copy… and select this same save to verify the garage and its purchase before adding this vehicle.';
                }
            }
        }
    }
    function remember(fingerprint,slot,destinations) {
        if(!checkedFiles.has(fingerprint)) {
            if(checkedFiles.size>=8)checkedFiles.delete(checkedFiles.keys().next().value);
            checkedFiles.set(fingerprint,new Map());
        }
        checkedFiles.get(fingerprint).set(slot,destinations);
        try {
            localStorage.setItem(cacheKey,JSON.stringify([...checkedFiles].map(([hash,slots])=>[hash,[...slots]])));
        } catch { /* A session-only check still works when storage is unavailable. */ }
    }
    // The exporter verifies every unchanged slot, and the slot packager verifies the entire selected story.
    function carryVerified(source,output,packagedSlot) {
        const known=checkedFiles.get(source.fingerprint);
        if(!known || !source.zipped || !output.zipped || output.fingerprint===source.fingerprint)return;
        if(packagedSlot && (output.slots.length!==1 || output.slots[0].id!==packagedSlot))return;
        if(!packagedSlot && !Array.isArray(output.changed))return;
        for(const {id} of output.slots) {
            if(known.has(id) && (packagedSlot===id || !output.changed.includes(id)))remember(output.fingerprint,id,known.get(id));
        }
    }
    async function check(file,entry,raw,preparedCopy=false,originalFile=null) {
        const destinations=GaragePreparation.ownedDestinations(raw);
        if(!loaded || !globalThis.crypto?.subtle)return '';
        const isAuto=e=>e.slotId==='autosave';
        const slot=file.raw?'raw':isAuto(entry)?'autosave':'manual';
        if(file.slots.filter(e=>isAuto(e)===isAuto(entry)).length!==1)return '';
        const bytes=await crypto.subtle.digest('SHA-256',file.bytes);
        const fingerprint=Array.from(new Uint8Array(bytes),b=>b.toString(16).padStart(2,'0')).join('');
        if(!preparedCopy && loaded.report.fingerprint!==fingerprint)return ' The selected file differs from the open save. Choose the open save file to update its vehicle list.';
        if(!preparedCopy && (file.raw ? loaded.report.zipped || loaded.report.slots.length!==1 : !loaded.report.slots.some(s=>s.id===slot)))return '';
        if(!preparedCopy && originalFile)window.VehicleFiles?.rememberSource(originalFile,fingerprint);
        remember(fingerprint,slot,destinations);
        if(loaded.report.fingerprint===fingerprint) {
            apply(loaded.report);
            document.dispatchEvent(new Event('vehicle-garage-checked'));
        }
        return destinations.length?' Verified garage destinations in this slot: '+[...new Set(destinations.map(d=>'0x'+d.garage.toUpperCase()))].join(', ')+'.':'';
    }
    return {apply,check,carryVerified};
})();

function purchaseSlots(slot, key="street-purchase-slots") {
    const mapping=slot.sections.cars?.fields.find(f=>f.key===key);
    return mapping ? JSON.parse(mapping.value) : {};
}
function selected() {
    return slots().map(s=>({slot:s,field:rows(s).find(f=>f.key===$("entry").value)})).filter(pair=>pair.field);
}
function address(s,f) { return JSON.stringify([s.id,page,f.key]); }
function isCapacity(field) {
    return page==="skills" && field?.kind==="number" && /^(jason|lucia)-(cardio|focus)$/.test(field.key);
}
function isFitnessLevel(field,category=page) {
    return category==="skills" && /^(jason|lucia)-(strength|cardio|focus)-level$/.test(field?.key);
}
function choices(pairs) {
    const first = pairs[0].field;
    return first.options.filter(o => pairs.every(p=>p.field.options.some(item=>item.value===o.value)));
}
function pretty(field,value,category=page) {
    if (isFitnessLevel(field,category) && /^[1-4]$/.test(value)) return "Level "+value+"/4";
    if (category==="cars") {
        if (value==="absent") return "Not registered";
        if (value==="outside") return "Outside · My Vehicles";
        if (value.startsWith("garage-")) {
            const option=field.options?.find(o=>o.value===value);
            return option && option.label!=="Add to owned garage" ? option.label.replace(/^Experimental · /,"") : "In garage";
        }
    }
    if (category==="weapons" && value==="owned") return "In inventory";
    if (category==="bank") return displayMoney(value);
    if (field.kind==="choice") return field.options.find(opt=>opt.value===value)?.label || value;
    if (field.kind==="number") return Number(value).toLocaleString("en-US");
    return value;
}
function together(values, names) {
    if (!values.length) return "—";
    if (values.every(v=>v===values[0])) return values[0];
    return values.map((v,i)=>names[i]+" "+v).join(" / ");
}
function currentText(id,text) {
    $(id).textContent=text;
    $(id).classList.toggle("long",text.length>18);
}
// Model, record and compendium controls carry the model ID in their key.
// Replacement controls carry the registration link ID and stay with the slot actions.
const VehicleSpeeds = (() => {
    const decimal=new Intl.NumberFormat("en-US",{maximumFractionDigits:2});
    function value(id,data) {
        const table=data?.byModel;
        const speed=table && Object.hasOwn(table,id) ? table[id] : null;
        return Number.isFinite(speed) && speed>=0 ? speed : null;
    }
    function display(id,data=window.GTA_VI_VEHICLE_SPEEDS) {
        const speed=value(id,data),unit=typeof data?.unit==="string" ? data.unit.trim() : "";
        return speed===null ? "Speed unavailable" : decimal.format(speed)+(unit?" "+unit:"");
    }
    function compare(left,right) {
        const data=window.GTA_VI_VEHICLE_SPEEDS;
        return (value(right,data)??-1)-(value(left,data)??-1);
    }
    return {value,display,compare};
})();
function vehicleEntryGroups(fields,data) {
    const metric=typeof data?.label==="string" && data.label.trim() ? data.label.trim() : "Speed";
    const ranked=[],unknown=[],actions=[];
    for(const field of fields){
        const model=/^(?:model|record|discovery)-([0-9a-f]{8})$/i.exec(field.key)?.[1]?.toLowerCase();
        if(!model){actions.push({field,label:field.label});continue;}
        const value=VehicleSpeeds.value(model,data);
        if(value===null){
            unknown.push({field,label:field.label});continue;
        }
        const amount=VehicleSpeeds.display(model,data);
        ranked.push({field,value,label:field.label+" · "+amount});
    }
    // Stable sort keeps the native order for equal speeds, including separate
    // garage and compendium records for one model.
    ranked.sort((left,right)=>right.value-left.value);
    return [
        {label:metric+" · fastest to slowest",items:ranked},
        {label:metric+" unavailable",items:unknown},
        {label:"Slot information and actions",items:actions}
    ].filter(group=>group.items.length);
}
function fieldOptions() {
    const chosen=slots();
    const firstRows=chosen.length ? rows(chosen[0]) : [];
    const remaining=chosen.slice(1).map(s=>new Map(rows(s).map(f=>[f.key,f])));
    const common=firstRows.flatMap(first=>{
        if(!remaining.length) return [first];
        if(page==="cars" && first.key.startsWith("replace-")) return [];
        const matches=[first,...remaining.map(index=>index.get(first.key))];
        if(matches.some(f=>!f)) return [];
        const editable=matches.filter(f=>f.kind!=="info");
        if(editable.some(f=>f.kind!==editable[0].kind)) return [];
        return [editable[0] || first];
    });
    $("filter-wrap").hidden=common.length<=12;
    const term=common.length>12?$("filter").value.trim().toLowerCase():"";
    const searchKey=term.replace(/^0x/,"");
    const words=term.split(/\s+/);
    function matchesWearable(field) {
        if(page!=="wardrobe" || !field.key.startsWith("wear-")) return false;
        const records=chosen.map((slot,i)=>i===0 ? firstRows.find(row=>row.key===field.key) : remaining[i-1].get(field.key));
        const editable=records.filter(row=>row?.kind==="choice");
        // In the combined view, a garment can be worn in one slot even when
        // the shared selector does not offer it as a replacement in both.
        return editable.some(row=>row.options.some(option=>{
            if(!/^[a-f0-9]{8}$/i.test(option.value)) return false;
            const name=option.label.toLowerCase();
            if(!(searchKey && option.value.includes(searchKey)) && !words.every(word=>name.includes(word))) return false;
            return option.value===row.value || editable.every(other=>other.options.some(o=>o.value===option.value));
        }));
    }
    const fields=term?common.filter(f=>f.label.toLowerCase().includes(term) || ItemNames.previous(f).toLowerCase().includes(term) ||
        (searchKey && f.key.includes(searchKey)) || matchesWearable(f)):common;
    const menu=$("entry");
    let fastestField;
    if(page==="cars" && fields.length){
        const groups=vehicleEntryGroups(fields,window.GTA_VI_VEHICLE_SPEEDS);
        menu.replaceChildren(...groups.map(({label,items})=>{
            const group=document.createElement("optgroup");group.label=label;
            for(const entry of items)group.append(new Option(entry.label,entry.field.key));
            return group;
        }));
        const fastest=groups[0]?.items[0];
        if(fastest?.value!==undefined)fastestField=fastest.field;
    } else if (page==="skills" && fields.length) {
        fields.sort((a,b)=>Number(isFitnessLevel(b))-Number(isFitnessLevel(a)));
        const levels=document.createElement("optgroup"), capacities=document.createElement("optgroup");
        levels.label="Fitness levels (1–4)";
        capacities.label="Meter capacities";
        for (const f of fields) {
            const group=isFitnessLevel(f) ? levels : capacities;
            group.append(new Option(f.label,f.key));
        }
        menu.replaceChildren(...[levels,capacities].filter(group=>group.childElementCount));
    } else {
        const options=fields.map(f=>new Option(f.label,f.key));
        menu.replaceChildren(...(options.length?options:[new Option(loaded?"No matching entries":"Open a save first","")]));
    }
    if (fields.length && ["cars","supplies","wardrobe","weapons","loadout","secrets"].includes(page)) ItemNames.distinguish(menu);
    $("entry-title").textContent=page==="cars" && fastestField ? "Entry · fastest to slowest" : "Entry";
    const previous=remembered.get($("scope").value+":"+page);
    // A wardrobe key includes its owner. Never substitute the other player's
    // first entry when the selected garment or layer is absent from this scope.
    const missingWardrobe=page==="wardrobe" && !term && previous && !common.some(f=>f.key===previous);
    if (fields.some(f=>f.key===previous)) menu.value=previous;
    else if (missingWardrobe) {
        const choose=new Option("Previous wardrobe entry unavailable · choose an entry","");
        choose.dataset.previousKey=previous;
        choose.disabled=true;
        if(!fields.length) menu.replaceChildren();
        menu.prepend(choose);
        menu.value="";
    }
    else if (fields.length) menu.value=(fastestField || fields.find(f=>f.kind!=="info") || fields[0]).key;
    menu.disabled=busy || !fields.length || (fields.length===1 && !missingWardrobe);
}
function restriction(pairs) {
    const max=pairs.map(p=>isCapacity(p.field) && experimentalCapacities.has(address(p.slot,p.field)) ? 999 : p.field.max);
    return {min:Math.max(...pairs.map(p=>p.field.min)),max:Math.min(...max)};
}
function numberValue(raw,pairs) {
    const clean=raw.trim();
    if (!/^-?(?:\d+|\d{1,3}(?:,\d{3})+)$/.test(clean)) return null;
    const n=Number(clean.replaceAll(",",""));
    const {min,max}=restriction(pairs);
    return Number.isSafeInteger(n) && n>=min && n<=max ? String(n) : null;
}
const bulkBottles="all-message-bottles";
function bottleRows(slot) {return rows(slot).filter(f=>/^message-bottle-[1-6]$/.test(f.key));}
function draftValue(slot,field) {
    if(page==="secrets" && field.key===bulkBottles) {
        const individual=bottleRows(slot).map(f=>drafts.get(address(slot,f))?.value ?? f.value);
        if(individual.length===6) return individual.every(v=>v==="true")?"all":individual.every(v=>v==="false")?"none":"mixed";
    }
    return drafts.get(address(slot,field))?.value ?? field.value;
}
function affectedPairs(pairs) {
    if(page==="secrets" && pairs[0]?.field.key===bulkBottles) {
        return pairs.flatMap(({slot})=>bottleRows(slot).map(field=>({slot,field})));
    }
    return pairs;
}
function updateSections() {
    const counts=new Map();
    for(const draft of drafts.values()) {
        const key=draft.category;
        counts.set(key,(counts.get(key) || 0)+1);
    }
    for(const {button,label,badge,option} of sectionLinks) {
        const key=button.dataset.page, count=counts.get(key) || 0;
        const pending=count+" pending change"+(count===1?"":"s");
        button.disabled=busy;
        button.tabIndex=key===page ? 0 : -1;
        badge.hidden=!count;
        if(badge.textContent!==String(count)) badge.textContent=String(count);
        if(count) button.setAttribute("aria-description",pending+" across the open save.");
        else button.removeAttribute("aria-description");
        const text=count ? label+" · "+count+" pending" : label;
        if(option.text!==text) option.text=text;
    }
    sectionPicker.disabled=busy || !loaded;
    sectionPicker.value=page;
    $("field-section-name").textContent = sectionLinks.find(link => link.button.dataset.page === page)?.label || pages[page];
}
// The native writer bounds the combined cash total in each story slot.
// Individual limits in the report describe the original, unedited balances.
function validateCashTotals() {
    const keys = ["checking", "pocket", "stash"];
    for (const slot of loaded?.report.slots || []) {
        const values = [slot.bank, slot.pocket, slot.stash];
        const changes = keys.map(key => drafts.get(JSON.stringify([slot.id, "bank", key])));
        if (!changes.some(Boolean)) continue;
        for (const draft of changes) {
            if (draft?.cashError) {
                delete draft.cashError;
                draft.invalid = false;
            }
        }
        if (!Number.isSafeInteger(slot.total) ||
            !values.every(v => v == null || Number.isSafeInteger(v)) ||
            values.reduce((total, value) => total + (value ?? 0), 0) !== slot.total ||
            changes.some((draft, i) => draft && (draft.invalid || values[i] == null))) continue;
        const total = changes.reduce((sum, draft, i) =>
            draft ? sum + Number(draft.value) - values[i] : sum, slot.total);
        const limit = 2147483647;
        if (total <= limit) continue;
        const hint = slotNames[slot.id] + " would exceed the cash limit of " + money.format(limit) +
            ". Reduce the combined balances by " + money.format(total - limit) + ".";
        for (const [i, draft] of changes.entries()) {
            if (draft && Number(draft.value) > values[i]) {
                draft.cashError = hint;
                draft.invalid = true;
            }
        }
    }
}

function buttons() {
    validateCashTotals();
    window.SaveCloseGuard?.sync(drafts.size,busy);
    $("recovery-open").hidden=page!=="supplies" || !loaded;
    $("wardrobe-open").hidden=page!=="wardrobe" || !loaded;
    $("wardrobe-open").disabled=busy;
    $("vehicle-picker").hidden=page!=="cars" || !loaded; $("inspect-cargo").hidden=$("vehicle-picker").hidden; $("inspect-cargo").disabled=busy;
    updateStoredVehicles();
    $("workspace").inert=busy;
    $("open").disabled=busy;
    $("catalog-open").disabled=busy;
    $("add-items-open").disabled=busy || !loaded;
    $("show-profiles").disabled=busy;
    $("catalog-start").disabled=busy;
    $("trophies-start").disabled=busy;
    $("trophies-open").disabled=busy;
    $("open-actions").hidden=!loaded || $("workspace").hidden;
    $("workspace-home").disabled=$("resume-workspace").disabled=busy;
    if (loaded && !$("welcome").hidden) {
        $("welcome-source").textContent=loaded.name+(drafts.size ? " · "+drafts.size+" pending change"+(drafts.size===1?"":"s") : "");
    }
    $("open-folder").disabled=busy;
    $("start-folder").disabled=busy;
    $("start").disabled=busy;
    $("credits-open").disabled=busy;
    for(const id of ["pair-select","pair-open","pair-cancel"]) $(id).disabled=busy;
    updateSections();
    $("scope").disabled=busy || !loaded || loaded.report.slots.length<=1;
    const assembling = Boolean(loaded?.files?.length || loaded?.reference) && !drafts.size;
    $("export").textContent=assembling?"Save workspace copy…":"Save edited copy…";
    const issues=[...drafts.values()].filter(d=>d.invalid).length;
    $("export").disabled=busy || (!drafts.size && !assembling) || issues>0;
    $("review-save").disabled=busy || !drafts.size || issues>0;
    $("review-save").title=issues?"Fix the invalid changes before saving.":"Save all pending changes to a new copy.";
    $("review").querySelector(".dialog-body").inert=busy;
    $("export").title=issues ? "Correct the invalid values in Pending changes to export." : "Save a verified copy (Ctrl+S)";
    $("pending").disabled=busy || !drafts.size;
    $("saved-open").disabled=busy;
    const canExportSlots=eligibleSlots(loaded?.report).length>0;
    const canExportFiles=canExportSlots || loaded?.can_save_files;
    $("slot-zip").disabled=busy || !canExportFiles || !!drafts.size;
    $("slot-zip").title=drafts.size?"Save pending changes before exporting files.":
        canExportFiles?"Export the saved files.":"Save an edited workspace ZIP to export its files.";
    $("pending").textContent=drafts.size ? drafts.size+" pending change"+(drafts.size===1?"":"s")+(issues ? " · "+issues+" invalid" : "") : "No pending edits";
    $("pending").classList.toggle("has-drafts",drafts.size>0);
    $("pending").classList.toggle("has-issues",issues>0);
    const pairs=selected();
    const focusPairs=pairs.filter(p=>supportsProgressionSync(p.field) && p.field.kind==="number");
    const skill=focusPairs[0]?.field.key.includes("-cardio-")?"Cardio":"Focus";
    $("focus-reapply").textContent="Reapply selected "+skill+" level";
    $("focus-reapply").hidden=!focusPairs.length;
    $("focus-reapply").disabled=busy || focusPairs.every(p=>drafts.has(address(p.slot,p.field)));
    $("workout-open").hidden=page!=="skills" || !loaded;
    $("workout-open").disabled=busy;
    $("section-tools").hidden = [...$("section-tools").children].every(tool => tool.hidden);
    const active=affectedPairs(pairs).map(p=>drafts.get(address(p.slot,p.field))).filter(Boolean);
    const invalid=active.some(d=>d.invalid);
    $("revert").disabled=busy || !active.length;
    $("field-state").hidden=!active.length;
    $("field-state").textContent=invalid?"Needs correction":active.some(d=>d.experimental)?"Experimental edit queued":"Queued";
    $("field-state").classList.toggle("error",invalid);
    $("field-validation").hidden=!invalid;
    $("amount")?.setAttribute("aria-invalid",String(invalid));
    if(invalid){
        const cashErrors=[...new Set(active.map(d=>d.cashError).filter(Boolean))];
        const range=restriction(pairs.filter(p=>p.field.kind==="number"));
        $("field-validation").textContent=cashErrors.join(" ") || "Enter a whole number from "+range.min.toLocaleString("en-US")+" to "+range.max.toLocaleString("en-US")+".";
    }
}
function vehicleConflict(slot,key,value,pending=drafts) {
    const isAdd=(k,v)=>k.startsWith("model-") && (v==="outside" || v?.startsWith("garage-"));
    const isSwap=(k,v)=>k.startsWith("replace-") && v?.startsWith("model-");
    if(!isAdd(key,value) && !isSwap(key,value)) return false;
    const reserved=purchaseSlots(slot), replacements=purchaseSlots(slot,"replacement-purchase-slots");
    const model=(k,v)=>isSwap(k,v)?v:k;
    const purchase=(k,v)=>isSwap(k,v) ? replacements[k]?.[v] : (reserved[k+"@"+v] ?? reserved[k]);
    const token=purchase(key,value);
    return [...pending.values()].some(d=>(d.scope===slot.id || d.scope==="both") && d.category==="cars" && d.key!==key &&
        (isAdd(d.key,d.value) || isSwap(d.key,d.value)) &&
        (model(key,value)===model(d.key,d.value) || (token && token===purchase(d.key,d.value)) ||
         (value.startsWith("garage-") && d.value===value)));
}
function availableOutsideVehicles(slot,pending=drafts) {
    const fields=new Map((slot.sections.cars?.fields || []).map(f=>[f.key,f]));
    const offered=(fields.get("available-street-models")?.value || "").split(",").filter(Boolean);
    const tokens=purchaseSlots(slot),used=new Set(),models=new Set();
    const candidates=[];
    for(const key of offered){
        const field=fields.get(key),token=tokens[key+"@outside"] ?? tokens[key];
        if(!field || field.kind!=="choice" || field.value!=="absent" || !token || used.has(token) || models.has(key)) continue;
        if(!field.options.some(o=>o.value==="outside") || experimentalPlacement(field,"outside")) continue;
        if(pending.has(JSON.stringify([slot.id,"cars",key])) || pending.has(JSON.stringify(["both","cars",key])) || vehicleConflict(slot,key,"outside",pending)) continue;
        used.add(token);models.add(key);candidates.push({field,value:"outside"});
    }
    return candidates;
}
// The decoration copy requires an unchanged Standard ES9 on both sides when it runs.
function es9Operation(area,key,value) {
    if (value!=="owned") return;
    const m = area==="weapons" ? /^es9-jason-part-([01])$/.exec(key) :
        area==="loadout" ? /^component-([01])-362c337e-c4eef685-[a-f0-9]{8}-[a-f0-9]{8}$/.exec(key) : null;
    if (m) return {copy:area==="weapons",owner:m[1]};
}
function conflictingEs9Edit(scope,area,key,value,pending=drafts) {
    const requested=es9Operation(area,key,value);
    if (!requested) return;
    for (const draft of pending.values()) {
        if (draft.scope!==scope && draft.scope!=="both") continue;
        const existing=es9Operation(draft.category,draft.key,draft.value);
        if (existing && existing.owner===requested.owner && existing.copy!==requested.copy) return draft;
    }
}
function es9ConflictMessage(existing) {
    return "The ES9 decoration and a new component cannot be saved together in the receiving inventory. Review the pending change for "+existing.label+".";
}
// Keep all unrelated entries at their original indices. A source-inventory part
// can be added after the existing decoration has been copied from its snapshot.
function orderEs9CopyChanges(changes) {
    const ordered=changes.slice();
    for (const [index,change] of changes.entries()) {
        const operation=es9Operation(change.category,change.key,change.value);
        if (!operation?.copy) continue;
        const earlierDonorParts=[];
        for (let i=0;i<index;i++) {
            const earlier=ordered[i];
            if (earlier.scope!==change.scope) continue;
            const part=es9Operation(earlier.category,earlier.key,earlier.value);
            if (part && !part.copy && part.owner!==operation.owner) earlierDonorParts.push(i);
        }
        if (!earlierDonorParts.length) continue;
        let move=change;
        for (const i of earlierDonorParts) {
            const previous=ordered[i];
            ordered[i]=move;
            move=previous;
        }
        ordered[index]=move;
    }
    return ordered;
}
function weaponGrantId(area,key) {
    if(area==="weapons" && /^knife-[01]$/.test(key)) return key.at(-1)+"-6b992eee";
    return area==="loadout" ? key.match(/^(?:copyweapon|weapon)-([01]-[0-9a-f]{8})$/)?.[1] : undefined;
}
function weaponGrantConflict(scope,area,key,value) {
    if(value!=="owned") return false;
    const target=weaponGrantId(area,key);
    return !!target && [...drafts.values()].some(d=>d.scope===scope && d.value==="owned" &&
        (d.category!==area || d.key!==key) && weaponGrantId(d.category,d.key)===target);
}
function record(raw,pairs) {
    const field=pairs[0].field;
    const value=field.kind==="number"?numberValue(raw,pairs):raw;
    message("");
    if(pairs.length>1 && supportsProgressionSync(field) && value!==null && pairs.some(p=>p.field.value!==value)) {
        const targets=pairs.map(({slot,field})=>({slot,field,value}));
        if(!applyWorkoutChanges(workoutChanges(targets))) {
            render();
            message("This would exceed 2,048 pending fields. Save or remove other changes first.","error");
            return;
        }
        buttons();
        return;
    }
    if (page==="cars") {
        const conflict=pairs.find(p=>value!==p.field.value && vehicleConflict(p.slot,field.key,value));
        if(conflict) {
            render();
            message("A queued vehicle already uses this model or storage slot in the "+slotNames[conflict.slot.id]+". Revert that vehicle to choose this one.","error");
            return;
        }
    }
    const bulk=page==="secrets" && field.key===bulkBottles;
    if(bulk && raw==="mixed"){render();return;}
    const desired=bulk?(value==="all"?"true":"false"):value;
    const targets=affectedPairs(pairs).map(p=>{
        if(!isCapacity(p.field)) return {...p,desired};
        // A stored over-capacity value can stay unchanged with the experimental range off.
        const amount=raw.trim()===p.field.value ? p.field.value : numberValue(raw,[p]);
        return {...p,desired:amount};
    });
    const updates=targets.filter(p=>p.desired!==p.field.value && raw!=="");
    for (const target of updates) {
        const overlap=conflictingEs9Edit(target.slot.id,page,target.field.key,target.desired);
        if (overlap) { render(); message(es9ConflictMessage(overlap),"error"); return; }
    }
    const conflict=updates.find(({slot,field})=>weaponGrantConflict(slot.id,page,field.key,desired));
    if(conflict) {
        render();
        message("This weapon already has a queued grant in the "+slotNames[conflict.slot.id]+". Remove the other grant in Review changes to use this configuration.","error");
        return;
    }
    const cleared=targets.filter(p=>(p.desired===p.field.value || raw==="") && drafts.has(address(p.slot,p.field))).length;
    if(drafts.size-cleared+updates.filter(p=>!drafts.has(address(p.slot,p.field))).length>2048) {
        render();
        message("An edited copy supports up to 2,048 pending fields. Save your current changes before adding more.","error");
        return;
    }
    for (const p of targets) {
        const id=address(p.slot,p.field);
        const desired=p.desired;
        if (desired===p.field.value || raw==="") drafts.delete(id);
        else drafts.set(id,{scope:p.slot.id, category:page, key:p.field.key, value:desired??raw,
            experimental:(isCapacity(p.field) && desired!==null && Number(desired)>100) ||
                         (page==="cars" && experimentalPlacement(p.field,desired)),
            label:p.field.label, old:pretty(p.field,p.field.value), display:desired===null?raw:pretty(p.field,desired), invalid:desired===null});
    }
    const invalid=updates.filter(p=>p.desired===null);
    if(invalid.length) {
        const {min,max}=restriction(invalid);
        message("Enter a whole number from "+min.toLocaleString("en-US")+" to "+max.toLocaleString("en-US")+".","error");
    }
    $("amount").setAttribute("aria-invalid",String(invalid.length>0));
    buttons();
}
// The native inspector exposes worn-clothing selectors per inventory. Ownership
// grants and saved outfit preferences have different keys and must stay separate.
(() => {
    const dialog=$("wardrobe-dialog"), target=$("wardrobe-target"), queue=$("wardrobe-queue");
    const status=$("wardrobe-status"), body=$("wardrobe-rows");
    const owners=["Lucia","Jason"];
    let groups=new Map(), rows=[];
    const unchecked=new Set();

    function targets() {
        const result=new Map();
        for(const slot of slots()) {
            for(const field of slot.sections.wardrobe?.fields || []) {
                const key=/^wear-([01])-[a-f0-9]{8}$/.exec(field.key);
                if(!key || field.kind!=="choice" || !field.options?.some(o=>o.value==="none"))continue;
                const owner=Number(key[1]), prefix="Inventory "+(owner+1)+" · ";
                const layer=field.label.startsWith(prefix) ? field.label.slice(prefix.length) : "";
                if(!/^(?:Upper layer|Lower layer|Footwear|Headwear) \d+$/.test(layer))continue;
                const id=slot.id+"/"+owner;
                if(!result.has(id))result.set(id,{slot,name:slotNames[slot.id]+" · "+owners[owner]+" · Inventory "+(owner+1),layers:[]});
                result.get(id).layers.push({field,layer});
            }
        }
        return result;
    }
    function update() {
        const group=groups.get(target.value);
        const pairs=[];
        for(const {field,box,note} of rows) {
            const draft=drafts.get(address(group.slot,field));
            const equipped=field.value!=="none" && field.options.some(o=>o.value===field.value);
            box.disabled=Boolean(draft) || !equipped;
            if(box.disabled)box.checked=false;
            note.textContent=draft ? "Pending · "+pretty(field,draft.value,"wardrobe") :
                !equipped ? "Equipped garment unavailable" : "";
            if(box.checked)pairs.push({slot:group.slot,field});
        }
        const overLimit=drafts.size+pairs.length>2048;
        queue.disabled=busy || !pairs.length || overLimit;
        queue.textContent=pairs.length ? "Queue unequip ("+pairs.length+")" : "Queue unequip";
        status.textContent=!groups.size ? "No supported clothing layers were found in the selected save slot." :
            !group ? "Choose a save slot and character." :
            !rows.length ? "No clothing layers are flagged as equipped for "+group.name+"." :
            overLimit ? "This selection would exceed 2,048 pending fields. Save or remove other changes first." :
            rows.every(r=>r.box.disabled) ? "There are no further clothing changes to queue." :
            !pairs.length ? "Select at least one clothing layer." : "";
        status.hidden=!status.textContent;
        return pairs;
    }
    function showLayers() {
        const group=groups.get(target.value);
        rows=[];
        body.replaceChildren();
        for(const {field,layer} of group?.layers || []) {
            if(field.value==="none" && !drafts.has(address(group.slot,field)))continue;
            const tr=body.insertRow(), header=document.createElement("th");
            header.scope="row";
            const label=document.createElement("label"), box=document.createElement("input");
            const id=address(group.slot,field);
            box.type="checkbox";box.value=field.key;box.checked=!unchecked.has(id);
            box.onchange=()=>{
                if(box.checked)unchecked.delete(id);
                else unchecked.add(id);
                update();
            };
            label.append(box,layer);header.append(label);tr.append(header);
            const td=tr.insertCell(), note=document.createElement("small");
            td.append(pretty(field,field.value,"wardrobe"),note);
            rows.push({field,box,note});
        }
        $("wardrobe-table").hidden=!rows.length;
        update();
    }
    $("wardrobe-open").onclick=()=>{
        if(busy || !loaded || page!=="wardrobe")return;
        unchecked.clear();
        groups=targets();
        target.replaceChildren(...Array.from(groups,([id,group])=>new Option(group.name,id)));
        if(groups.size>1) {
            const choose=new Option("Choose a slot and character…","");
            choose.disabled=true;target.prepend(choose);target.value="";
        }
        target.disabled=!groups.size;
        showLayers();dialog.showModal();
        (target.disabled ? $("wardrobe-cancel") : target).focus();
    };
    target.onchange=showLayers;
    $("wardrobe-cancel").onclick=()=>dialog.close();
    queue.onclick=()=>{
        if(busy || !dialog.open || page!=="wardrobe")return;
        const pairs=update();
        if(queue.disabled)return;
        const name=groups.get(target.value).name;
        record("none",pairs);
        dialog.close();render();
        message("Queued "+pairs.length+" clothing "+(pairs.length===1?"layer":"layers")+" to unequip for "+name+".","success");
    };
})();
const workoutSkills = [
    {key:"strength",label:"Strength Workout"},
    {key:"cardio",label:"Cardio Workout"},
    {key:"focus",label:"Focus"},
];

function supportsProgressionSync(field) {
    return page==="skills" && /^(jason|lucia)-(cardio|focus)-level$/.test(field?.key || "");
}

// Prepare every selected slot before changing the queue.
function workoutChanges(targets) {
    const writes=new Map();
    let size=drafts.size;
    for(const {slot,field,value} of targets) {
        const id=address(slot,field), previous=drafts.get(id);
        const original=value===field.value;
        const sync=supportsProgressionSync(field);
        if(original && !sync) {
            if(previous) {writes.set(id,null);size--;}
        } else if(previous?.value!==value || previous?.invalid) {
            writes.set(id,{scope:slot.id,category:"skills",key:field.key,value,
                label:field.label,old:pretty(field,field.value,"skills"),
                display:pretty(field,value,"skills")+(original && sync?" · synchronise progression":""),invalid:false});
            if(!previous)size++;
        }
    }
    return {writes,overLimit:size>2048};
}
function applyWorkoutChanges(plan) {
    if(plan.overLimit)return false;
    for(const [id,draft] of plan.writes) {
        if(draft)drafts.set(id,draft);
        else drafts.delete(id);
    }
    return true;
}

$("focus-reapply").onclick=()=>{
    if(busy)return;
    const pairs=selected().filter(p=>supportsProgressionSync(p.field) && p.field.kind==="number");
    if(!pairs.length)return;
    const targets=pairs.map(({slot,field})=>({slot,field,value:draftValue(slot,field)}));
    if(targets.some(t=>!/^([1-4])$/.test(t.value)))return;
    if(!applyWorkoutChanges(workoutChanges(targets))) {
        message("This would exceed 2,048 pending fields. Save or remove other changes first.","error");
        return;
    }
    buttons();
    const skill=pairs[0].field.key.includes("-cardio-")?"Cardio":"Focus";
    message(skill+" progression queued. Choose Save edited copy… to export.","success");
};

function previewWorkouts() {
    const owner=$("workout-owner").value;
    const value=$("workout-level").value;
    const chosen=slots(), head=document.createElement("tr"), rows=[], targets=[];
    for(const label of ["Fitness level",...chosen.map(s=>slotNames[s.id])]) {
        const th=document.createElement("th");th.scope="col";th.textContent=label;head.append(th);
    }
    let unavailable=false;
    for(const skill of workoutSkills) {
        const row=document.createElement("tr"), title=document.createElement("th");
        title.scope="row";title.textContent=skill.label;row.append(title);
        for(const slot of chosen) {
            const field=slot.sections.skills?.fields.find(f=>f.key===owner+"-"+skill.key+"-level");
            const td=document.createElement("td");row.append(td);
            if(field?.kind!=="number" || Number(value)<field.min || Number(value)>field.max) {
                td.textContent="Unavailable";unavailable=true;continue;
            }
            const draft=drafts.get(address(slot,field));
            const current=draft?.value ?? field.value;
            td.textContent=(draft?"Queued ":"")+current+"/4";
            if(current!==value)td.textContent+=" → "+value+"/4";
            else if(!draft && supportsProgressionSync(field))td.textContent+=" · reapply";
            targets.push({slot,field,value});
        }
        rows.push(row);
    }
    $("workout-head").replaceChildren(head);$("workout-rows").replaceChildren(...rows);
    const plan=workoutChanges(targets), button=$("workout-queue");
    button.disabled=busy || !chosen.length || unavailable || plan.overLimit || !plan.writes.size;
    const status=$("workout-status");
    status.textContent=unavailable?"All three levels must be editable for this character in each selected slot.":
        plan.overLimit?"This would exceed 2,048 pending fields. Save or remove other changes first.":
        !plan.writes.size?"The requested levels are already set or queued.":"";
    status.hidden=!status.textContent;
    return plan;
}

$("workout-open").onclick=()=>{
    if(busy || !loaded || page!=="skills")return;
    const owner=$("entry").value.split("-")[0];
    $("workout-owner").value=owner==="lucia"?"lucia":"jason";
    $("workout-level").value="4";
    previewWorkouts();
    $("workout-dialog").showModal();
    $("workout-owner").focus();
};
$("workout-owner").onchange=$("workout-level").onchange=previewWorkouts;
$("workout-cancel").onclick=()=>$("workout-dialog").close();
$("workout-queue").onclick=()=>{
    if(busy || page!=="skills" || !$("workout-dialog").open)return;
    const plan=previewWorkouts();
    if($("workout-queue").disabled || !applyWorkoutChanges(plan))return;
    const owner=$("workout-owner").selectedOptions[0].text, level=$("workout-level").value;
    $("workout-dialog").close();render();
    message(owner+"’s fitness levels set to "+level+"/4 in the queue. Review changes before exporting.","success");
};

function renderProgress(chosen) {
    const head = document.createElement("tr");
    for (const label of ["Statistic", ...chosen.map(slot=>slotNames[slot.id])]) {
        const cell = document.createElement("th");
        cell.scope = "col";
        cell.textContent = label;
        head.append(cell);
    }
    $("progress-head").replaceChildren(head);
    const fields = new Map();
    for (const slot of chosen) {
        for (const field of slot.sections.progress?.fields || []) fields.set(field.key,field.label);
    }
    const records = [];
    for (const [key,label] of fields) {
        const row = document.createElement("tr");
        const heading = document.createElement("th");
        heading.scope = "row";
        heading.textContent = label;
        row.append(heading);
        for (const slot of chosen) {
            const cell = document.createElement("td");
            const field = slot.sections.progress?.fields.find(item=>item.key===key);
            cell.textContent = field?.value ?? "—";
            row.append(cell);
        }
        records.push(row);
    }
    $("progress-body").replaceChildren(...records);
    const notes = chosen.map(slot=>slot.sections.progress?.note).filter(Boolean);
    $("progress-note").textContent = [...new Set(notes)].join(" ") ||
        (records.length ? "" : "No supported progress statistics were found in this slot.");
}

function render() {
    const chosen=slots(), pairs=selected(), names=chosen.map(s=>slotNames[s.id]);
    const progress=page==="progress";
    const inventory=page==="inventories";
    const workspacePicture=$("workspace-picture");
    workspacePicture.classList.toggle("inventory-picture",inventory);
    if (!inventory && !workspacePicture.dataset.itemKey) workspacePicture.hidden=true;
    if (progress) ItemPictures.show("workspace-picture",null);
    $("entry-wrap").hidden=progress || inventory;
    $("editor-fields").hidden=progress || inventory;
    $("inventory-view").hidden=!inventory;
    if (inventory) {
        $("progress-view").hidden=true;
        $("filter-wrap").hidden=true;
        renderInventories(chosen);
        buttons();
        return;
    }
    $("progress-view").hidden=!progress;
    if (progress) {
        $("filter-wrap").hidden=true;
        renderProgress(chosen);
        buttons();
        return;
    }
    const editable=pairs.filter(p=>p.field.kind!=="info");
    const field=(editable[0] || pairs[0])?.field;
    const pictureValue = field && pairs.map(p=>draftValue(p.slot,p.field));
    const picture = (field?.key.startsWith("wear-") || field?.key.startsWith("replace-")) && pictureValue.some(v=>v!==pictureValue[0])
        ? null : ItemPictures.fieldIdentity(page,field,pictureValue?.[0]);
    ItemPictures.show("workspace-picture",picture);
    const titles={skills:"Fitness levels and meter capacities",loadout:"Weapon or attachment",wardrobe:"Garment or outfit",supplies:"Food, drink, tool or loot",bank:"Account balance",cars:"Vehicle",weapons:"Weapon or ammunition",secrets:"Secret or collectible"};
    $("current-label").textContent=field?.label || titles[page];
    currentText("current",together(pairs.map(p=>pretty(p.field,p.field.value)),names));
    renderBankSummary(page==="bank" ? chosen : [], field?.key);
    const sharedChoice=field?.kind==="choice" ? choices(editable) : [];
    const range=field?.kind==="number" ? restriction(editable) : null;
    const incompatible=Boolean(field?.kind==="choice" && !sharedChoice.length || range && range.min>range.max);
    const capacity=isCapacity(field);
    const level=isFitnessLevel(field) && field.kind==="number";
    $("capacity-options").hidden=!capacity;
    const optIn=$("capacity-experimental");
    const enabled=capacity ? editable.filter(p=>experimentalCapacities.has(address(p.slot,p.field))).length : 0;
    optIn.checked=enabled>0 && enabled===editable.length;
    optIn.indeterminate=enabled>0 && enabled<editable.length;
    optIn.disabled=busy || !capacity;
    $("edit-area").hidden=!field || field.kind==="info" || incompatible;
    const bankLabels={checking:"New checking balance","family-savings":"New Family Savings balance",pocket:"Jason’s new pocket cash balance",stash:"New stash cash balance"};
    $("edit-label").textContent=page==="bank"?(bankLabels[field?.key] || "New balance"):page==="cars"?(field?.key.startsWith("replace-")?"Replacement model":"Placement"):level?"New fitness level":capacity?"New capacity (0–"+range.max+")":field?.kind==="number"?"New quantity":"Set to";
    const problems=chosen.map(s=>s.sections[page]?.note).filter(Boolean);
    $("detail").textContent=field?.detail || problems[0] || ($("filter").value.trim()?"No entries match this filter.":!loaded?"Open a GTA VI save to see its entries.":chosen.length>1?"Choose an individual save slot to see entries specific to it.":"No supported entries were identified in this slot.");
    if (page==="wardrobe" && !field && $("entry").selectedOptions[0]?.dataset.previousKey) {
        $("detail").textContent="Your previous wardrobe entry is unavailable in this selection. Choose another entry or return to its save slot.";
    }
    if(capacity && editable.some(p=>Number(p.field.value)>100))
        $("detail").textContent+=" This save already has an experimental value. Enter 0–100 to restore the standard range.";
    if(optIn.indeterminate)
        $("detail").textContent+=" Only some selected slots allow experimental values. Select the checkbox to enable 101–999 in all selected slots for this skill.";
    if(supportsProgressionSync(field) && editable.length) {
        const skill=field.key.includes("-cardio-")?"Cardio":"Focus";
        $("detail").textContent="Sets the "+skill+" level on the in-game phone. Changing the workout level resets its progress points to zero. Reapplying the same level also resets those points if its level-up counter needs repair. To repair an older export that already shows the desired level, choose Reapply selected "+skill+" level.";
    }
    if (page==="bank") {
        if (field?.key==="pocket") {
            $("detail").append(" For Lucia’s wallet or to compare both characters, choose Characters at the top of this window.");
        }
        if (field && editable.length===0) $("detail").prepend("Read only. ");
        if (chosen.length===1 && field && problems.length) $("detail").append(" "+problems[0]);
        if (chosen.length>1) {
            const accounts=chosen.map(s=>s.sections.bank?.fields || []);
            const uniqueKeys=new Set(accounts.flatMap(fields=>fields.map(f=>f.key)));
            if (accounts.some(fields=>fields.length<uniqueKeys.size))
                $("detail").append(" Choose an individual save slot for accounts specific to it.");
        }
    }
    if (editable.length && editable.length<pairs.length) {
        $("detail").textContent+=" This edit applies to "+editable.map(p=>slotNames[p.slot.id]).join(" and ")+".";
    }
    if (incompatible) $("detail").textContent+=" Choose one save slot to edit this entry. The selected slots have no shared value.";
    if (field && field.kind!=="info" && !incompatible) {
        const values=editable.map(p=>draftValue(p.slot,p.field));
        const same=values.every(v=>v===values[0]);
        const useSelect=field.kind==="choice" || level;
        const input=document.createElement(useSelect?"select":"input");
        input.id="amount";
        input.setAttribute("aria-describedby",capacity?"current-label field-validation capacity-help detail":"field-validation detail");
        if (useSelect) {
            if (!same) {
                const mixed=new Option("Different values in selected slots",""); mixed.disabled=true;input.add(mixed);
            }
            if (level) {
                for (let n=range.min; n<=range.max; n++) input.add(new Option(pretty(field,String(n)),String(n)));
            } else {
                if(page==="cars" && field.key.startsWith("replace-")){
                    const current=sharedChoice.find(opt=>opt.value===field.value);
                    const targets=sharedChoice.filter(opt=>opt!==current);
                    targets.sort((a,b)=>VehicleSpeeds.compare(a.value.slice(6),b.value.slice(6)));
                    if(current) input.add(new Option(current.label,current.value));
                    for(const opt of targets) input.add(new Option(opt.label+" · "+VehicleSpeeds.display(opt.value.slice(6)),opt.value));
                }else for(const opt of sharedChoice) input.add(new Option(opt.label,opt.value));
                ItemNames.distinguish(input);
            }
        } else {
            input.type="text";input.inputMode="numeric";input.autocomplete="off";
            input.placeholder=same?"Enter a whole number":"Different values in selected slots";
        }
        if (same && field.kind==="choice" && ![...input.options].some(o=>o.value===values[0])) {
            const current=new Option(values[0]==="mixed"?"Individually marked":pretty(field,values[0]),values[0]);current.disabled=true;input.add(current,0);
        }
        input.value=same?values[0]:"";
        input.disabled=busy;
        input.setAttribute("aria-invalid",String(pairs.some(p=>drafts.get(address(p.slot,p.field))?.invalid)));
        input.addEventListener(useSelect?"change":"input",()=>{
            record(input.value,editable);
            if((page==="wardrobe" && field.key.startsWith("wear-")) || (page==="cars" && field.key.startsWith("replace-"))) ItemPictures.show("workspace-picture",ItemPictures.fieldIdentity(page,field,draftValue(editable[0].slot,editable[0].field)));
        });
        $("control").replaceChildren(input);
    }
    buttons();
}
function refresh() { fieldOptions(); render(); }
$("capacity-experimental").onchange=event=>{
    if(busy) return;
    message("");
    const enable=event.target.checked;
    for(const pair of selected().filter(p=>isCapacity(p.field))) {
        const id=address(pair.slot,pair.field);
        if(enable) experimentalCapacities.add(id);
        else experimentalCapacities.delete(id);
        const draft=drafts.get(id);
        if(draft) record(draft.value,[pair]);
    }
    render();
};
function showWorkspace() {
    document.querySelector("main").classList.add("is-editing");
    $("welcome").hidden=true;
    $("workspace").hidden=false;
}
function focusWorkspaceSection() {
    if ($("workspace").hidden || activeEditorDialog()) return;
    const active = document.activeElement;
    if (active && active.closest(".section-rail") && active.getClientRects().length) return;
    const button = sectionButtons.find(button => button.dataset.page === page);
    const target = button?.getClientRects().length ? button : sectionPicker;
    target.focus({preventScroll:true});
}
document.addEventListener("editor-save-opened", focusWorkspaceSection);
function load(file, keepView=false, exportRows) {
    let activeScope=keepView ? $("scope").value : null;
    const entry=$("entry").value || $("entry").selectedOptions[0]?.dataset.previousKey;
    if(keepView && entry) remembered.set(activeScope+":"+page,entry);
    if(keepView && !loaded.report.zipped && !file.report.zipped &&
       loaded.report.slots.length===1 && file.report.slots.length===1 && activeScope===loaded.report.slots[0].id) {
        const next=file.report.slots[0].id;
        if(next!==activeScope) {
            // The native reader identifies loose files by filename. A renamed
            // export still contains this same story and its previously viewed entries.
            for(const section of Object.keys(pages)) {
                const key=activeScope+":"+section;
                if(remembered.has(key)) {
                    remembered.set(next+":"+section,remembered.get(key));
                    remembered.delete(key);
                }
            }
            activeScope=next;
        }
    }
    // The full editor's native pocket account belongs to Jason. Attach its
    // owner at load so the selector, pending changes and export receipts agree.
    for (const slot of file.report.slots) {
        const pocket=slot.sections.bank?.fields.find(field=>field.key==="pocket");
        if (pocket) pocket.label="Jason’s pocket cash";
    }
    ItemNames.applyReport(file.report);
    VehicleDestinations.apply(file.report);
    loaded=file;
    SavedChanges.select(file.report.fingerprint,file.name,exportRows);
    $("platform-title").textContent=file.report.title_id || "Story save";
    drafts.clear();
    experimentalCapacities.clear();
    if (!keepView) {remembered.clear();$("filter").value="";}
    showWorkspace();
    $("show-profiles").hidden=!file.report.profiles?.length;
    $("source-name").textContent=file.name; $("source-name").title=file.name;
    const files=file.files || [];
    $("source-format").hidden=!files.length && !file.reference;
    $("selected-files").textContent=files.join(" · ");
    $("matched-reference").textContent=file.reference?"Matched reference · "+file.reference:"";
    const opts=file.report.slots.map(s=>new Option(slotNames[s.id],s.id));
    if (opts.length>1) opts.push(new Option(slotNames.both,"both"));
    $("scope").replaceChildren(...opts);
    if(opts.some(o=>o.value===activeScope)) $("scope").value=activeScope;
    const chosen=slots();
    const available=key=>chosen.some(slot=>key==="inventories"
        ? slot.inventories?.some(inv=>inv.gear.length || inv.ammo.length)
        : slot.sections[key]?.fields.length>0);
    if(!keepView && !available(page)) {
        const next=["inventories","bank","skills","cars","weapons","wardrobe","supplies","loadout","secrets","progress"].find(available);
        if(next) page=next;
    }
    for(const tab of $("tabs").querySelectorAll("button")) tab.setAttribute("aria-pressed",String(tab.dataset.page===page));
    refresh();
    document.dispatchEvent(new Event("editor-save-loaded"));
}
function showProfileFiles(profiles) {
    const panels=profiles.map(profile=>{
        const section=document.createElement("section"), heading=document.createElement("h3"), summary=document.createElement("p");
        heading.textContent=profile.name;summary.className="detail";
        summary.textContent=profile.kind+" · "+profile.bytes.toLocaleString("en-US")+" bytes";
        section.append(heading,summary);
        const groups=new Map();
        for(const detail of profile.details){
            if(!groups.has(detail.group)) groups.set(detail.group,[]);
            groups.get(detail.group).push(detail);
        }
        for(const [group,details] of groups){
            const sub=document.createElement("h4"),list=document.createElement("dl");
            sub.textContent=group;
            for(const detail of details){
                const term=document.createElement("dt"),value=document.createElement("dd");
                term.textContent=detail.label;value.textContent=detail.value;list.append(term,value);
            }
            section.append(sub,list);
        }
        return section;
    });
    $("profile-reports").replaceChildren(...panels);
    $("profile-dialog").showModal();$("profile-reports").scrollTop=0;$("profile-close").focus();
}
$("show-profiles").onclick=()=>{if(loaded?.report.profiles?.length) showProfileFiles(loaded.report.profiles);};
$("profile-close").onclick=()=>$("profile-dialog").close();
$("credits-open").onclick=()=>{
    const frame=$("credits-frame");
    if (!frame.hasAttribute("src")) frame.src="credits.html";
    $("credits-dialog").showModal();
    $("credits-close").focus();
};
$("credits-close").onclick=()=>$("credits-dialog").close();
$("credits-dialog").addEventListener("close",()=>$("credits-open").focus());
$("credits-frame").addEventListener("load",()=>{
    $("credits-frame").contentDocument?.addEventListener("keydown",event=>{
        if(event.key==="Escape" && $("credits-dialog").open) {
            event.preventDefault();
            $("credits-dialog").close();
        }
    });
});
function finishOpen(opened) {
    busy = false;
    refresh();
    if (opened) document.dispatchEvent(new Event("editor-save-opened"));
}
async function openFile(folder=false) {
    if(busy) return;
    let opened = false;
    busy=true;buttons();
    try {
        const file=await window.__TAURI__.core.invoke("open_save",{folder});
        if (file?.profiles) {
            showProfileFiles(file.profiles);
        } else if (file?.packed_name) {
            $("packed-name").textContent=file.packed_name;
            $("pair-status").textContent=file.reason || "";
            if (!$("pair-dialog").open) $("pair-dialog").showModal();
        } else if (file) {
            if ($("pair-dialog").open) $("pair-dialog").close();
            load(file);message("");
            opened = true;
        }
    } catch(e) {
        if ($("pair-dialog").open) $("pair-status").textContent=String(e);
        else {
            message(String(e),"error");
            document.dispatchEvent(new CustomEvent("editor-open-error",{detail:String(e)}));
        }
    }
    finally {finishOpen(opened);}
}
async function pairReference() {
    if (busy) return;
    let opened = false;
    busy=true;
    buttons();
    try {
        const file=await window.__TAURI__.core.invoke("pair_reference");
        if (file) {
            $("pair-dialog").close();
            load(file);
            opened = true;
            message("Story slots matched. Save edited copy exports a decoded workspace.","success");
        }
    } catch(e) {$("pair-status").textContent=String(e);}
    finally {finishOpen(opened);}
}
$("pair-select").onclick=pairReference;
$("pair-open").onclick=()=>openFile();
$("pair-cancel").onclick=()=>$("pair-dialog").close();
$("pair-dialog").addEventListener("cancel",event=>{if(busy)event.preventDefault();});

async function exportFile() {
    if (busy || $("export").disabled) return;
    const fromReview=$("review").open;
    const requested=[...drafts.values()];
    const changes=orderEs9CopyChanges(requested).map(({scope,category,key,value,experimental})=>
        experimental ? {scope,category,key,value,experimental:true} : {scope,category,key,value});
    busy=true;refresh();message("Choose a new filename for the edited copy…");
    if (fromReview) {
        $("review-status").textContent="Choose a new filename for the edited copy…";
        $("review-status").classList.remove("error");
    }
    try {
        const out=await window.__TAURI__.core.invoke("export_save",{changes,fingerprint:loaded.report.fingerprint});
        if (out) {
            if (fromReview) {
                $("review").close("exported");
                if ($("catalog-dialog").open) $("catalog-dialog").close();
            }
            const prior=loaded;
            ItemNames.applyReport(out.report);
            const results=SavedChanges.record(out,prior.report,requested);
            const unconfirmed=results.filter(row=>!row.confirmed);
            VehicleDestinations.carryVerified(prior.report,out.report);
            load({name:out.path.split(/[\\/]/).pop(),report:out.report,can_save_files:out.report.zipped},true,results.length ? results : undefined);
            const outcome=unconfirmed.length ? "Check export results. "+unconfirmed.length+" of "+results.length+" requested field values could not be confirmed in the reopened copy." :
                out.report.changed?.length ? "Verified and opened the edited copy." : "Verified the copy. No story slot changed.";
            message(outcome+" Saved to "+out.path,unconfirmed.length?"error":"success");
            if(out.report.zipped) showSlotReview(true,requested,unconfirmed);
            document.dispatchEvent(new CustomEvent("editor-copy-exported",{detail:{prior,requested}}));
        } else message("Export cancelled. Your pending changes are still here.");
    } catch(e) {message(String(e),"error");}
    finally {
        busy=false;refresh();
        if (fromReview && $("review").open) {
            $("review-status").textContent=$("message").textContent;
            $("review-status").classList.toggle("error",$("message").classList.contains("error"));
            $("review-save").focus();
        }
    }
}
function displayMoney(value) {
    if (typeof value==="string" && /^\d+$/.test(value)) value=Number(value);
    return Number.isSafeInteger(value) && value>=0 ? money.format(value) : "Unavailable";
}
function renderBankSummary(chosen, selectedKey) {
    const summary=$("bank-balances");
    const names=chosen.map(slot=>slotNames[slot.id]);
    const cells=[];
    for (const account of bankReadings) {
        if (account.key===selectedKey) continue;
        const values=chosen.map(account.value);
        if (!values.some(value=>value!=null)) continue;
        const label=document.createElement("dt"), reading=document.createElement("dd");
        label.textContent=account.label;
        reading.textContent=together(values.map(displayMoney),names);
        cells.push(label,reading);
    }
    summary.replaceChildren(...cells);
    summary.hidden=!cells.length;
}
function eligibleSlots(report) {
    return report?.zipped ? report.slots.filter(slot=>slot.can_export_slot) : [];
}
function showSlotReview(afterExport,requested=[],unconfirmed=[]) {
    const report=loaded?.report;
    if (!report?.zipped) return;
    const changed=new Set(report.changed || []);
    $("slot-title").textContent=afterExport ? (changed.size ? "Edited copy verified" : "Copy verified · no story slot changed") : "Export saved files";
    if(unconfirmed.length) $("slot-title").textContent="Exported copy needs review";
    $("slot-status").classList.toggle("error",unconfirmed.length>0);
    $("slot-status").textContent=unconfirmed.length ? "Open Export results to see the requested and reopened values." : "";
    $("loose-export").hidden=!loaded.can_save_files;
    const storySlots=report.slots;
    $("slot-description").hidden=!storySlots.some(slot=>slot.can_export_slot);
    $("slot-table").hidden=!storySlots.length;
    const showBalances=!afterExport || requested.some(d=>d.category==="bank");
    const balances=showBalances ? bankReadings.filter(account=>account.key!=="total" && storySlots.some(s=>account.value(s)!=null)) : [];
    $("slot-columns").replaceChildren(...["Slot",...(afterExport?["Result"]:[]),...balances.map(column=>column.label),"Export"].map(label=>{
        const th=document.createElement("th");th.scope="col";th.textContent=label;return th;
    }));
    const rows=storySlots.map(slot=>{
        const tr=document.createElement("tr");
        const slotResult=(changed.has(slot.id)?"Changed":"Unchanged")+(unconfirmed.some(row=>row.slot===slot.id)?" · Check results":"");
        for(const cell of [slotNames[slot.id],...(afterExport?[slotResult]:[]),...balances.map(column=>displayMoney(column.value(slot)))]) {
            const td=document.createElement("td");td.textContent=cell;tr.append(td);
        }
        const td=document.createElement("td");
        if(!slot.can_export_slot) {
            td.textContent=slot.slot_export_issue || "Companion files unavailable";
            td.className="detail";tr.append(td);return tr;
        }
        const btn=document.createElement("button");btn.textContent="Save ZIP…";
        btn.setAttribute("aria-label","Save "+slotNames[slot.id]+" ZIP");
        btn.onclick=()=>saveSlotZip(slot.id);
        td.append(btn);tr.append(td);return tr;
    });
    $("slot-rows").replaceChildren(...rows);$("slot-review").showModal();
}
async function saveLooseFiles() {
    if (busy || drafts.size || !loaded?.can_save_files) return;
    const status=$("slot-status");
    busy=true;buttons();
    for(const b of $("slot-review").querySelectorAll("button")) b.disabled=true;
    status.className="";status.textContent="Choose where to create the new folder…";
    try {
        const path=await window.__TAURI__.core.invoke("save_loose_directory",{fingerprint:loaded.report.fingerprint});
        status.textContent=path?"Save files written to "+path:"Cancelled.";
    } catch(e) {status.textContent=String(e);status.className="error";}
    finally {
        busy=false;buttons();
        for(const b of $("slot-review").querySelectorAll("button")) b.disabled=false;
    }
}
$("save-loose").onclick=saveLooseFiles;
async function saveSlotZip(slot) {
    if (busy || drafts.size) return;
    const status=$("slot-status");
    busy=true;buttons();
    for(const b of $("slot-review").querySelectorAll("button")) b.disabled=true;
    status.className="";status.textContent="Choose a new ZIP filename…";
    try {
        const out=await window.__TAURI__.core.invoke("save_slot_zip",{slot,fingerprint:loaded.report.fingerprint});
        if(!out){status.textContent="Cancelled.";return;}
        SavedChanges.recordSlot(out,loaded.report.fingerprint,slot);
        VehicleDestinations.carryVerified(loaded.report,out.report,slot);
        const saved=out.report.slots[0];
        const balance=saved.bank==null?"":" Checking "+displayMoney(saved.bank)+".";
        status.textContent=slotNames[saved.id]+" ZIP verified."+balance+" Saved to "+out.path;
    } catch(e) {status.textContent=String(e);status.className="error";}
    finally {
        busy=false;buttons();
        for(const b of $("slot-review").querySelectorAll("button")) b.disabled=false;
    }
}
$("slot-review").addEventListener("cancel",e=>{if(busy)e.preventDefault();});
$("slot-zip").onclick=()=>showSlotReview(false);
$("slot-close").onclick=()=>$("slot-review").close();
function review(mode) {
    reviewMode=mode;
    const opening=mode==="open" || mode==="folder";
    $("review-title").textContent=opening?"Open other saves?":"Pending changes";
    $("discard").textContent=mode==="folder"?"Choose folder…":opening?"Choose files…":"Discard changes";
    $("review-open-note").hidden=!opening;
    $("review-save").hidden=opening;
    $("review-status").textContent="";
    $("close-review").textContent=opening?"Keep editing":"Close";
    $("review").returnValue="";
    $("review-search").value="";
    $("review-invalid").checked=false;
    $("review-search-wrap").hidden=drafts.size<6;
    drawReview();
    if(!$("review").open) $("review").showModal();
    ($("review-search-wrap").hidden ? $("close-review") : $("review-search")).focus();
}
function drawReview() {
    const opening=reviewMode==="open" || reviewMode==="folder";
    const search=$("review-search").value.trim().toLowerCase();
    const invalidCount=[...drafts.values()].filter(d=>d.invalid).length;
    $("review-invalid-wrap").hidden=opening || !invalidCount;
    if ($("review-invalid-wrap").hidden) $("review-invalid").checked=false;
    const onlyInvalid=$("review-invalid").checked;
    const items=[], matchingKeys=[];
    for(const d of drafts.values()){
        if(onlyInvalid && !d.invalid) continue;
        const context=slotNames[d.scope]+" · "+pages[d.category]+(d.experimental ? (d.category==="cars" ? " · Experimental garage placement" : " · Experimental capacity") : "");
        if(search && ![d.label,d.key,context,d.old,d.display,d.invalid?"invalid":""].some(value=>String(value).toLowerCase().includes(search))) continue;
        const li=document.createElement("li"), info=document.createElement("div");
        const title=document.createElement("strong"), scope=document.createElement("small"), change=document.createElement("span");
        title.textContent=d.label;
        scope.textContent=context;
        change.className="review-value";change.textContent=d.old+" → "+d.display+(d.invalid?" (invalid)":"");
        if(d.invalid) change.classList.add("error");
        if(d.cashError) change.textContent=d.old+" → "+d.display+" · "+d.cashError;
        info.append(scope,title,change);li.append(info);
        if(!opening) {
            const tab=$("tabs").querySelector('[data-page="'+d.category+'"]');
            if(tab || d.trophyName) {
                const edit=document.createElement("button");edit.type="button";edit.textContent=d.invalid?"Fix value":"Edit";
                edit.setAttribute("aria-label",edit.textContent+" · "+d.label+" · "+slotNames[d.scope]);
                edit.onclick=()=>{
                    $("review").close("edit-field");
                    if ($("catalog-dialog").open) $("catalog-dialog").close();
                    if(d.trophyName) {
                        document.dispatchEvent(new CustomEvent("show-trophy-tracker",{detail:{name:d.trophyName,slot:d.scope,field:d.key}}));
                    } else {
                        $("scope").value=d.scope;remembered.set(d.scope+":"+d.category,d.key);
                        tab.click();
                        $("amount")?.focus();
                    }
                };
                li.append(edit);
            }
            const remove=document.createElement("button");
            remove.textContent="Remove"; remove.type="button"; remove.className="remove-draft";
            remove.setAttribute("aria-label","Remove "+d.label+" from "+slotNames[d.scope]);
            remove.onclick=()=>{
                const position=items.indexOf(li);
                const id=JSON.stringify([d.scope,d.category,d.key]);
                drafts.delete(id);
                experimentalCapacities.delete(id);
                refresh();
                if(!drafts.size){$("review").close();return;}
                drawReview();
                const remaining=$("changes-list").children;
                (remaining[Math.min(position,remaining.length-1)]?.querySelector(".remove-draft") || $("review-search")).focus();
            };
            li.append(remove);
        }
        matchingKeys.push(JSON.stringify([d.scope,d.category,d.key]));
        items.push(li);
    }
    const matching=$("review-remove-matching");
    matching.hidden=opening || !matchingKeys.length || matchingKeys.length===drafts.size;
    if(!matching.hidden) {
        matching.textContent="Remove "+matchingKeys.length+" matching";
        matching.setAttribute("aria-label",matching.textContent+" pending change"+(matchingKeys.length===1?"":"s"));
        matching.onclick=()=>{
            if(busy)return;
            for(const key of matchingKeys) {
                drafts.delete(key);
                experimentalCapacities.delete(key);
            }
            refresh();drawReview();
            const focus=$("review-search-wrap").hidden ? $("close-review") : $("review-search");
            focus.focus();
        };
    } else matching.onclick=null;
    if(!opening) $("discard").textContent="Discard all "+drafts.size+" change"+(drafts.size===1?"":"s");
    $("changes-list").replaceChildren(...items);
    $("review-empty").hidden=items.length>0;
    $("review-count").textContent=(search || onlyInvalid ? items.length+" of "+drafts.size : drafts.size)+" pending change"+(drafts.size===1?"":"s")+(invalidCount?" · "+invalidCount+" invalid":"");
    $("review-save").textContent=items.length<drafts.size ? "Save all "+drafts.size+" change"+(drafts.size===1?"":"s")+"…" : "Save edited copy…";
}
$("review-search").oninput=drawReview;
$("review-invalid").onchange=drawReview;
$("review").addEventListener("cancel",event=>{if(busy)event.preventDefault();});
$("review-save").onclick=exportFile;

$("open").onclick=()=>drafts.size?review("open"):openFile();
$("open-folder").onclick=()=>drafts.size?review("folder"):openFile(true);
$("start").onclick=$("open").onclick;
$("start-folder").onclick=$("open-folder").onclick;
$("workspace-home").onclick=()=>{
    if(busy || !loaded) return;
    document.querySelector("main").classList.remove("is-editing");
    $("workspace").hidden=true;$("welcome").hidden=false;
    $("welcome-heading").textContent="Your story save.";
    $("resume-workspace").hidden=false;
    $("start").classList.remove("primary");
    message("");buttons();$("resume-workspace").focus();
};
$("resume-workspace").onclick=()=>{
    if(busy || !loaded) return;
    showWorkspace();buttons();focusWorkspaceSection();
};
$("export").onclick=exportFile;
$("pending").onclick=()=>review("review");
$("close-review").onclick=()=>$("review").close();
$("discard").onclick=()=>{
    $("review").close();
    if (reviewMode==="open" || reviewMode==="folder") {openFile(reviewMode==="folder");return;}
    drafts.clear();experimentalCapacities.clear();message("");refresh();
};
$("scope").onchange=()=>{
    const key=$("entry").value || $("entry").selectedOptions[0]?.dataset.previousKey;
    if(key && (page==="wardrobe" || (page==="skills" && slots().every(slot=>rows(slot).some(field=>field.key===key))))) {
        remembered.set($("scope").value+":"+page,key);
    }
    $("filter").value="";message("");refresh();
};
$("filter").oninput=()=>{message("");refresh();};
$("entry").onchange=()=>{remembered.set($("scope").value+":"+page,$("entry").value);message("");render();};
$("revert").onclick=()=>{
    for(const p of affectedPairs(selected())) {
        const id=address(p.slot,p.field);
        drafts.delete(id);experimentalCapacities.delete(id);
    }
    message("");render();
};
for(const tab of $("tabs").querySelectorAll("button")) {
    tab.onclick=()=>{
        if(loaded && $("workspace").hidden) showWorkspace();
        page=tab.dataset.page; $("filter").value="";
        for(const other of $("tabs").querySelectorAll("button"))other.setAttribute("aria-pressed",String(other===tab));
        message("");refresh();$("workspace").querySelector(".panel").scrollTop=0;
    };
    tab.onkeydown=event=>{
        if(!["ArrowLeft","ArrowRight","ArrowUp","ArrowDown","Home","End"].includes(event.key)) return;
        event.preventDefault();
        const options=[...$("tabs").querySelectorAll("button")],index=options.indexOf(tab);
        const next=event.key==="Home"?0:event.key==="End"?options.length-1:(index+(["ArrowLeft","ArrowUp"].includes(event.key)?-1:1)+options.length)%options.length;
        options[next].focus();options[next].click();
    };
}
// The menu trigger remains the return target when a chosen command opens a dialog.
const workspaceMenus = [...document.querySelectorAll("details.file-menu")];
for (const menu of workspaceMenus) {
    menu.addEventListener("click", event => {
        const button = event.target.closest("button");
        if (!button || !menu.open) return;
        const trigger = menu.querySelector("summary");
        const dialog = $(button.getAttribute("aria-controls"));
        menu.open = false;
        trigger.focus();
        if (dialog) queueMicrotask(() => {
            if (!dialog.open) return;
            const observer = new MutationObserver(() => {
                if (dialog.open) return;
                observer.disconnect();
                const active = document.activeElement;
                if (!activeEditorDialog() && trigger.getClientRects().length &&
                    (!active || active === document.body || !active.getClientRects().length)) trigger.focus();
            });
            observer.observe(dialog, {attributes:true, attributeFilter:["open"]});
        });
    }, true);
}
function closeOtherMenus(event) {
    for (const menu of workspaceMenus) {
        if (menu.open && !menu.contains(event.target)) menu.open = false;
    }
}
document.addEventListener("pointerdown", closeOtherMenus);
document.addEventListener("focusin", closeOtherMenus);
const dialogSearchFields = {
    "catalog-dialog": "catalog-search",
    "add-items": "add-search",
    "trophy-dialog": "trophy-search",
    "review": "review-search",
    "saved-changes": "saved-filter",
    "single-characters": "single-filter"
};
function activeEditorDialog() {
    return document.activeElement?.closest("dialog[open]") || document.querySelector("dialog[open]");
}
document.addEventListener("keydown", event => {
    if (event.defaultPrevented || event.isComposing || event.repeat) return;
    if (event.key === "Escape") {
        const menu = workspaceMenus.find(menu => menu.open);
        if (menu) {
            menu.open = false;
            menu.querySelector("summary").focus();
            event.preventDefault();
        }
        return;
    }
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    const key = event.key.toLowerCase();
    if (key !== "o" && key !== "f") return;
    const dialog = activeEditorDialog();
    if (key === "o" && !dialog) {
        const open = $($("workspace").hidden ? "start" : "open");
        if (!open.disabled) {
            event.preventDefault();
            for (const menu of workspaceMenus) menu.open = false;
            open.click();
        }
    } else if (key === "f") {
        let id = dialog ? dialogSearchFields[dialog.id] : "filter";
        if (!dialog && $("garage-query").getClientRects().length) id = "garage-query";
        const field = id && $(id);
        if (field && !field.disabled && !$("workspace").inert && field.getClientRects().length) {
            event.preventDefault();
            field.focus();
            field.select();
        }
    }
});
document.addEventListener("keydown",event=>{
    if(event.isComposing || event.defaultPrevented) return;
    if((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase()==="s") {
        const activeDialog=activeEditorDialog();
        if(!loaded || (activeDialog ? activeDialog!==$("review") || reviewMode!=="review" : $("workspace").hidden)) return;
        event.preventDefault();
        if(busy || event.repeat) return;
        if([...drafts.values()].some(d=>d.invalid)) {
            if(!$("review").open) review("review");
            $("review-search").value="";$("review-invalid").checked=true;drawReview();
            $("changes-list").querySelector("button")?.focus();
        } else exportFile();
        return;
    }
    if(event.key==="Enter" && !event.repeat && document.activeElement?.id==="amount" && document.activeElement.tagName==="INPUT") exportFile();
});
refresh();

;
(() => {
    "use strict";
    const [endpoint, token] = globalThis.__gtaOneSettings;
    delete globalThis.__gtaOneSettings;
    let serial = 0;
    window.singleEditorRequest = async request => {
        const id = ++serial;
        let response;
        try {
            response = await fetch(endpoint + "/editor", {
                method: "POST", credentials: "omit", cache: "no-store", redirect: "error",
                headers: {"Authorization": "Bearer " + token, "Content-Type": "application/json"},
                body: JSON.stringify({...request, id})
            });
        } catch {
            throw Error("The local editor session could not be reached. Close and reopen the editor.");
        }
        if (!response.ok) throw Error(response.status === 409 ? "Finish the open file dialog first." : "Windows could not complete the local editor request (" + response.status + ").");
        const reply = await response.json();
        if (reply.id !== id) throw Error("The local session returned an unexpected reply.");
        if (!reply.ok) throw Error(reply.error || "The local editor could not complete the action.");
        return reply.result;
    };
})();

;
;(() => {
    "use strict";

    // These tools share the editor window and its close confirmation. File paths,
    // dialog selection and verified writes are owned by the native bridge.
    const id = name => document.getElementById("single-"+name);
    const people = ["Jason", "Lucia"];
    let doc = null, group = "", filter = "", clothesOwner = "Lucia";
    let working = false, editTarget = null;
    const pending = new Map();
    window.hasPendingVehicleExportConflict = () => Boolean(busy || working || drafts.size || pending.size);
    const descriptions = new Map();
    let preview = [], reviewChecked = false;

    function el(tag, text, css) {
        const node = document.createElement(tag);
        if (text !== undefined) node.textContent = text;
        if (css) node.className = css;
        return node;
    }
    function button(text, action, css) {
        const b = el("button", text, css);
        b.type = "button";
        b.onclick = action;
        return b;
    }
    function status(node, text, error=false) {
        node.textContent = text || "";
        node.classList.toggle("single-error",error);
    }
    function dialog(name, title, content, small=false) {
        const dlg = el("dialog",undefined,"single-tool"+(small ? " single-small" : ""));
        dlg.id = "single-"+name;
        dlg.setAttribute("aria-labelledby","single-"+name+"-title");
        // Only static application markup is parsed. File and field values go through textContent.
        dlg.innerHTML = '<div class="single-body"><div class="single-toolbar"><h2 id="single-'+name+'-title"></h2><button type="button" data-close>Close</button></div>'+content+'<p class="single-status" data-status role="status" aria-live="polite"></p></div>';
        dlg.querySelector("h2").textContent = title;
        dlg.querySelector("[data-close]").onclick = () => { if(!working) dlg.close(); };
        dlg.addEventListener("cancel",event=>{ if(working) event.preventDefault(); });
        document.body.append(dlg);
        return dlg;
    }
    const vehicleGroup = "Vehicle storage";
    const chars = dialog("characters","Characters",`
      <div class="single-source"><strong id="single-file">Open a decoded save to edit Jason and Lucia.</strong><button type="button" id="single-open">Open save…</button></div>
      <div id="single-document" hidden>
        <div class="single-filter">
          <label>Save slot<select id="single-slot"></select></label>
          <label>Group<select id="single-group"></select></label>
          <label>Find a field<input type="search" id="single-filter" autocomplete="off"></label>
        </div>
        <div class="single-table-wrap" tabindex="0" aria-label="Character values"><table class="single-table"><thead><tr><th scope="col">Field</th><th scope="col">Jason</th><th scope="col">Lucia</th></tr></thead><tbody id="single-rows"></tbody></table></div>
        <p id="single-empty" class="single-empty" hidden></p>
        <details id="single-notes" class="single-notes"><summary>Slot notes</summary><ul></ul></details>
        <div class="single-summary"><span id="single-counter"></span><div class="single-actions">
          <button type="button" id="single-clothes-button">Unequip clothes…</button>
          <button type="button" id="single-copy-button">Copy upgrades to Lucia…</button>
          <button type="button" id="single-review-button" class="primary">Review changes</button>
        </div></div>
      </div>`);
    const edit = dialog("edit","Edit character value",`
      <p id="single-edit-name"></p><p id="single-edit-note" class="single-note"></p>
      <form id="single-edit-form">
        <div class="single-edit-row"><label>New value<input id="single-edit-value" type="text" inputmode="numeric" autocomplete="off"></label></div>
        <p id="single-edit-limit" class="single-limit"></p>
        <label id="single-repair-wrap" class="single-check" hidden><input type="checkbox" id="single-repair">Reapply this level to repair its saved records</label>
        <div class="single-actions"><button type="submit" class="primary">Queue value</button></div>
      </form>`,true);
    const clothes = dialog("clothes","Unequip clothes",`
      <label class="single-person">Character<select id="single-person"><option>Lucia</option><option>Jason</option></select></label>
      <p id="single-clothes-context" class="single-note"></p><div id="single-clothes-list" class="single-clothes-list"></div>
      <div class="single-actions"><button type="button" id="single-clear" class="primary">Queue selected</button></div>`,true);
    const copying = dialog("copy","Copy upgrades to Lucia",`
      <p id="single-copy-context"></p>
      <div class="single-table-wrap"><table class="single-table"><thead><tr><th scope="col">Field</th><th scope="col">Lucia now</th><th scope="col">After copy</th></tr></thead><tbody id="single-copy-rows"></tbody></table></div>
      <div class="single-actions"><button type="button" id="single-copy-apply" class="primary">Queue upgrades</button></div>`,true);
    const review = dialog("review","Review character changes",`
      <div class="single-table-wrap"><table class="single-table"><thead><tr><th scope="col">Slot</th><th scope="col">Character</th><th scope="col">Field</th><th scope="col">Saved → requested</th><th scope="col">Action</th></tr></thead><tbody id="single-review-rows"></tbody></table></div>
      <div class="single-actions"><button type="button" id="single-check" hidden>Check changes</button><button type="button" id="single-save" class="primary">Save edited copy…</button></div>`);
    const replace = dialog("replace","Open another character save?",`
      <p id="single-replace-note"></p><div class="single-actions"><button type="button" id="single-replace-open">Choose another save…</button><button type="button" id="single-replace-keep" class="primary">Keep editing</button></div>`,true);
    const vehicle = dialog("vehicle","Vehicle presets",`
      <div class="single-source"><strong id="single-vehicle-file"></strong>
        <button type="button" id="single-vehicle-open" class="primary">Open save…</button>
        <button type="button" id="single-vehicle-another" hidden>Open another save…</button>
        <button type="button" id="single-vehicle-folder">Open folder…</button></div>
      <p>To add presets to a portable copy of the editor, choose a donor save containing the vehicle.</p>
      <div id="single-vehicle-result" class="single-result" hidden></div>
      <div class="single-actions"><button type="button" id="single-vehicle-import">Choose donor save…</button></div>`,true);
    const launchers = el("div",undefined,"single-launchers");
    const charOpen = button("Characters",()=>{if(working || busy)return;chars.showModal(); if(!doc) id("open").focus();});
    const carOpen = button("Vehicle presets",()=>{
        if(working || busy)return;
        id("vehicle-file").textContent=loaded ? loaded.name : "Open a story save to view its cars.";
        id("vehicle-open").textContent=loaded ? "View cars" : "Open save…";
        id("vehicle-another").hidden=!loaded;
        setMessage(vehicle,"");
        vehicle.showModal();id("vehicle-open").focus();
    });
    charOpen.id="single-launch-characters"; carOpen.id="single-launch-vehicle";
    for(const b of [charOpen,carOpen]) b.setAttribute("aria-haspopup","dialog");
    launchers.append(charOpen,carOpen);
    document.querySelector("main > header").insertBefore(launchers,document.getElementById("open-actions"));

    const cargo = dialog("cargo","Vehicle storage",`
      <p>Inspect the trunk type and cargo recorded in a decoded save. In-game carrying limits are unverified.</p>
      <strong id="single-cargo-file"></strong><label id="single-cargo-label" hidden>Save slot<select id="single-cargo-slot"></select></label>
      <div id="single-cargo-results"></div>`);
    let cargoReport;
    function drawCargo() {
        const row = cargoReport?.slots[id("cargo-slot").selectedIndex];
        const body = id("cargo-results"); body.replaceChildren();
        if(!row)return;
        if(row.fields.length) {
            const wrap=el("div",undefined,"single-table-wrap"), table=el("table",undefined,"single-table");
            const head=table.createTHead().insertRow(), rows=table.createTBody();
            for(const label of ["Vehicle and cargo","Inventory","Saved amount"]) {
                const th=el("th",label); th.scope="col"; head.append(th);
            }
            for(const f of row.fields) {
                const tr=rows.insertRow(), th=el("th",f.name); th.scope="row"; th.title=f.note; tr.append(th);
                const person=f.jason != null ? "Jason" : f.lucia != null ? "Lucia" : "";
                tr.insertCell().textContent=person;
                tr.insertCell().textContent=person ? f[person.toLowerCase()].toLocaleString("en-US") : "See item name";
            }
            wrap.append(table);body.append(wrap);
        } else body.append(el("p","No supported trunk records found in this slot."));
        for(const note of row.notes || [])body.append(el("p",note,"single-note"));
    }
    id("cargo-slot").onchange=drawCargo;
    document.getElementById("inspect-cargo").onclick = () => {
        if(working || busy)return;
        cargoReport=null;
        id("cargo-label").hidden=true;
        id("cargo-results").replaceChildren();
        id("cargo-file").textContent="";
        cargo.showModal();
        request(cargo,{op:"cargo",document:loaded.report.fingerprint},next=>{
            cargoReport=next;
            id("cargo-file").textContent=next.name;
            id("cargo-slot").replaceChildren(...next.slots.map(s=>new Option(s.name,s.name)));
            const active=slotNames[$("scope").value];
            if(next.slots.some(s=>s.name===active))id("cargo-slot").value=active;
            id("cargo-label").hidden=false;
            drawCargo();
        });
    };
    const key = (slot,field,who)=>JSON.stringify([slot,field,who]);
    const current = (field,who)=>pending.get(key(doc.slot,field.id,who))?.value ?? field[who.toLowerCase()];
    const hasRepair = (f,who)=>f.repairOwners?.includes(who);
    const isClothes = f=>f.group==="Worn clothes";
    const setMessage = (dlg,text,error=false)=>status(dlg.querySelector("[data-status]"),text,error);
    function syncGuard() {
        // Both section queues remain live while their dialogs are closed.
        window.SaveCloseGuard?.sync(drafts.size,busy);
        syncRemovalButtons();
    }
    if (window.SaveCloseGuard) {
        const original = window.SaveCloseGuard.sync.bind(window.SaveCloseGuard);
        window.SaveCloseGuard.sync = (n,b)=>{
            const locked = Boolean(b || working);
            charOpen.disabled = carOpen.disabled = locked;
            for (const name of ["vehicle-open", "vehicle-folder", "vehicle-import"]) id(name).disabled = locked;
            id("vehicle-another").disabled = locked || !loaded;
            vehicle.querySelector("[data-close]").disabled = locked;
            vehicle.setAttribute("aria-busy",String(locked));
            return original(n+pending.size,b||working);
        };
    }
    function actionAvailability() {
        id("open").disabled=working;
        charOpen.disabled=carOpen.disabled=working || busy;
        for(const dlg of [chars,edit,clothes,copying,review,replace,vehicle,cargo]) {
            dlg.querySelector("[data-close]").disabled=working;
            dlg.setAttribute("aria-busy",String(working));
        }
        id("review-button").disabled=working || !pending.size;
        id("save").disabled=working || !preview.length || !reviewChecked;
        id("check").hidden=reviewChecked;
        id("check").disabled=working || !preview.length;
        id("slot").disabled=working;
        id("group").disabled=working;
        id("filter").disabled=working;
        id("copy-button").disabled=id("clothes-button").disabled=working || !doc;
        id("vehicle-import").disabled=id("replace-open").disabled=id("replace-keep").disabled=working;
        for(const n of [id("rows"),id("review-rows"),id("copy-apply")]) n.inert=working;
    }
    async function request(dlg,payload,callback) {
        if(working)return;
        working=true; actionAvailability(); syncGuard();
        setMessage(dlg,["open","save","vehicle","cargo"].includes(payload.op) ? "Waiting for the file dialog…" : "Reading character changes…");
        try {
            const response = await window.singleEditorRequest(payload);
            setMessage(dlg,"");
            if(response!==null && response!==undefined) callback(response);
        } catch(error) {
            setMessage(dlg,error?.message || String(error),true);
        } finally {
            working=false; actionAvailability(); syncGuard();
        }
    }
    function validState(state) {
        if(!state || !state.document || !state.slot || !Array.isArray(state.slots) || !Array.isArray(state.fields))
            throw Error("The character editor returned an incomplete document.");
    }
    function useState(state,reset=false) {
        validState(state);
        doc=state;
        if(reset) {
            pending.clear(); descriptions.clear(); group=""; filter=""; id("filter").value="";
        }
        const groups=[...new Set(doc.fields.map(f=>f.group))];
        if(!groups.includes(group))group="";
        id("slot").replaceChildren(...doc.slots.map(s=>new Option(s,s)));
        id("slot").value=doc.slot;
        id("group").replaceChildren(new Option("All groups",""),...groups.map(g=>new Option(g,g)));
        id("group").value=group;
        id("file").textContent=doc.name;
        id("document").hidden=false;
        const notes=doc.notes||[];
        id("notes").hidden=!notes.length;
        id("notes").querySelector("ul").replaceChildren(...notes.map(n=>el("li",n)));
        draw();
    }
    function showCell(f,who) {
        const saved=f[who.toLowerCase()], draft=pending.get(key(doc.slot,f.id,who));
        if(saved===null || saved===undefined)return el("span","Unavailable","single-note");
        let text=draft ? saved+" → "+draft.value : saved.toLocaleString("en-US");
        if(draft && draft.value===saved && hasRepair(f,who))text=saved+" · repair queued";
        if(isClothes(f))text=draft ? "Queued to unequip" : (f.wornName?.[who] || "Clear");
        const available=f.writable && (!isClothes(f) || saved===1 && !draft);
        if(!available) return el("span",text);
        const b=button(text,()=>isClothes(f)?openClothes(who,f.id):openEdit(f,who),"single-cell");
        b.setAttribute("aria-label",who+" · "+f.name+" · "+text);
        return b;
    }
    function draw() {
        if(!doc)return;
        const frag=document.createDocumentFragment(), search=filter.trim().toLowerCase();
        let count=0;
        for(const f of doc.fields) {
            if(group && f.group!==group)continue;
            if(search && ![f.name,f.group,f.id,...Object.values(f.wornName||{})].some(s=>String(s).toLowerCase().includes(search)))continue;
            count++;
            const tr=el("tr"), name=el("th",f.name);name.scope="row";
            if(f.note) name.title=f.note;
            tr.append(name);
            for(const who of people){const td=el("td");td.append(showCell(f,who));tr.append(td);}
            frag.append(tr);
        }
        id("rows").replaceChildren(frag);
        id("empty").hidden=count!==0;
        id("empty").textContent=count ? "" : group===vehicleGroup && !search ? "No supported trunk records found in this slot." : "No matching fields.";
        id("counter").textContent=doc.slot+" · "+pending.size+" pending across all slots";
        id("review-button").textContent="Review changes ("+pending.size+")";
        actionAvailability(); syncGuard();
    }
    function queue(f,who,value,reapply=false) {
        const record=key(doc.slot,f.id,who);
        if(value===f[who.toLowerCase()] && !(reapply && hasRepair(f,who)))pending.delete(record);
        else {
            pending.set(record,{slot:doc.slot,id:f.id,who,value});
            descriptions.set(record,{group:f.group,name:f.name,before:f[who.toLowerCase()]});
        }
    }
    function openEdit(f,who) {
        if(working)return;
        editTarget={f,who};
        const range=f.limits?.[who]||f;
        id("edit-name").textContent=who+" · "+f.name+" · "+doc.slot;
        id("edit-note").textContent=f.note || "";
        id("edit-limit").textContent="Editor range "+range.min.toLocaleString("en-US")+"–"+range.max.toLocaleString("en-US");
        id("edit-value").value=String(current(f,who));
        id("repair-wrap").hidden=!hasRepair(f,who);
        const change=pending.get(key(doc.slot,f.id,who));
        id("repair").checked=!!change && change.value===f[who.toLowerCase()] && hasRepair(f,who);
        setMessage(edit,""); edit.showModal(); id("edit-value").focus();id("edit-value").select();
    }
    id("edit-form").onsubmit=event=>{
        event.preventDefault();if(working || !editTarget)return;
        const {f,who}=editTarget;
        let raw=id("edit-value").value.trim();
        if(f.id==="wallet")raw=raw.replace(/^\$\s*/,"");
        const validNumber=/^-?(?:\d+|\d{1,3}(?:,\d{3})+)$/.test(raw);
        const value=Number(raw.replace(/,/g,"")), lim=f.limits?.[who]||f;
        if(!validNumber || !Number.isSafeInteger(value) || (value!==f[who.toLowerCase()] && (value<lim.min || value>lim.max))) {
            setMessage(edit,"Enter a whole number from "+lim.min.toLocaleString("en-US")+" to "+lim.max.toLocaleString("en-US")+".",true);
            id("edit-value").focus();return;
        }
        queue(f,who,value,id("repair").checked);edit.close();draw();setMessage(chars,"Updated "+who+"’s "+f.name+" in pending changes.");
    };
    let selectedLayer="", omitted=new Set();
    function clothesView() {
        const box=id("clothes-list");box.replaceChildren();
        const fields=doc.fields.filter(f=>isClothes(f) && (!selectedLayer || f.id===selectedLayer)
            && f.writable && f[clothesOwner.toLowerCase()]===1 && !pending.has(key(doc.slot,f.id,clothesOwner)));
        for(const f of fields) {
            const row=el("label",undefined,"single-check"), input=el("input"), name=el("span",f.wornName?.[clothesOwner]||f.name);
            input.type="checkbox";input.value=f.id;const k=key(doc.slot,f.id,clothesOwner);input.checked=!omitted.has(k);
            name.append(el("small",f.name));
            input.onchange=()=>{if(input.checked)omitted.delete(k);else omitted.add(k);updateCount();};
            row.append(input,name);box.append(row);
        }
        function updateCount(){const n=box.querySelectorAll("input:checked").length;id("clear").disabled=!n;id("clear").textContent="Queue selected ("+n+")";}
        updateCount();
        id("clothes-context").textContent=doc.slot+" · "+(fields.length?"Keep checked the items to unequip.":"No additional equipped clothing is available for "+clothesOwner+".");
    }
    function openClothes(who,layer="") {
        if(working || !doc)return;
        selectedLayer=layer; omitted.clear(); clothesOwner=who;
        id("person").value=who;id("person").disabled=Boolean(layer);
        setMessage(clothes,""); clothesView();clothes.showModal();
    }
    id("clothes-button").onclick=()=>openClothes(clothesOwner);
    id("person").onchange=()=>{clothesOwner=id("person").value;clothesView();};
    id("clear").onclick=()=>{
        const ids=new Set(Array.from(id("clothes-list").querySelectorAll("input:checked"),b=>b.value));
        if(working || !ids.size)return;
        for(const f of doc.fields)if(ids.has(f.id))queue(f,clothesOwner,0);
        clothes.close();draw();setMessage(chars,"Queued "+ids.size+" clothing changes for "+clothesOwner+".");
    };
    let upgrades=[];
    id("copy-button").onclick=()=>request(chars,{op:"upgrades",document:doc.document,slot:doc.slot,group,changes:[...pending.values()]},result=>{
        upgrades=result;
        id("copy-rows").replaceChildren();
        for(const c of upgrades) {
            const f=doc.fields.find(f=>f.id===c.id), tr=el("tr");
            if(!f || c.slot!==doc.slot || c.who!=="Lucia")throw Error("The upgrade preview returned an unknown destination.");
            tr.append(el("th",f.name),el("td",String(current(f,"Lucia"))),el("td",String(c.value)));
            id("copy-rows").append(tr);
        }
        id("copy-context").textContent=doc.slot+" · "+(group||"All groups")+" · "+(upgrades.length ? upgrades.length+" upgrades from Jason to Lucia. Her higher values are kept." : "Lucia already has all eligible upgrades in this group.");
        id("copy-apply").disabled=!upgrades.length;setMessage(copying,"");copying.showModal();
    });
    id("copy-apply").onclick=()=>{
        if(working)return;
        for(const c of upgrades) queue(doc.fields.find(f=>f.id===c.id),c.who,c.value);
        copying.close();draw();setMessage(chars,"Queued "+upgrades.length+" upgrades for Lucia.");
    };
    function drawReview() {
        const body=id("review-rows");body.replaceChildren();
        for(const c of preview) {
            const tr=el("tr"), action=el("td"), name=el("th",c.name);
            name.scope="row";
            const value=c.group==="Worn clothes"?"Equipped → Unequip":c.before===c.value?c.value+" · reapply":c.before+" → "+c.value;
            const remove=button("Remove",()=>{
                if(working)return;
                pending.delete(key(c.slot,c.id,c.who));preview=preview.filter(x=>x!==c);
                reviewChecked=false;
                setMessage(review,"Check the remaining changes before saving.");
                draw();drawReview();
                if(!preview.length){ review.close();setMessage(chars,"All character changes were removed."); }
            });
            remove.setAttribute("aria-label","Remove "+c.who+"’s "+c.name+" in "+c.slot);
            action.append(remove);tr.append(el("td",c.slot),el("td",c.who),name,el("td",value),action);body.append(tr);
        }
        actionAvailability();
    }
    function checkReview() {
        return request(review,{op:"preview",document:doc.document,changes:[...pending.values()]},result=>{
            preview=result.changes;
            reviewChecked=true;
            drawReview();
            setMessage(review,"Changes checked.");
        });
    }
    id("check").onclick=checkReview;
    id("review-button").onclick=()=>{
        reviewChecked=false;
        preview=Array.from(pending,([k,c])=>({...c,...descriptions.get(k)}));
        drawReview();review.showModal();checkReview();
    };
    id("save").onclick=()=>request(review,{op:"save",document:doc.document,slot:doc.slot,changes:[...pending.values()]},next=>{
        validState(next);pending.clear();descriptions.clear();preview=[];useState(next);
        review.close();setMessage(chars,"Verified and opened "+next.name+".");
    });
    function chooseFile() {
        request(chars,{op:"open"},next=>{useState(next,true);setMessage(chars,"Opened "+next.name+".");});
    }
    id("open").onclick=()=>{
        if(!pending.size){chooseFile();return;}
        id("replace-note").textContent="Choosing another save will discard "+pending.size+" pending character changes. Cancel the file picker to keep this save.";
        replace.showModal();id("replace-keep").focus();
    };
    id("replace-open").onclick=()=>{replace.close();chooseFile();};
    id("replace-keep").onclick=()=>replace.close();
    id("slot").onchange=event=>{
        const slot=event.target.value;
        id("slot").value=doc.slot;
        request(chars,{op:"fields",document:doc.document,slot},next=>useState(next));
    };
    id("group").onchange=()=>{group=id("group").value;draw();};
    id("filter").oninput=()=>{filter=id("filter").value;draw();};
    function showCars() {
        vehicle.close();
        const cars=$("tabs").querySelector('[data-page="cars"]');
        cars.click();
        $("stored-vehicles").open=true;
        (cars.getClientRects().length ? cars : sectionPicker).focus();
    }
    function chooseTarget(folder=false) {
        setMessage(vehicle,"");
        $(folder?"open-folder":"open").click();
    }
    id("vehicle-open").onclick=()=>loaded ? showCars() : chooseTarget();
    id("vehicle-another").onclick=()=>chooseTarget();
    id("vehicle-folder").onclick=()=>chooseTarget(true);
    vehicle.addEventListener("cancel",event=>{if(busy)event.preventDefault();});
    document.addEventListener("editor-open-error",event=>{if(vehicle.open)setMessage(vehicle,event.detail,true);});
    document.addEventListener("editor-save-opened",()=>{
        if(vehicle.open) showCars();
    });
    id("vehicle-import").onclick=()=>{
        id("vehicle-result").hidden=true;
        request(vehicle,{op:"vehicle"},result=>{
            const box=id("vehicle-result");box.replaceChildren();
            if(result.source)box.append(el("p","Read "+result.source+" · "+result.readableSlots+" story slot"+(result.readableSlots===1?"":"s")));
            if(result.name)box.append(el("strong","Saved "+result.name),el("p",(result.added?.length||0)+" new placements"));
            else if(result.added?.length)box.append(el("strong","Custom editor not saved"));
            else box.append(el("strong","No new vehicle placements"));
            if(result.added?.length)box.append(el("p",result.added.join("\n")));
            box.append(el("p","Existing or repeated: "+result.duplicates+" · Unsupported: "+result.skipped));
            if(result.unavailable?.length)box.append(el("p","Skipped story files\n"+result.unavailable.join("\n")));
            box.hidden=false;
        });
    };
    actionAvailability();
})();
