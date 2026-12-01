"use strict";
const SavedChanges = (() => {
    const modal=$("saved-changes");
    const triggers=[$("saved-open"),$("slot-saved-open")];
    const legacyKey="save-editor-verified-receipts-v1";
    const prefix="save-editor-verified-receipt-v2.";
    const limit=5;
    const isFingerprint=value=>typeof value==="string" && /^[a-f0-9]{64}$/i.test(value);
    const validRow=row=>row && ["label","context","reading"].every(k=>typeof row[k]==="string") && typeof row.confirmed==="boolean";
    const validRows=rows=>Array.isArray(rows) && rows.length>0 && rows.length<=2048 && rows.every(validRow);
    let fingerprint, name, receipt=[];
    const memory=new Map();
    function cache(hash,rows) {
        memory.delete(hash);
        memory.set(hash,rows);
        if(memory.size>limit) memory.delete(memory.keys().next().value);
    }
    function storedKeys() {
        const keys=[];
        for(let i=0;i<localStorage.length;i++) {
            const key=localStorage.key(i);
            if(key?.startsWith(prefix) && isFingerprint(key.slice(prefix.length))) keys.push(key);
        }
        return keys;
    }
    function storedTime(key) {
        try { return Number(JSON.parse(localStorage.getItem(key))?.time) || 0; }
        catch { return 0; }
    }
    function oldestKeys() {
        return storedKeys().map(key=>({key,time:storedTime(key)}))
            .sort((a,b)=>a.time-b.time || a.key.localeCompare(b.key)).map(entry=>entry.key);
    }
    function readReceipt(hash) {
        if(!isFingerprint(hash)) return [];
        try {
            const saved=JSON.parse(localStorage.getItem(prefix+hash));
            if(validRows(saved?.rows)) return saved.rows;
        } catch { /* Use the in-memory receipt when storage is unavailable. */ }
        return memory.get(hash) || [];
    }
    function remember(hash,rows) {
        if(!isFingerprint(hash) || !validRows(rows)) return;
        cache(hash,rows);
        try {
            // Separate files can be exported from two editor windows at the same time.
            const key=prefix+hash, payload=JSON.stringify({time:Date.now(),rows});
            try { localStorage.setItem(key,payload); }
            catch(error) {
                if(error.name!=="QuotaExceededError") return;
                const removed=[];
                let written=false;
                for(const old of oldestKeys()) {
                    if(old===key) continue;
                    removed.push([old,localStorage.getItem(old)]);
                    localStorage.removeItem(old);
                    try { localStorage.setItem(key,payload); written=true; break; }
                    catch { /* Try the next older receipt when the profile is full. */ }
                }
                if(!written) {
                    for(const [old,value] of removed) {
                        if(value!==null && localStorage.getItem(old)===null) localStorage.setItem(old,value);
                    }
                    return;
                }
            }
            const keys=oldestKeys().filter(k=>k!==key);
            while(keys.length>=limit) localStorage.removeItem(keys.shift());
        } catch { /* Keep this session's verified receipt in memory. */ }
    }
    try {
        const legacy=JSON.parse(localStorage.getItem(legacyKey));
        if(Array.isArray(legacy)) {
            const entries=legacy.slice(0,limit).filter(e=>e && isFingerprint(e.fingerprint) && validRows(e.rows));
            for(const [i,e] of entries.entries()) {
                cache(e.fingerprint,e.rows);
                if(localStorage.getItem(prefix+e.fingerprint)===null)
                    localStorage.setItem(prefix+e.fingerprint,JSON.stringify({time:limit-i,rows:e.rows}));
            }
            const keys=oldestKeys();
            while(keys.length>limit) localStorage.removeItem(keys.shift());
            localStorage.removeItem(legacyKey);
        }
    } catch { /* Legacy history stays available for the next successful migration. */ }
    function receiptTitle() {
        return receipt.some(row=>!row.confirmed || row.storyChanged===false) ? "Export results" : "Saved changes";
    }
    function updateButtons() {
        for(const button of triggers) {
            button.hidden=!receipt.length;
            button.textContent=receiptTitle()+" ("+receipt.length+")";
        }
    }
    function select(fileFingerprint,fileName,exportRows) {
        name=fileName;
        fingerprint=fileFingerprint;
        const prior=readReceipt(fingerprint);
        const matchedNoOp=exportRows?.every(row=>row.confirmed && row.storyChanged===false);
        receipt=matchedNoOp && prior.length ? prior : (exportRows ?? prior);
        $("saved-rows").replaceChildren();
        updateButtons();
    }
    function describe(category,raw,display) {
        if(raw==="absent") return category==="cars" ? "Not registered" : "Absent";
        if(raw==="owned") return "Owned";
        if(category==="cars" && raw?.startsWith("garage-")) return display.replace(/^Add to /,"");
        return display;
    }
    function record(output, original, requested) {
        const report=output.report;
        if(!requested.length) return [];
        const slotsById=new Map(report.slots.map(s=>[s.id,s]));
        const priorSlots=new Map(original.slots.map(s=>[s.id,s]));
        const fieldsBySection=new Map();
        function findField(slot,category,key) {
            const section=slot?.sections[category];
            if(section && !fieldsBySection.has(section)) {
                fieldsBySection.set(section,new Map(section.fields.map(f=>[f.key,f])));
            }
            return fieldsBySection.get(section)?.get(key);
        }
        const rows=requested.map(d=>{
            // A loose story can acquire a new slot label when the filename changes.
            const renamedLooseStory=!original.zipped && !report.zipped && original.slots.length===1 &&
                original.slots[0].id===d.scope && report.slots.length===1;
            const slot=slotsById.get(d.scope) || (renamedLooseStory ? report.slots[0] : null);
            const field=findField(slot,d.category,d.key);
            const previous=findField(priorSlots.get(d.scope),d.category,d.key);
            const confirmed=field?.value===d.value;
            // When a grant becomes read-only, its original option still names the chosen garage or model.
            const display=confirmed ? d.display.replace(/ · synchronise progression$/,"") : field ? pretty(field,field.value,d.category) : "";
            const saved=describe(d.category,field?.value,display);
            const old=describe(d.category,previous?.value,d.old);
            const destination=slotNames[slot?.id ?? d.scope] || d.scope;
            return {
                slot:slot?.id ?? d.scope,
                label:d.label.replace(/^(Inventory [12] · )add /i,"$1"),
                context:destination+" · "+(pages[d.category] || d.category),
                reading:confirmed ? (previous?.value===d.value ? "Requested value present · "+saved : old+" → "+saved) : "Requested "+d.display+" · "+
                    (field ? "Read back "+saved : "No matching field in the reopened copy"),
                confirmed,
                storyChanged:report.changed?.includes(slot?.id) ?? false
            };
        });
        // A cancelled-out or ineffective export can have the original file's hash.
        // Its attempt belongs to this view, not to the saved history of the input.
        if(report.changed?.length && report.fingerprint!==original.fingerprint) remember(report.fingerprint,rows);
        return rows;
    }
    // The native single-slot exporter verifies the slot payload and all its companion files.
    function recordSlot(output,sourceHash,slotId) {
        const report=output?.report;
        if(sourceHash!==fingerprint || report?.slots?.length!==1 || report.slots[0].id!==slotId) return;
        const rows=receipt.filter(row=>row.storyChanged!==false && (row.slot===slotId || (!row.slot && row.context.startsWith(slotNames[slotId]+" · "))));
        if(rows.length) remember(report.fingerprint,rows);
    }
    window.addEventListener("storage",event=>{
        if(!fingerprint || event.key!==prefix+fingerprint || !event.newValue) return;
        receipt=readReceipt(fingerprint);
        updateButtons();
        if(modal.open) draw();
    });
    function draw() {
        const query=$("saved-filter").value.trim().toLowerCase();
        const items=[];
        for(const row of receipt) {
            const fieldName=row.label==="Pocket cash" && row.context.endsWith(" · Bank") ? "Jason’s pocket cash" : row.label;
            if(query && ![fieldName,row.context,row.reading].some(s=>s.toLowerCase().includes(query))) continue;
            const li=document.createElement("li");
            const label=document.createElement("strong"), context=document.createElement("small"), value=document.createElement("span");
            label.textContent=fieldName;
            context.textContent=row.context;
            value.textContent=row.reading;
            if(!row.confirmed) value.className="error";
            li.append(label,context,value);
            items.push(li);
        }
        $("saved-rows").replaceChildren(...items);
        $("saved-empty").hidden=items.length>0;
    }
    for(const trigger of triggers) trigger.onclick=()=>{
        if(!receipt.length || busy || modal.open) return;
        const unconfirmed=receipt.filter(row=>!row.confirmed).length;
        $("saved-heading").textContent=receiptTitle();
        $("saved-file").textContent=name+" · "+(receipt.length-unconfirmed)+" of "+receipt.length+" requested field values matched at export.";
        $("saved-filter").value="";
        $("saved-filter-wrap").hidden=receipt.length<6;
        draw();
        modal.showModal();
        ($("saved-filter-wrap").hidden ? $("saved-close") : $("saved-filter")).focus();
    };
    $("saved-filter").oninput=draw;
    $("saved-close").onclick=()=>modal.close();
    return {select,record,recordSlot};
})();
