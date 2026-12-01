"use strict";
/* The add dialog and the bulk preview share the save's decoded item destinations. */
const AddItemBatch = (() => {
    const categories=["Weapons and equipment","Attachments","Ammunition","Supplies and tools","Clothing"];
    function routes(slot) {
        const rows=[];
        for(const [area,section] of Object.entries(slot.sections)){
            for(const field of section.fields){
                const knownField=/^(garment|tool|stack|ammo|weapon|copyweapon|component|knife|es9-jason-part)-/.test(field.key);
                const saved=field.kind==="info" && knownField && (field.value==="owned" || /^\d+$/.test(field.value));
                const stock=field.kind==="number" && ["supplies","weapons"].includes(area);
                const grant=field.kind==="choice" && field.value==="absent" && field.options.some(o=>o.value==="owned");
                const car=area==="cars" && field.key.startsWith("model-") && field.value==="absent";
                if(!stock && !grant && !car && !saved) continue;
                const category=car?"Vehicles":area==="wardrobe"?"Clothing":area==="supplies"?"Supplies and tools":
                    field.key.startsWith("ammo-")?"Ammunition":field.key.startsWith("component-")||field.key.startsWith("es9-")?"Attachments":"Weapons and equipment";
                const destination=field.label.match(/Inventory ([12])\b/i)?.[1];
                const owner=destination?String(Number(destination)-1):"shared";
                rows.push({area,field,saved,stock,car,category,owner});
            }
        }
        return rows;
    }
    function identity(area,key) {
        const weapon=weaponGrantId(area,key);
        if(weapon) return "weapon/"+weapon;
        if(area==="supplies" && /^(?:tool-[01]-[0-9a-f]{8}|stack-[01]-[0-9a-f]{8}-[0-9a-f]{8})$/.test(key)) return area+"/"+key;
        if(area==="weapons" && /^ammo-[01]-[0-9a-f]{8}$/.test(key)) return area+"/"+key;
        if(area==="wardrobe" && /^garment-[01]-[0-9a-f]{8}$/.test(key)) return area+"/"+key;
        if(area==="loadout" && /^component-[01](?:-[0-9a-f]{8}){4}$/.test(key)) return area+"/"+key;
        return null;
    }
    function inferredSupply(field) {
        return /Placement follows its named storage family/.test(field.detail);
    }
    function plan(slot,rows,pending,destination,selected,includeInferred,includeVehicles=false) {
        const totals=new Map(categories.map(c=>[c,{missing:0,owned:0,pending:0,inferred:0,individual:0}]));
        const groups=new Map(),reserved=new Set(),protectedModels=new Set(),configured=new Set();
        const individualLabels=[];
        for(const d of pending.values()){
            if(d.scope!==slot.id && d.scope!=="both") continue;
            const id=identity(d.category,d.key);
            if(id) reserved.add(id);
            const copied=d.key.match(/^copyweapon-[01]-([0-9a-f]{8})$/);
            if(d.category==="loadout" && copied && d.value==="owned")protectedModels.add(copied[1]);
            const part=d.key.match(/^(?:part|component)-[01]-([0-9a-f]{8})-/);
            if(d.category==="loadout" && part)configured.add(part[1]);
        }
        for(const row of rows){
            if(!totals.has(row.category) || (destination!=="all" && row.owner!==destination)) continue;
            const id=identity(row.area,row.field.key);
            if(!id){
                if(!row.saved){totals.get(row.category).individual++;individualLabels.push(row.field.label);}
                continue;
            }
            if(!groups.has(id)) groups.set(id,[]);
            groups.get(id).push(row);
        }
        const queue=[];
        for(const [id,options] of groups){
            const group=totals.get(options[0].category);
            if(reserved.has(id)){group.pending++;continue;}
            if(options.some(r=>r.saved || (r.stock && Number(r.field.value)>0))){group.owned++;continue;}
            // Stock templates preserve an existing unlock. For the directed knife
            // copy, the general and knife-specific keys address the same item.
            const base=options.filter(r=>r.area==="loadout" && r.field.key.startsWith("weapon-"));
            const knife=options.filter(r=>r.area==="weapons" && /^knife-[01]$/.test(r.field.key));
            const choice=base.length?base:knife.length?knife:options;
            if(choice.length!==1){group.individual++;individualLabels.push(options[0].field.label);continue;}
            const r=choice[0], f=r.field;
            const model=f.key.match(/^(?:component|copyweapon)-[01]-([0-9a-f]{8})/);
            if(model && (f.key.startsWith("component-") ? protectedModels.has(model[1]) : configured.has(model[1]))){
                group.individual++;individualLabels.push(f.label);continue;
            }
            const writable=r.stock ? f.value==="0" && f.min<=1 && f.max>=1 :
                f.kind==="choice" && f.value==="absent" && f.options.some(o=>o.value==="owned");
            if(!writable){group.individual++;individualLabels.push(f.label);continue;}
            if (conflictingEs9Edit(slot.id,r.area,f.key,"owned",pending)) {
                group.individual++;individualLabels.push(f.label);continue;
            }
            const inferred=r.area==="supplies" && inferredSupply(f);
            if(inferred){group.inferred++;if(!includeInferred)continue;}
            group.missing++;
            if(selected.has(r.category)) queue.push({...r,value:r.stock?"1":"owned"});
        }
        // Copies depend on the original donor configuration. Add new components afterwards.
        const priority=r=>r.field.key.startsWith("copyweapon-") || r.field.key.startsWith("knife-") ? -1 : categories.indexOf(r.category);
        queue.sort((a,b)=>priority(a)-priority(b));
        const outside=(destination==="all" || destination==="shared") ? availableOutsideVehicles(slot,pending) : [];
        if(includeVehicles)queue.push(...outside.map(r=>({...r,area:"cars",car:true,category:"Vehicles"})));
        return {queue,totals,outside,individualLabels,room:Math.max(0,2048-pending.size)};
    }
    function storeDraft(slot, {area,field,car}, value, id) {
        if (value === field.value) {
            drafts.delete(id);
            return;
        }
        const draft = {scope:slot.id,category:area,key:field.key,value,label:field.label,
            old:pretty(field,field.value,area),display:pretty(field,value,area),
            experimental:!!(car && experimentalPlacement(field,value)),invalid:false};
        drafts.set(id,draft);
        return draft;
    }
    function applyEntry(slot, entry, raw, setTotal = false) {
        const {area,field,stock,car,replacement} = entry;
        const id = JSON.stringify([slot.id,area,field.key]), previous = drafts.get(id);
        if (field.kind === "info") return {unchanged:true};
        let value;
        if (stock) {
            const text = String(raw).trim(), amount = Number(text);
            if (!/^\d+$/.test(text) || !Number.isSafeInteger(amount) || (!setTotal && amount < 1))
                return {error:setTotal ? "Enter a whole number for the final total." : "Enter a positive whole number to add."};
            if (previous?.invalid && !setTotal)
                return {error:"Review the invalid pending quantity for "+field.label+" before adding more."};
            const total = setTotal ? amount : Number(previous?.value ?? field.value) + amount;
            if (!Number.isSafeInteger(total) || total < field.min || total > field.max)
                return {error:field.label+" allows a final quantity from "+field.min+" to "+field.max+"."};
            value = String(total);
        } else {
            value = replacement || (car ? raw : "owned");
            if (!field.options?.some(option=>option.value===value) || value===field.value || previous?.value===value)
                return {unchanged:true};
            const overlap=conflictingEs9Edit(slot.id,area,field.key,value);
            if (overlap) return {error:es9ConflictMessage(overlap)};
            if (weaponGrantConflict(slot.id,area,field.key,value))
                return {error:"This weapon already has a queued grant for this inventory. Remove it in Review changes to choose another configuration."};
            if (car && vehicleConflict(slot,field.key,value))
                return {error:"Another queued vehicle uses this model or storage slot. Remove it in Review changes to choose this vehicle."};
        }
        if (value!==field.value && !previous && drafts.size>=2048)
            return {error:"This copy already contains 2,048 pending fields. Export the copy before adding more."};
        storeDraft(slot,entry,value,id);
        return {value};
    }
    return {categories,routes,plan,inferredSupply,applyEntry,storeDraft};
})();
(() => {
    const dialog=$("add-items"), pageSize=16;
    let slot, entries=[], replacements=[], matches=[], pageIndex=0, index;
    let inventory=[], vehicleRecord, references=[];
    let queueSource;
    const lastQueuedBySlot = new Map(), settingsBySlot=new Map();
    const nextPasses=new Map();
    let bulkCategories;
    function el(tag,text,className) {
        const result=document.createElement(tag);
        if(text!==undefined) result.textContent=text;
        if(className) result.className=className;
        return result;
    }
    function normalize(text) {
        return text.normalize("NFKD").replace(/[\u0300-\u036f]/g,"").toLowerCase().replace(/[‘’]/g,"'").replaceAll("ß","ss");
    }
    function status(text,error=false) {
        const last=lastQueuedBySlot.get(slot?.id);
        const current=last && drafts.get(last.id);
        const queued=queueSource===loaded && current && !current.invalid && current.value===last.value;
        $("add-status").textContent=text || (queued ? last.text : "");
        $("add-status").classList.toggle("error",error);
    }
    function replacementMode() {
        return $("add-category").value==="Vehicles" && $("add-vehicle-action").value==="replace";
    }
    function selectedOld() {
        return replacements.find(f=>f.key===$("add-vehicle-old").value);
    }
    function collect() {
        const priorSlot=slot?.id, old=$("add-vehicle-old"), priorVehicle=old.value;
        slot=loaded.report.slots.find(s=>s.id===$("add-slot").value);
        entries=[];pageIndex=0;
        vehicleRecord=vehicleRecords(slot);
        inventory=AddSearch.inventoryInfo(slot);
        const categories=new Set(index.categories), previous=$("add-category").value;
        for(const {area,field,stock,car,saved,category,owner} of AddItemBatch.routes(slot)){
            const label=field.label.replace(/^Inventory [12] · (?:[Aa]dd )?/,"");
            const hashes=field.key.match(/[0-9a-f]{8}/g)||[];
            const item=AddSearch.itemId(field);
            const names=(field.key.startsWith("component-")?hashes:[item]).flatMap(h=>index.aliases.get(h)||[]);
            const search=normalize([label,ItemNames.previous(field),category,field.key,item && "0x"+item,...hashes.map(h=>"0x"+h),...names].join(" "));
            entries.push({area,field,stock,car,saved,label,owner,category,search,item});
            categories.add(category);
        }
        entries.sort((a,b)=>Number(a.saved)-Number(b.saved) || a.label.localeCompare(b.label,"en",{numeric:true}) || a.owner.localeCompare(b.owner));
        const menu=$("add-category");
        menu.replaceChildren(new Option("All categories","all"),...[...categories].sort().map(c=>new Option(c,c)));
        if(categories.has(previous)) menu.value=previous;
        $("add-source").textContent=loaded.name+" · "+(loaded.report.title_id||"Decoded story save");
        replacements=(slot.sections.cars?.fields || []).filter(f=>f.kind==="choice" && f.key.startsWith("replace-") && f.options.some(o=>o.value!==f.value));
        if(slot.sections.cars && !categories.has("Vehicles")) menu.add(new Option("Vehicles","Vehicles"));
        if(previous==="Vehicles" && slot.sections.cars) menu.value="Vehicles";
        replacements.sort((a,b)=>VehicleSpeeds.compare(a.value.slice(6),b.value.slice(6)));
        old.replaceChildren(new Option("Choose an owned vehicle…",""),...replacements.map(f=>new Option(pretty(f,f.value,"cars"),f.key)));
        if(priorSlot===slot.id && replacements.some(f=>f.key===priorVehicle)) old.value=priorVehicle;
        filter();
    }
    function filter() {
        pageIndex=0;
        const owner=$("add-owner").value, category=$("add-category").value;
        const terms=normalize($("add-search").value).trim().split(/\s+/).filter(Boolean);
        const vehicles=category==="Vehicles", replace=replacementMode();
        $("add-owner").closest("label").hidden=vehicles;
        $("add-quantities").hidden=vehicles;
        $("add-missing-wrap").hidden=vehicles;
        $("add-vehicle-tools").hidden=!vehicles;
        $("add-vehicle-old-wrap").hidden=!replace;
        const searchId=$("add-search").value.trim().toLowerCase().match(/^(?:0x)?([0-9a-f]{8})$/)?.[1];
        if(replace) {
            const menu=$("add-vehicle-old"), previous=menu.value;
            const eligible=searchId?replacements.filter(f=>f.key===previous || (f.value!=="model-"+searchId && f.options.some(o=>o.value==="model-"+searchId))):replacements;
            menu.replaceChildren(new Option("Choose an owned vehicle…",""),...eligible.map(f=>new Option(pretty(f,f.value,"cars"),f.key)));
            if(eligible.some(f=>f.key===previous))menu.value=previous;
            menu.disabled=!eligible.length;
        }
        const source=replace && selectedOld();
        $("add-vehicle-detail").hidden=!source;
        $("add-vehicle-detail").textContent=source?.detail || "";
        if(replace) {
            const options=source ? source.options.filter(o=>o.value!==source.value) : [];
            matches=options.map(option=>{
                const item=option.value.slice(6), search=normalize([option.label,item,"0x"+item,...(index.aliases.get(item)||[])].join(" "));
                return {area:"cars",field:source,replacement:option.value,car:true,label:option.label,owner:"shared",category:"Vehicles",item,search};
            }).filter(e=>terms.every(t=>e.search.includes(t)));
        } else {
            matches=entries.filter(e=>(vehicles || owner==="all" || e.owner===owner) && (category==="all" || e.category===category) && (!vehicles || !$("vehicle-compatible").checked || (e.car && e.field.kind==="choice" && e.field.options.some(o=>o.value==="outside" || o.value.startsWith("garage-")))) &&
                (!$("add-missing").checked || (!e.saved && (!e.stock || e.field.value==="0"))) && terms.every(t=>e.search.includes(t)));
        }
        if(vehicles) matches.sort((a,b)=>VehicleSpeeds.compare(a.item,b.item));
        references=[];
        if(replace && !terms.length) {draw();return;}
        // Save rows come first. Catalog entries with the same item and category
        // remain visible when a different inventory has a saved record.
        const shown=new Map();
        for(const e of matches){
            const id=e.category+"/"+e.item;
            if(!shown.has(id)) shown.set(id,new Set());
            shown.get(id).add(e.owner);
        }
        const searchCatalog=terms.length || category!=="all";
        if(searchCatalog && !(vehicles && $("vehicle-compatible").checked) && (vehicles || !$("add-missing").checked)){
            for(const rec of index.catalog){
                if(category!=="all" && category!==rec.category) continue;
                if(rec.category==="Vehicles" && !vehicles && owner!=="shared" && owner!=="all") continue;
                if(!terms.every(t=>rec.search.includes(t))) continue;
                const represented=shown.get(rec.category+"/"+rec.item.id);
                if(represented) {
                    if(rec.category==="Vehicles" || !inventory.some((inv,n)=>
                        (owner==="all" || owner===String(n)) && !represented.has(String(n)) &&
                        AddSearch.observation(rec.item,rec.category,inv))) continue;
                }
                references.push(rec);
            }
        }
        if(vehicles) references.sort((a,b)=>VehicleSpeeds.compare(a.item.id,b.item.id));
        draw();
    }
    function chooseReplacement(itemId) {
        $("add-category").value="Vehicles";
        $("add-vehicle-action").value="replace";
        $("add-vehicle-old").value="";
        $("add-search").value=itemId;
        status("");filter();$("add-vehicle-old").focus();
    }
    function referenceRow(rec) {
        const {item,category}=rec;
        if(category!=="Vehicles") {
            const row=el("div",undefined,"add-row add-reference"), name=el("div");
            row.tabIndex=0;
            row.dataset.reference=item.id || item.name;
            ItemPictures.bind(row,"add-picture",ItemPictures.catalogIdentity(item));
            name.append(el("strong",item.name),el("small",item.section+(item.id?" · 0x"+item.id:"")));
            const chosen=$("add-owner").value, statuses=[];
            inventory.forEach((inv,n)=>{
                if(chosen!=="all" && chosen!==String(n)) return;
                const saved=AddSearch.observation(item,category,inv);
                if(saved) statuses.push("Inventory "+(n+1)+" · "+saved);
            });
            name.append(el("small",statuses.join(" · ") || AddSearch.detail(item,category),"vehicle-reason"));
            const open=el("button",category==="Outfits"?"View outfit…":"View in database…");
            open.type="button";
            open.onclick=()=>{
                dialog.close();
                document.dispatchEvent(new CustomEvent("item-catalog-search",{detail:{query:item.id || item.name,section:item.section,item,slotId:slot.id}}));
            };
            row.append(name,open);
            return row;
        }

        const model="model-"+item.id, record=vehicleRecord(item.id);
        const canReplace=replacements.some(f=>f.value!==model && f.options.some(o=>o.value===model));
        const current=selectedOld();
        const row=el("div",undefined,"add-row add-reference"), name=el("div");
        row.dataset.model=item.id;row.tabIndex=0;
        ItemPictures.bind(row,"add-picture",ItemPictures.catalogIdentity(item));
        name.append(el("strong",item.name),el("small","Vehicle model · "+VehicleSpeeds.display(item.id)+" · 0x"+item.id));
        let reason;
        if(record.saved) {
            reason=record.saved;
        } else if(replacementMode() && canReplace) {
            reason=current ? "This model needs a different vehicle to replace." : "Choose which owned vehicle to replace with this model.";
        } else if(record.missingPreset) {
            reason=missingVehiclePreset(item);
        } else if(replacementMode()) {
            reason="No compatible replacement is available for this model in the selected slot.";
        } else {
            reason=record.placement || "No compatible placement is available for this model in the selected slot.";
        }
        name.append(el("small",reason,"vehicle-reason"));
        if(record.discovery) name.append(el("small","Compendium · "+record.discovery));
        if(!record.missingPreset && !record.registered && (garageSourceTypes[item.id] || record.placement?.includes("Prepare garage copy")) && !canReplace && !replacementMode()) {
            name.append(garageSetupButton(slot.id));
        }
        row.append(name);
        if(canReplace && (!replacementMode() || current)){
            const choose=el("button","Choose vehicle to replace…");
            choose.type="button";choose.onclick=()=>chooseReplacement(item.id);
            row.append(choose);
        }
        return row;
    }
    function queue(entry,control,id) {
        const {area,field,stock,car,replacement}=entry;
        const result=AddItemBatch.applyEntry(slot,entry,control?.value,$("add-operation").value==="set");
        if(result.error) {status(result.error,true);if(stock)control.focus();return;}
        if(result.unchanged) return;
        const value=result.value;
        const top=$("add-list").scrollTop, keepInput=stock && document.activeElement===control;
        buttons(); draw();
        $("add-list").scrollTop=top;
        const updated=[...$("add-list").children].find(row=>row.dataset.key===field.key && row.dataset.area===area && (!replacement || row.dataset.replacement===replacement));
        if(updated){
            const next=(keepInput && updated.querySelector("input:enabled")) || updated.querySelector("button:enabled") || updated;
            if(next===updated && !updated.hasAttribute("tabindex")) updated.tabIndex=-1;
            next.focus({preventScroll:true});
        }
        const destination=entry.owner==="shared" ? "Shared" : "Inventory "+(Number(entry.owner)+1);
        const where=slotNames[slot.id]+" · ";
        let feedback;
        if(replacement) {
            feedback=where+pretty(field,field.value,"cars")+" → "+entry.label+" · Queued";
        } else if(car) {
            feedback=where+entry.label+" · "+pretty(field,value,area).replace(/^Add to /,"")+" · Queued";
        } else {
            feedback=where+destination+" · "+entry.label+" · "+(stock ? "Queued total "+value : "Queued");
        }
        if(value===field.value) {
            lastQueuedBySlot.delete(slot.id);
            status(where+destination+" · "+entry.label+" · Saved total "+value+" restored");
        } else {
            lastQueuedBySlot.set(slot.id,{id,value,text:feedback});
            status("");
        }
    }
    function draw() {
        const hit=matches[0];
        const single=hit && matches.every(e=>e.area===hit.area && (e.item ? e.item===hit.item : e.field.key===hit.field.key)) && !references.length;
        const preview=$("add-search").value.trim() && single ? ItemPictures.fieldIdentity(hit.area,hit.field,hit.replacement || hit.field.value)
            : !matches.length && references.length===1 ? ItemPictures.catalogIdentity(references[0].item) : null;
        ItemPictures.show("add-picture",preview);
        const start=pageIndex*pageSize;
        const replace=replacementMode();
        const oldCount=$("add-vehicle-old").options.length-1;
        $("add-count").textContent=replace && !selectedOld() ? oldCount+" eligible owned vehicle"+(oldCount===1?"":"s") :
            matches.length.toLocaleString("en")+(replace?" replacement model":" item destination")+(matches.length===1?"":"s");
        if(!replace || selectedOld()) {
            const saved=matches.reduce((n,e)=>n+(e.saved?1:0),0), available=matches.length-saved;
            const counts=[];
            if(available) counts.push(available.toLocaleString("en")+(replace?" replacement model":" item destination")+(available===1?"":"s"));
            if(saved) counts.push(saved.toLocaleString("en")+" saved "+(saved===1?"entry":"entries"));
            if(references.length) counts.push(references.length.toLocaleString("en")+" catalog "+(references.length===1?"match":"matches"));
            if(counts.length) $("add-count").textContent=counts.join(" · ");
        } else if(references.length) $("add-count").textContent=references.length.toLocaleString("en")+" catalog "+(references.length===1?"match":"matches");
        if($("add-category").value==="Vehicles" && (matches.length || references.length)) $("add-count").textContent+=" · Estimated road top speed, fastest first within each list";
        const elements=[];
        for(const entry of matches.slice(start,start+pageSize)){
            const {field,area,label,stock,car,owner,replacement}=entry;
            const id=JSON.stringify([slot.id,area,field.key]), pending=drafts.get(id);
            const setTotal=stock && $("add-operation").value==="set";
            const effective=pending?.value??field.value;
            const row=el("div",undefined,"add-row");row.dataset.key=field.key;row.dataset.area=area;
            if(replacement)row.dataset.replacement=replacement;
            const identity=ItemPictures.fieldIdentity(area,field,replacement || field.value);
            row.tabIndex=0;
            ItemPictures.bind(row,"add-picture",identity);
            const name=el("div");name.append(el("strong",label));
            const sub=[owner==="shared"?"Shared":"Inventory "+(Number(owner)+1),entry.category];
            if(replacement){
                sub.splice(0,sub.length,"Replaces "+pretty(field,field.value,"cars"));
                if(pending?.value===replacement)sub.push("Queued");
            }else if(stock){
                sub.push("Saved "+field.value);
                if(pending) sub.push(pending.invalid?"Invalid queued total":"Queued total "+pending.value);
                if(setTotal) sub.push("Range "+field.min+"–"+field.max);
            }else if(pending) sub.push(pretty(field,pending.value,area));
            if(car) sub.push(VehicleSpeeds.display(entry.item));
            if(entry.item) sub.push("0x"+entry.item);
            name.append(el("small",sub.join(" · ")));
            if(entry.saved) {
                const state=field.value==="owned"?"Already owned":"Saved quantity "+field.value;
                name.append(el("small",state,"vehicle-reason"));
                row.append(name);elements.push(row);continue;
            }
            const trial=car ? el("small",undefined,"add-evidence") : null;
            if(trial)name.append(trial);
            const experimental=car && !replacement && field.options.find(o=>experimentalPlacement(field,o.value));
            if(experimental) name.append(el("small",experimental.label.replace("Experimental · ","")+". Your current car stays registered. This experimental placement needs a PS5 gameplay test.","vehicle-reason"));
            if(area==="supplies" && AddItemBatch.inferredSupply(field)){
                name.append(el("small","Storage inferred from item family","add-evidence"));
            }
            const controls=el("div",undefined,"add-controls");let input;
            if(stock){
                input=el("input");input.type="number";input.step="1";
                input.min=String(setTotal?field.min:1);
                input.max=String(setTotal || pending?.invalid?field.max:Math.max(0,field.max-Number(effective)));
                input.value=setTotal?(pending?.invalid?"":effective):"1";
                input.setAttribute("aria-label",(setTotal?"Final quantity for ":"Quantity to add for ")+label);
                input.onkeydown=event=>{
                    if(event.key==="Enter" && !event.repeat && !button.disabled){event.preventDefault();queue(entry,input,id);}
                };
                controls.append(input);
            }else if(car && !replacement){
                input=el("select");input.setAttribute("aria-label","Placement for "+label);
                if(experimental) input.add(new Option("Choose placement…",""));
                for(const o of field.options.filter(o=>o.value!=="absent")) input.add(new Option(o.label,o.value));
                if(pending) input.value=pending.value;
                controls.append(input);
            }
            const button=el("button");button.type="button";
            function updateAction(){
                if(trial){
                    const location=replacement?vehicleRecord(field.value.slice(6)).location:input?.value;
                    const message=garageTrialNote(entry.item,location);
                    trial.textContent=message;
                    trial.hidden=!message;
                }
                let verb="Add",disabled=false;
                if(replacement) {
                    disabled=pending?.value===replacement;
                    verb=disabled?"Queued":pending?"Update replacement":"Queue replacement";
                } else if(car && !input.value) {disabled=true;}
                else if(stock && setTotal) {verb="Set total";disabled=!pending?.invalid && input.value===effective;}
                else if(stock && Number(effective)>=field.max) {verb="At limit";disabled=true;}
                else if(car && pending) {disabled=input.value===pending.value;verb=disabled?"Queued":"Update";}
                else if(!stock && pending) {verb="Queued";disabled=true;}
                button.textContent=verb;button.disabled=disabled;
                button.setAttribute("aria-label",verb+" · "+label);
            }
            updateAction();
            if(input) {input.oninput=updateAction;input.onchange=updateAction;}
            button.onclick=()=>queue(entry,input,id);
            controls.append(button);
            if(car && !replacement && replacements.some(f=>f.value!==field.key && f.options.some(o=>o.value===field.key))){
                const choose=el("button","Replace…");choose.type="button";choose.setAttribute("aria-label","Replace an owned vehicle with "+label);
                choose.onclick=()=>chooseReplacement(entry.item);
                controls.append(choose);
            }
            row.append(name,controls);elements.push(row);
        }
        const referenceStart=Math.max(0,start-matches.length);
        const referenceEnd=Math.max(0,start+pageSize-matches.length);
        elements.push(...references.slice(referenceStart,referenceEnd).map(referenceRow));
        if(!elements.length) {
            const text=$("add-category").value==="Vehicles" && !replace && $("vehicle-compatible").checked ? "No compatible add matches this search. Clear Compatible models only to see this model’s preset or garage requirements." : replace ? !replacements.length ? "No owned vehicle in this slot has a supported replacement." :
                $("add-vehicle-old").disabled ? "No owned vehicle can be replaced by this model in the selected slot." :
                !selectedOld() ? "Choose the vehicle you want to remove to see its compatible replacements." : "No replacement models match this search." :
                $("add-missing").checked ? "No missing addable items match. Clear Missing in save to include saved items and catalog references." :
                "No items match these filters. Try another name, item ID or category.";
            const empty=el("div",undefined,"add-empty");
            empty.append(el("p",text));
            if(replace && !replacements.length){
                for(const f of slot.sections.cars?.fields || []){
                    if(f.kind==="info" && f.key.startsWith("replace-") && f.detail){
                        const reason=el("p");
                        reason.append(el("strong",f.label+" · "),document.createTextNode(f.detail));
                        empty.append(reason);
                    }
                }
            }
            elements.push(empty);
        }
        $("add-list").replaceChildren(...elements);
        $("add-lookup").hidden=matches.length>0 || !$("add-search").value.trim();
        const pages=Math.ceil((matches.length+references.length)/pageSize);
        $("add-paging").hidden=pages<=1;$("add-page").textContent=(pageIndex+1)+" / "+pages;
        $("add-prev").disabled=pageIndex===0;$("add-next").disabled=pageIndex+1>=pages;
        $("bulk-undo").hidden=!latestActiveBatch();
        $("add-review").textContent="Review changes ("+drafts.size+")";$("add-review").disabled=!drafts.size;
    }
    function bulkPlan() {
        return AddItemBatch.plan(slot,AddItemBatch.routes(slot),drafts,$("add-owner").value,bulkCategories,$("bulk-inferred").checked,$("bulk-vehicles").checked);
    }
    function previewBulk() {
        const {queue,totals,room,outside,individualLabels}=bulkPlan();
        for(const row of $("bulk-categories").rows){
            const counts=totals.get(row.dataset.category);
            row.cells[1].textContent=counts.missing;
            row.cells[2].textContent=counts.owned;
            row.cells[3].textContent=counts.pending;
        }
        const inferred=totals.get("Supplies and tools").inferred;
        $("bulk-inferred-wrap").hidden=!inferred;
        $("bulk-inferred-label").textContent="Include "+inferred+(inferred===1?" supply":" supplies")+" with storage inferred from the item family";
        $("bulk-vehicles-wrap").hidden=!outside.length;
        $("bulk-vehicles-label").textContent="Fill "+outside.length+" compatible free vehicle "+(outside.length===1?"registration":"registrations")+" outside";
        $("bulk-vehicles-list").hidden=!outside.length || !$("bulk-vehicles").checked;
        $("bulk-vehicles-list").textContent=outside.map(r=>r.field.label).join(" · ");
        const individual=[...totals.values()].reduce((sum,c)=>sum+c.individual,0);
        $("bulk-individual").hidden=!individual;
        $("bulk-individual").textContent=individual===1 ? "Choose individually · "+individualLabels[0]+"." : individual+" entries require individual selection.";
        const n=Math.min(queue.length,room);
        $("bulk-apply").textContent="Queue "+n+(n===1?" addition":" additions");
        $("bulk-apply").disabled=!n;
        $("bulk-summary").textContent=queue.length>room ?
            "Room for "+room+" of "+queue.length+". Export this batch to continue in the edited copy." :
            n ? n+(n===1?" addition":" additions")+" selected." :
            "No missing items in the selected categories.";
    }
    function openBulk(settings) {
        if(!slot || busy)return;
        bulkCategories=new Set(settings?.categories || AddItemBatch.categories);
        $("bulk-inferred").checked=settings?.inferred || false;
        $("bulk-vehicles").checked=settings?.vehicles || false;
        const owner=$("add-owner");
        const dest=owner.value==="all"?"Both inventories and shared items":owner.value==="shared"?"Shared items":owner.selectedOptions[0].textContent;
        $("bulk-target").textContent=slotNames[slot.id]+" · "+dest;
        const rows=AddItemBatch.categories.map(category=>{
            const row=el("tr"), cell=el("td"),label=el("label"),check=el("input");
            check.type="checkbox";check.checked=bulkCategories.has(category);
            check.onchange=()=>{
                if(check.checked)bulkCategories.add(category);else bulkCategories.delete(category);
                previewBulk();
            };
            row.dataset.category=category;label.append(check,document.createTextNode(category));
            cell.append(label);row.append(cell,el("td"),el("td"),el("td"));return row;
        });
        $("bulk-categories").replaceChildren(...rows);
        previewBulk();$("bulk-items").showModal();
    }
    function applyBulk() {
        if(!slot || busy)return;
        const {queue,room}=bulkPlan();
        const added=new Map();
        for(const r of queue.slice(0,room)){
            const id=JSON.stringify([slot.id,r.area,r.field.key]);
            if(drafts.has(id))continue;
            const stored=AddItemBatch.storeDraft(slot,r,r.value,id);
            if(stored)added.set(id,stored);
        }
        if(!added.size){previewBulk();return;}
        const old=settingsBySlot.get(slot.id);
        const activeBatches=(old?.batches || []).filter(b=>[...b.members.values()].some(d=>drafts.get(JSON.stringify([d.scope,d.category,d.key]))===d));
        activeBatches.push({members:added,categories:new Set(bulkCategories),owner:$("add-owner").value,inferred:$("bulk-inferred").checked,vehicles:$("bulk-vehicles").checked});
        settingsBySlot.set(slot.id,{batches:activeBatches});
        lastQueuedBySlot.delete(slot.id);
        nextPasses.delete(slot.id);showFollowup();
        $("bulk-items").close();buttons();draw();
        status(slotNames[slot.id]+" · "+added.size+" missing item "+(added.size===1?"destination":"destinations")+" queued.");
        $("add-review").focus();
    }
    function latestActiveBatch() {
        const batches=settingsBySlot.get(slot.id)?.batches || [];
        for(let n=batches.length-1;n>=0;n--){
            if([...batches[n].members].some(([id,draft])=>drafts.get(id)===draft))return batches[n];
        }
    }
    function undoBatch() {
        const batch=latestActiveBatch();
        if(!batch)return;
        let removed=0;
        for(const [id,stored] of batch.members){
            // An individually edited field receives a new draft object.
            if(drafts.get(id)===stored){drafts.delete(id);removed++;}
        }
        buttons();draw();
        status(slotNames[slot.id]+" · Removed "+removed+" batch "+(removed===1?"change":"changes")+".");
    }
    function showFollowup() {
        const n=[...nextPasses.values()].reduce((total,options)=>total+options.count,0);
        for(const id of ["bulk-follow","slot-bulk-follow"]){
            $(id).hidden=!n;
            $(id).textContent="Review newly available items…";
            $(id).title=n+" newly available item destinations in the edited copy";
        }
    }
    document.addEventListener("editor-save-loaded",()=>{nextPasses.clear();showFollowup();});
    document.addEventListener("editor-copy-exported",event=>{
        if(queueSource!==event.detail.prior)return;
        const applied=new Set(event.detail.requested);
        for(const next of loaded.report.slots){
            const rows=AddItemBatch.routes(next);
            for(const batch of settingsBySlot.get(next.id)?.batches || []){
                if(![...batch.members.values()].some(d=>applied.has(d)))continue;
                const p=AddItemBatch.plan(next,rows,drafts,batch.owner,batch.categories,batch.inferred,batch.vehicles);
                if(p.queue.length){
                    nextPasses.set(next.id,{...batch,count:p.queue.length});
                    break;
                }
            }
        }
        showFollowup();
    });
    function followup() {
        if(busy)return;
        const preferred=$("scope").value;
        const id=nextPasses.has(preferred)?preferred:nextPasses.keys().next().value;
        const settings=nextPasses.get(id);
        if(!settings)return;
        if($("slot-review").open)$("slot-review").close();
        openItems(null,id);
        $("add-owner").value=settings.owner;filter();
        openBulk(settings);
    }
    $("bulk-follow").onclick=$("slot-bulk-follow").onclick=followup;
    $("bulk-open").onclick=()=>openBulk();
    $("bulk-apply").onclick=applyBulk;
    $("bulk-undo").onclick=undoBatch;
    $("bulk-cancel").onclick=()=>$("bulk-items").close();
    $("bulk-inferred").onchange=$("bulk-vehicles").onchange=previewBulk;
    let requestedVehicle;
    function openItems(replace,scope) {
        if(!loaded || busy) return;
        if(queueSource!==loaded) {
            lastQueuedBySlot.clear();settingsBySlot.clear();
            queueSource=loaded;
        }
        if (!index) index = AddSearch.buildIndex(normalize);
        const menu=$("add-slot"), slots=loaded.report.slots;
        menu.replaceChildren(...slots.map(s=>new Option(slotNames[s.id],s.id)));
        const current=scope || replace?.slotId || $("scope").value;
        requestedVehicle=replace;
        const chooseSlot=slots.length>1 && !slots.some(s=>s.id===current);
        dialog.classList.toggle("choose-item-slot",chooseSlot);
        $("bulk-open").disabled=chooseSlot;
        if(chooseSlot) {
            slot=null;
            const prompt=new Option("Choose a story slot…","");
            prompt.disabled=true;
            menu.prepend(prompt);
            menu.value="";
            $("add-list").replaceChildren();
            $("add-source").textContent=loaded.name;
            if(!dialog.open) dialog.showModal();
            menu.focus();
            return;
        }
        if(slots.some(s=>s.id===current)) menu.value=current;
        $("add-owner").value="all";$("add-category").value="all";$("add-search").value="";$("add-missing").checked=false;$("add-operation").value="add";
        $("add-vehicle-action").value=replace && !replace.add?"replace":"add";
        $("vehicle-compatible").checked=true;
        $("add-vehicle-old").value="";
        collect();status("");
        if(replace){
            $("add-category").value="Vehicles";
            if(replace.old) $("add-vehicle-old").value=replace.old;
            $("add-search").value=replace.query || "";
            filter();
        }
        if(!dialog.open) dialog.showModal();
        (replace && !replace.add && !$("add-vehicle-old").value ? $("add-vehicle-old") : $("add-search")).focus();
    }
    $("add-items-open").onclick=()=>openItems();
    document.addEventListener("replace-vehicle",event=>openItems(event.detail));
    document.addEventListener("browse-compatible-vehicles",event=>openItems({add:true,slotId:event.detail?.slotId}));
    $("vehicle-picker").onclick=()=>openItems({add:true});
    document.addEventListener('vehicle-garage-checked',()=>{if(dialog.open && slot)collect();if(loaded)refresh();});
    $("garage-open").onclick=()=>openVehicleGarage(slot.id);
    $("vehicle-compatible").onchange=()=>{status('');filter();};
    $("add-slot").onchange=()=>{
        if(!slot) {openItems(requestedVehicle,$("add-slot").value);return;}
        collect();status("");
    };
    for(const id of ["add-owner","add-category","add-missing","add-vehicle-action","add-vehicle-old"]) $(id).onchange=()=>{status("");filter();};
    $("add-operation").onchange=()=>{status("");draw();};
    $("add-search").oninput=filter;
    $("add-prev").onclick=()=>{if(pageIndex>0){pageIndex--;draw();$("add-list").scrollTop=0;}};
    $("add-next").onclick=()=>{if((pageIndex+1)*pageSize<matches.length+references.length){pageIndex++;draw();$("add-list").scrollTop=0;}};
    $("add-lookup").onclick=()=>{
        const query=$("add-search").value.trim();
        dialog.close();
        document.dispatchEvent(new CustomEvent("item-catalog-search",{detail:{query,slotId:slot.id}}));
    };
    $("add-done").onclick=()=>{dialog.close();refresh();};
    $("add-review").onclick=()=>{
        const source=loaded, list=$("add-list"), scroll=list.scrollTop, reviewDialog=$("review");
        dialog.close();
        review("review");
        reviewDialog.addEventListener("close",()=>{
            if(loaded!==source || ["edit-field","exported"].includes(reviewDialog.returnValue)) return;
            if(slot) {draw();status("");}
            dialog.showModal();
            list.scrollTop=scroll;
            const focus=slot ? ($("add-review").disabled ? $("add-search") : $("add-review")) : $("add-slot");
            focus.focus({preventScroll:true});
        },{once:true});
    };
    dialog.addEventListener("close",()=>{ItemPictures.show("add-picture",null);refresh();});
})();

// Add an existing owned garage purchase to the owner's parent register.
// All JSON is copied verbatim. Only the new integer, directory offsets and
// lengths, and the documented JSAV alignment padding can change.
(function (root) {
  'use strict';
  const encoder = new TextEncoder();
  const decoder = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true});
  const inventoryId = 0xd3f59a5e, vehicleId = 0x7e56d644;
  const garage = '85e736e9';
  const tableKeys = ['fc8f2620', '6ebbccb1', 'c500ddf4', '9098d12e', '1085013f'];
  const idKey = '$0xb4bfeab1', parentKey = '$0xc5730137', registerKey = '$0xd558e4da';
  const requireThat = (test, reason) => { if (!test) throw new Error(reason); };
  const align16 = n => Math.ceil(n / 16) * 16;
  const inputBytes = input => {
    if (input instanceof Uint8Array) return input;
    if (input instanceof ArrayBuffer) return new Uint8Array(input);
    throw new Error('Expected raw JSAV save bytes.');
  };

  // Match the framing and both accepted footer forms in the native JSAV v3 reader.
  function layout(bytes) {
    requireThat(bytes.length >= 16, 'Truncated JSAV header.');
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const word = at => view.getUint32(at, true);
    requireThat(word(0) === 0x5641534a && word(4) === 3, 'Expected a JSAV version 3 story save.');
    const code = word(8), script = word(12), count = code + script;
    const directoryEnd = 16 + 20 * count;
    let at = align16(directoryEnd);
    requireThat(at <= bytes.length && bytes.subarray(directoryEnd, at).every(v => v === 0), 'Invalid JSAV directory or padding.');
    function consume(literal) {
      for (let i = 0; i < literal.length; i++) requireThat(bytes[at++] === literal.charCodeAt(i), 'Invalid JSAV block framing.');
    }
    const blocks = [], seen = new Set();
    let inventory, vehicles;
    for (const [amount, rootKey, prefix] of [[code,'7a47cb05','{"CodeSaveBlocks":[\r\n'],[script,'24d043f2','],\r\n"ScriptSaveBlocks":[\r\n']]) {
      consume(prefix);
      for (let i = 0; i < amount; i++) {
        if (i) consume(',\r\n');
        const entry = 16 + blocks.length * 20;
        const id = word(entry), start = word(entry + 12), length = word(entry + 16);
        requireThat(!seen.has(id) && word(entry + 4) === 1 && word(entry + 8) === 0, 'Unsupported or duplicate JSAV directory entry.');
        seen.add(id);
        requireThat(start === at && start + length <= bytes.length, 'JSAV directory offset or length disagrees with its block.');
        const text = decoder.decode(bytes.subarray(start, start + length));
        const marker = '{"$0x' + rootKey + '":{"$0x' + id.toString(16).padStart(8,'0') + '":';
        requireThat(text.startsWith(marker) && text.endsWith('}}'), 'JSAV directory identifier disagrees with the block.');
        JSON.parse(text); // Validation only. No parsed numbers or objects are written.
        const block = {id, start, length, entry};
        blocks.push(block);
        if (id === inventoryId && rootKey === '7a47cb05') inventory = {...block, text};
        if (id === vehicleId && rootKey === '7a47cb05') vehicles = text;
        at += length;
      }
    }
    consume(']\r\n}');
    const remaining = bytes.length - at;
    requireThat((bytes.length === align16(at + 1) || remaining === 5) && bytes.subarray(at).every(n => n === 0), 'Unsupported JSAV terminator.');
    requireThat(inventory, 'Missing the story inventory block.');
    requireThat(vehicles, 'Missing the stored vehicle block.');
    return {blocks, inventory, vehicles, end: at, fixedFooter: bytes.length % 16 !== 0};
  }

  // Span reader for prevalidated JSON. Looking up a field requires a unique
  // decoded key. Unrelated duplicate keys and all number spellings survive.
  function spans(text) {
    const space = position => {
      while (position < text.length && /[\x20\t\r\n]/.test(text[position])) position++;
      return position;
    };
    function stringEnd(start) {
      let p = start + 1;
      while (p < text.length) {
        const ch = text[p++];
        if (ch === '"') return p;
        if (ch === '\\') p++;
      }
      throw new Error('Unterminated JSON string.');
    }
    function end(start) {
      const first = text[start];
      if (first === '"') return stringEnd(start);
      let p = start;
      if (first !== '{' && first !== '[') {
        while (p < text.length && !/[,}\]\s]/.test(text[p])) p++;
        return p;
      }
      let depth = 0;
      do {
        const ch = text[p++];
        if (ch === '"') p = stringEnd(p-1);
        else if (ch === '[' || ch === '{') depth++;
        else if (ch === ']' || ch === '}') depth--;
      } while (depth > 0 && p < text.length);
      return p;
    }
    function field(start, name, required = true) {
      requireThat(text[start] === '{', 'Expected an inventory object.');
      let found = -1, p = space(start + 1);
      while (text[p] !== '}') {
        const stop = stringEnd(p), key = JSON.parse(text.slice(p,stop));
        p = space(space(stop) + 1);
        if (key === name) {
          requireThat(found < 0, 'Ambiguous inventory field ' + name + '.');
          found = p;
        }
        p = space(end(p));
        if (text[p] === ',') p = space(p + 1);
      }
      requireThat(found >= 0 || !required, 'Missing inventory field ' + name + '.');
      return found;
    }
    function items(start) {
      requireThat(text[start] === '[', 'Expected an inventory array.');
      const values = [];
      let p = space(start + 1);
      while (text[p] !== ']') {
        values.push(p);
        p = space(end(p));
        if (text[p] === ',') p = space(p + 1);
      }
      return values;
    }
    const token = start => text.slice(start,end(start));
    function integer(start, bits) {
      const raw = token(start);
      requireThat(/^-?(0|[1-9][0-9]*)$/.test(raw), 'Expected an exact inventory integer.');
      const value = BigInt(raw), width = BigInt(bits);
      requireThat(value >= -(1n << (width - 1n)) && value < (1n << width), 'Inventory integer exceeds its declared width.');
      return BigInt.asUintN(bits,value);
    }
    function column(object, key, bits, required = true) {
      const wrapper = field(object, key, required);
      if (wrapper < 0) return {start: -1, rows: [], values: []};
      const type = field(wrapper,'$content');
      requireThat(JSON.parse(token(type)) === (bits === 64 ? 'int64_array' : 'int_array'), 'Unsupported type for ' + key + '.');
      const start = field(wrapper,'$data',false);
      const rows = start < 0 ? [] : items(start);
      return {start, rows, values: rows.map(p => integer(p,bits))};
    }
    return {field, items, integer, column, token, end};
  }

  function savedVehicles(text) {
    const s = spans(text);
    const records = s.items(s.field(s.field(s.field(0,'$0x7a47cb05'),'$0x7e56d644'),'$0x74b31be3'));
    const ids = new Set();
    for (const row of records) {
      const id = s.integer(s.field(row,'$0x1b60404d'),32);
      requireThat(id !== 0n && !ids.has(id), 'Invalid or duplicate saved vehicle identifier.');
      ids.add(id);
      requireThat(s.integer(s.field(row,'$0x68c27e33'),32) === 1n, 'Unsupported saved vehicle version.');
      const crc = s.integer(s.field(row,'$0x5405a4f4'),32);
      const payload = s.field(row,'$0x08ccb621');
      requireThat(JSON.parse(s.token(s.field(payload,'$content'))) === 'char_array', 'Unsupported vehicle payload type.');
      const packed = JSON.parse(s.token(s.field(payload,'$data')));
      requireThat(Array.isArray(packed) && packed.length >= 50 && packed.length <= 65536 &&
        packed.every(v => Number.isInteger(v) && v >= -128 && v <= 255), 'Invalid packed vehicle bytes.');
      const body = Uint8Array.from(packed), words = new DataView(body.buffer);
      requireThat(words.getUint32(0,true) === body.length && words.getUint32(4,true) === 0 &&
        words.getUint32(8,true) === 10 && words.getUint32(12,true) === 1, 'Invalid saved vehicle header.');
      let sum = 0xffffffff;
      for (const byte of body) {
        sum ^= byte;
        for (let i = 0; i < 8; i++) sum = (sum >>> 1) ^ ((sum & 1) ? 0xedb88320 : 0);
      }
      requireThat(BigInt((~sum) >>> 0) === crc, 'Stored vehicle body failed its CRC check.');
    }
    return ids;
  }

  function readInventory(bytes) {
    const container = layout(bytes);
    const {text} = container.inventory;
    const s = spans(text), {field, column} = s;
    const groups = s.items(field(field(field(0,'$0x7a47cb05'),'$0xd3f59a5e'),'$0x789bdd41'));
    const owners = groups.filter(g => s.token(field(g,'$0x3e226822')) === '-1073741822');
    requireThat(owners.length === 1, 'The save must contain one primary vehicle inventory.');
    const owner = owners[0], primary = field(owner, '$0x' + tableKeys[0]);
    const saved = savedVehicles(container.vehicles);
    const links = column(field(owner,'$0x6ebbccb1'),'$0xd65b1f97',32).values.filter(id => id !== 0n);
    requireThat(new Set(links).size === links.length && links.every(id => saved.has(id)), 'A vehicle inventory link is missing or ambiguous.');
    const reg = column(owner,registerKey,64), ids = column(primary,idKey,64);
    const tags = column(primary,'$0xbe8e255c',32).values, kinds = column(primary,'$0x12ae4287',32).values;
    const parents = column(primary,parentKey,32).values;
    const combined = column(owner,'$0xabb1e011',32).values;
    requireThat(reg.start >= 0 && reg.values.length > 0, 'The owner has no parent register.');
    requireThat([tags,kinds,parents].every(v => v.length === ids.values.length),'The property inventory columns disagree.');
    requireThat(new Set(ids.values).size === ids.values.length, 'Duplicate primary inventory item identifiers.');
    requireThat(new Set(combined).size === combined.length && combined.every(v => v <= 0x7fffffffn), 'The combined inventory index is ambiguous.');
    const index = new Set(combined), byId = new Map(ids.values.map((id,row) => [id,row]));
    const parentOf = row => byId.get(reg.values[Number(parents[row])]);
    const has = (row,tag,kind) => row !== undefined && tags[row] === BigInt(tag) && kinds[row] === BigInt(kind);
    const active = row => index.has(BigInt(16 * row + 1));
    const registered = id => reg.values.reduce((n,value) => n + Number(value === id),0);

    const references = new Map(), records = new Map(), ownerReferences = new Map();
    const count = (map,key) => map.set(key,(map.get(key) || 0) + 1);
    for (const group of groups) {
      const groupRegister = column(group,registerKey,64,false).values;
      for (const id of groupRegister) {
        count(references,id);
        if (group === owner) count(ownerReferences,id);
      }
      for (const key of tableKeys) {
        const table = field(group,'$0x' + key,false);
        if (table < 0) continue;
        const tableIds = column(table,idKey,64,false).values;
        for (const id of tableIds) count(records,id);
        if (group === owner) {
          const parentIndices = column(table,parentKey,32).values;
          requireThat(parentIndices.length === tableIds.length && parentIndices.every(i => i < BigInt(reg.values.length)),
            'An inventory row has an invalid parent index.');
        }
      }
    }
    const owned = new Map();
    for (let row = 0; row < ids.values.length; row++) {
      if (kinds[row] !== 0xe99f1e83n) continue;
      const properties = parentOf(row), actor = parentOf(properties);
      if (has(properties,0xbad2e902,0x7802a00f) && has(actor,0x48c58e62,0xa1212100) && parentOf(actor) === actor) {
        const key = tags[row];
        if (!owned.has(key)) owned.set(key,[]);
        owned.get(key).push([row,properties,actor]);
      }
    }
    return {container,s,ids,reg,tags,kinds,registered,parentOf,active,owned,ownerReferences,references,records};
  }

  // Exact intermediate column values documented for these five garages. The
  // other source properties may only use an observed intermediate record type,
  // under their actual uniquely owned property and the exact registered source.
  const intermediates = new Map([
    [0x85e736e9n,[0x29a5f3a0n,0xbbaa729fn]],
    [0x25797657n,[0x204cfc5an,0x8d67a626n]],
    [0x6b73f22bn,[0xfb720888n,0x8d67a626n]],
    [0x4035403bn,[0x2e05a8a7n,0x8d67a626n]],
    [0x7223969an,[0x8c8d5df7n,0x8d67a626n]]
  ]);

  function purchasePath(ctx,garageTag,sourceTag,sourceKind) {
    const {ids,reg,tags,kinds,registered,parentOf,active,owned,ownerReferences,references,records} = ctx;
    const propertiesForTag = owned.get(garageTag) || [];
    requireThat(propertiesForTag.length === 1, 'A unique owned garage 0x' + garageTag.toString(16).toUpperCase() + ' could not be identified.');
    const [property,properties,actor] = propertiesForTag[0], purchases = [];
    for (let row = 0; row < ids.values.length; row++) {
      if (tags[row] !== sourceTag || kinds[row] !== sourceKind) continue;
      const intermediate = parentOf(row), profile = intermediates.get(garageTag);
      if (parentOf(intermediate) === property) {
        requireThat(intermediate !== undefined && (profile
          ? tags[intermediate] === profile[0] && kinds[intermediate] === profile[1]
          : (kinds[intermediate] === 0xbbaa729fn || kinds[intermediate] === 0x8d67a626n)),
          'The owned garage has an unsupported intermediate storage record.');
        purchases.push([row,intermediate]);
      } else {
        requireThat(registered(ids.values[row]) === 0, 'Another registered purchase would make the garage parent ambiguous.');
      }
    }
    requireThat(purchases.length === 1, 'The owned garage must have one matching saved purchase record.');
    const [purchase,intermediate] = purchases[0];
    requireThat([purchase,intermediate,property,properties,actor].every(active), 'The garage ownership chain is missing its inventory index.');
    for (const row of [intermediate,property,properties,actor]) {
      requireThat(ownerReferences.get(ids.values[row]) === 1 && (row === actor || records.get(ids.values[row]) === 1), 'The garage ownership chain has an ambiguous parent.');
    }
    const guid = ids.values[purchase], positions = reg.values.flatMap((id,p) => id === guid ? [p] : []);
    requireThat(positions.length <= 1, 'The garage purchase has duplicate parent register entries.');
    requireThat(records.get(guid) === 1 && (references.get(guid) || 0) === positions.length,
      'The garage purchase identifier is shared with another inventory.');
    return {purchase,guid,positions};
  }

  function analyze(bytes) {
    const ctx = readInventory(bytes);
    const {container,s,reg,ids} = ctx;
    const {purchase,guid,positions} = purchasePath(ctx,0x85e736e9n,0xb614395bn,0x48c26615n);
    const state = positions.length ? 'prepared' : 'ready';
    const result = {state, garage, purchaseId: guid.toString(), purchaseRow: purchase,
      registerPosition: positions.length ? positions[0] : reg.values.length,
      reason: positions.length ? 'The existing garage purchase is already registered.' : 'The owned garage has a unique saved purchase ready to register.'};
    const last = reg.rows[reg.rows.length - 1];
    return {container, result, insertion: s.end(last), textToAdd: ',' + s.token(ids.rows[purchase])};
  }

  function ownedDestinations(input) {
    const hex = v => v.toString(16).padStart(8,'0');
    try {
      const ctx = readInventory(inputBytes(input)), available = [];
      // These are the three source pairs present in the newly archived indoor
      // records. A tag match alone never confers garage ownership.
      for (const propertyTag of ctx.owned.keys()) {
        for (const sourceTag of [0xb614395bn,0x87d55cden,0xfb904456n]) {
          const sourceKind = 0x48c26615n;
          try {
            const {positions} = purchasePath(ctx,propertyTag,sourceTag,sourceKind);
            if (positions.length === 1) available.push({garage:hex(propertyTag),sourceTag:hex(sourceTag),sourceKind:hex(sourceKind)});
          } catch { /* No unique eligible path for this property and source. */ }
        }
      }
      return available;
    } catch { return []; }
  }

  function inspect(input) {
    try { return analyze(inputBytes(input)).result; }
    catch (e) { return {state:'unavailable',reason:String(e.message || e)}; }
  }
  function prepare(input) {
    const bytes = inputBytes(input), {container,result,insertion,textToAdd} = analyze(bytes);
    if (result.state === 'prepared') return new Uint8Array(bytes);
    const inv = container.inventory, delta = encoder.encode(textToAdd);
    const insertAt = inv.start + encoder.encode(inv.text.slice(0,insertion)).length;
    const newEnd = container.end + delta.length;
    const total = container.fixedFooter ? newEnd + bytes.length - container.end : align16(newEnd + 1);
    requireThat(total <= 0xffffffff, 'JSAV output exceeds its 32-bit size limit.');
    const out = new Uint8Array(total);
    out.set(bytes.subarray(0,insertAt));
    out.set(delta,insertAt);
    out.set(bytes.subarray(insertAt,container.end),insertAt + delta.length);
    const view = new DataView(out.buffer);
    for (const block of container.blocks) {
      if (block.start > inv.start) view.setUint32(block.entry + 12,block.start + delta.length,true);
      if (block.id === inventoryId) view.setUint32(block.entry + 16,block.length + delta.length,true);
    }
    const verified = analyze(out).result;
    requireThat(verified.state === 'prepared' && verified.purchaseId === result.purchaseId && verified.registerPosition === result.registerPosition,
      'Garage preparation did not pass its reopen check.');
    return out;
  }
  root.GaragePreparation = Object.freeze({inspect,prepare,ownedDestinations});
  if (typeof module !== 'undefined' && module.exports) module.exports = root.GaragePreparation;
})(globalThis);

// Preserve every archive entry other than the single story slot selected in the garage tool.
const GarageArchive = (() => {
    const MAX_ARCHIVE = 256 * 1024 * 1024, MAX_STORY = 64 * 1024 * 1024;
    const view = bytes => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const decoder = new TextDecoder('utf-8', {fatal:true});
    const crcTable = Uint32Array.from({length:256}, (_,i) => {
        let c=i;
        for (let bit=0; bit<8; bit++) c=(c>>>1)^((c&1)?0xedb88320:0);
        return c>>>0;
    });
    function crc(bytes) {
        let c=0xffffffff;
        for(const n of bytes) c=(c>>>8)^crcTable[(c^n)&255];
        return (c^0xffffffff)>>>0;
    }
    function requireValue(condition, message='This ZIP has an unsupported or damaged directory.') {
        if(!condition) throw new Error(message);
    }
    function storyLocation(path) {
        const parts=path.split('/'), name=parts.pop();
        // Browser downloads and editor exports suffix the filename before its extension.
        const key=name.toLowerCase().replace(/(?:(?:_bank_edited|_edited)| *\(\d+\))+(?=\.dat$|$)/g,'');
        if(!/^(?:sarc00(?:0\d|1[0-4])|memory\.dat)$/.test(key))return null;
        const slotId=key==='memory.dat'?'autosave':'manual';
        const folder=(parts.at(-1)||'').toLowerCase().replace(/^sdimg_/,'');
        const structured=folder===(slotId==='autosave'?'sce_sdmemory':'savedata'+key);
        if(structured)parts.pop();
        else if(parts.some(part=>/^sdimg_/i.test(part)))return null;
        return {name,key,slotId,structured,root:parts.join('/')};
    }
    function open(bytes, filename, classifyRenamed) {
        requireValue(bytes.length>=16 && bytes.length<=MAX_ARCHIVE,'Choose a decoded story save or a ZIP up to 256 MB.');
        const b=view(bytes);
        if(b.getUint32(0,true)===0x5641534a) {
            requireValue(bytes.length<=MAX_STORY,'The decoded story file is too large.');
            return {bytes,filename,raw:true,slots:[{name:filename,slotId:storyLocation(filename)?.slotId || 'raw'}]};
        }
        let end=bytes.length-22;
        while(end>=Math.max(0,bytes.length-65557)) {
            if(b.getUint32(end,true)===0x06054b50 && end+22+b.getUint16(end+20,true)===bytes.length) break;
            end--;
        }
        requireValue(end>=Math.max(0,bytes.length-65557),'Choose the decoded save ZIP or its SARC story file.');
        const count=b.getUint16(end+10,true), cd=b.getUint32(end+16,true);
        requireValue(!b.getUint16(end+4,true) && !b.getUint16(end+6,true) && count===b.getUint16(end+8,true) && count<65535 && cd+b.getUint32(end+12,true)===end);
        let cur=cd;const entries=[], offsets=new Set(), names=new Set();
        for(let i=0;i<count;i++) {
            requireValue(cur+46<=end && b.getUint32(cur,true)===0x02014b50);
            const n=b.getUint16(cur+28,true),extra=b.getUint16(cur+30,true),comment=b.getUint16(cur+32,true),next=cur+46+n+extra+comment;
            requireValue(next<=end && b.getUint16(cur+34,true)===0);
            const path=decoder.decode(bytes.subarray(cur+46,cur+46+n));
            const local=b.getUint32(cur+42,true), flags=b.getUint16(cur+8,true), method=b.getUint16(cur+10,true), packed=b.getUint32(cur+20,true), size=b.getUint32(cur+24,true), checksum=b.getUint32(cur+16,true);
            requireValue(local+30<=cd && b.getUint32(local,true)===0x04034b50 && !offsets.has(local) && !names.has(path));
            offsets.add(local);names.add(path);
            const lName=b.getUint16(local+26,true), lExtra=b.getUint16(local+28,true),data=local+30+lName+lExtra;
            requireValue(data+packed<=cd && path===decoder.decode(bytes.subarray(local+30,local+30+lName)) && flags===b.getUint16(local+6,true) && method===b.getUint16(local+8,true));
            const location=storyLocation(path) || classifyRenamed?.(path);
            if(!(flags&8))requireValue(b.getUint32(local+14,true)===checksum && b.getUint32(local+18,true)===packed && b.getUint32(local+22,true)===size);
            let localEnd=data+packed;
            if(flags&8) {
                const valid = at => at+12<=cd && b.getUint32(at,true)===checksum && b.getUint32(at+4,true)===packed && b.getUint32(at+8,true)===size;
                if(localEnd+4<=cd && b.getUint32(localEnd,true)===0x08074b50 && valid(localEnd+4))localEnd+=16;
                else {requireValue(valid(localEnd));localEnd+=12;}
            }
            entries.push({...location,path,cur,local,data,localEnd,flags,method,packed,size,checksum});cur=next;
        }
        requireValue(cur===end);
        const ordered=[...entries].sort((a,c)=>a.local-c.local);
        requireValue(ordered.every((e,i)=>e.localEnd<=(ordered[i+1]?.local??cd)));
        const candidates=entries.filter(e=>e.name), structured=candidates.filter(e=>e.structured);
        const roots=new Set((structured.length?structured:candidates).map(e=>e.root));
        requireValue(roots.size,'No decoded manual save or autosave was found in this ZIP.');
        requireValue(roots.size===1,'This ZIP contains several save folders. Choose the ZIP for one save set.');
        const slots=candidates.filter(e=>roots.has(e.root)).sort((a,c)=>Number(a.slotId==='autosave')-Number(c.slotId==='autosave'));
        requireValue(new Set(slots.map(e=>e.key)).size===slots.length,'This ZIP contains duplicate copies of a story slot. Choose a ZIP with one copy of each slot.');
        for(const e of slots)requireValue(!(e.flags&1) && (e.method===0||e.method===8) && e.size>=16 && e.size<=MAX_STORY,'The story member is encrypted, too large, or has an unsupported compression method.');
        return {bytes,filename,entries,slots,end,cd,raw:false};
    }
    async function read(file,entry) {
        if(file.raw)return file.bytes;
        const packed=file.bytes.subarray(entry.data,entry.data+entry.packed);
        let output=packed;
        if(entry.method===8) {
            const stream=new Blob([packed]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader();
            output=new Uint8Array(entry.size);let at=0;
            while(true) {
                const {done,value}=await stream.read();if(done)break;
                if(at+value.length>output.length){await stream.cancel();throw new Error('The story size does not match its ZIP entry.');}
                output.set(value,at);at+=value.length;
            }
            requireValue(at===entry.size);
        }
        requireValue(output.length===entry.size && crc(output)===entry.checksum,'The saved story member failed its CRC check.');return output;
    }
    function replace(file,entry,story) {
        if(file.raw)return story;
        const old=file.bytes,head=old.slice(entry.local,entry.data),h=view(head),checksum=crc(story);
        // STORE the edited story so export can run without a compressor. All other local entries are copied verbatim.
        h.setUint16(6,entry.flags&~14,true);h.setUint16(8,0,true);h.setUint32(14,checksum,true);h.setUint32(18,story.length,true);h.setUint32(22,story.length,true);
        const delta=head.length+story.length-(entry.localEnd-entry.local),central=old.slice(file.cd,file.end),c=view(central);
        for(const row of file.entries){
            const at=row.cur-file.cd;
            if(row===entry){c.setUint16(at+8,entry.flags&~14,true);c.setUint16(at+10,0,true);c.setUint32(at+16,checksum,true);c.setUint32(at+20,story.length,true);c.setUint32(at+24,story.length,true);}
            if(row.local>entry.local)c.setUint32(at+42,row.local+delta,true);
        }
        const tail=old.slice(file.end);view(tail).setUint32(16,file.cd+delta,true);
        const result=new Uint8Array(old.length+delta);let at=0;
        for(const part of [old.subarray(0,entry.local),head,story,old.subarray(entry.localEnd,file.cd),central,tail]){result.set(part,at);at+=part.length;}
        requireValue(at===result.length);return result;
    }
    return {open,read,replace};
})();

(() => {
    const box = $('garage-setup');
    const picker = $('garage-file'), slot = $('garage-slot'), output = $('garage-download'), status = $('garage-status');
    let source = null, revision = 0, downloadURL = '', ticket = 0;
    function clearOutput() {
        if(downloadURL)URL.revokeObjectURL(downloadURL);
        downloadURL=''; output.hidden=true; output.removeAttribute('href');
    }
    function reset() {
        revision++; ticket++; clearOutput(); source=null;picker.value='';slot.replaceChildren();
        $('garage-slot-label').hidden=true;status.textContent='';$('garage-build').disabled=true;
    }
    let requestedSlot;
    document.addEventListener('prepare-vehicle-garage',event=>{
        reset();requestedSlot=event.detail?.slotId || $('scope').value;
        $('garage-context').textContent=loaded.name+' · '+(slotNames[requestedSlot] || 'Choose a story slot');
        $('garage-pending').hidden=!drafts.size;
        if(drafts.size)$('garage-pending').textContent='Export your '+drafts.size+' pending '+(drafts.size===1?'edit':'edits')+' first to include them in the garage copy.';
        picker.disabled=requiresWorkspaceZip(loaded);
        if(picker.disabled)status.textContent='Save a workspace copy in the main editor, then prepare the garage in that ZIP to include all selected files.';
        box.showModal();
    });
    $('garage-close').onclick=()=>box.close();box.onclose=reset;
    async function inspect() {
        const check=++ticket;clearOutput();$('garage-build').disabled=true;
        const selected=slot.value===''?null:source?.slots[Number(slot.value)];
        if(!selected){
            status.textContent='Choose a story slot in this file to check its garage.';
            return;
        }
        status.textContent='Checking this garage…';
        try {
            const raw=await GarageArchive.read(source,selected);
            if(check!==ticket)return;
            const file=source, info=GaragePreparation.inspect(raw);
            const destinations=await VehicleDestinations.check(file,selected,raw,false,picker.files[0]);
            if(check!==ticket)return;
            status.textContent=info.reason+destinations;
            if(info.state==='ready')$('garage-build').disabled=false;
        } catch(e) {if(check===ticket)status.textContent=e.message;}
    }
    picker.onchange=async()=>{
        if(picker.disabled)return;
        const file=picker.files[0],lock=++revision;++ticket;source=null;clearOutput();slot.replaceChildren();
        $('garage-slot-label').hidden=true;$('garage-build').disabled=true;status.textContent='';if(!file)return;
        try {
            if(file.size>256*1024*1024)throw new Error('Choose a save file or decoded ZIP up to 256 MB.');
            const bytes=new Uint8Array(await file.arrayBuffer());if(lock!==revision)return;
            source=GarageArchive.open(bytes,file.name);
            const matches=[];
            source.slots.forEach((s,i)=>{
                const auto=s.slotId==='autosave';
                const label=s.slotId==='raw'?'Decoded story':auto?'Autosave':'Manual story';
                slot.add(new Option(label+' · '+s.name,String(i)));
                if((auto?'autosave':'manual')===requestedSlot) matches.push(i);
            });
            if(source.raw || (source.slots.length===1 && !['autosave','manual'].includes(requestedSlot))) slot.value='0';
            else if(matches.length===1) slot.value=String(matches[0]);
            else {
                const prompt=new Option('Choose story slot…','');
                slot.add(prompt,0);slot.value='';
            }
            $('garage-slot-label').hidden=slot.options.length<2;await inspect();
        }catch(e){if(lock===revision)status.textContent=e.message;}
    };
    slot.onchange=inspect;
    $('garage-build').onclick=async()=>{
        if(!source)return;
        const lock=++ticket, current=source, entry=current.slots[Number(slot.value)];clearOutput();$('garage-build').disabled=true;
        try {
            const original=await GarageArchive.read(current,entry);if(lock!==ticket)return;
            if(GaragePreparation.inspect(original).state!=='ready')throw new Error('Choose a slot with a garage link available to prepare.');
            const edit=GaragePreparation.prepare(original);const result=GarageArchive.replace(current,entry,edit);
            const reopened=GarageArchive.open(result,current.filename), again=reopened.slots.find(e=>e.path===entry.path && e.name===entry.name);
            if(!again || GaragePreparation.inspect(await GarageArchive.read(reopened,again)).state!=='prepared')throw new Error('The prepared garage could not be verified.');
            if(lock!==ticket)return;
            await VehicleDestinations.check(reopened,again,edit,true);
            if(lock!==ticket)return;
            const name=current.raw?current.filename:current.filename.replace(/\.zip$/i,'')+'_garage_ready.zip';
            downloadURL=URL.createObjectURL(new Blob([result],{type:current.raw?'application/octet-stream':'application/zip'}));output.href=downloadURL;output.download=name;output.hidden=false;
            status.textContent='Garage link verified. Download the copy, open it with Open saves…, then select Vehicles. '+(current.raw?'Save a raw file in a separate folder using its original filename.':'');
            output.focus();
        }catch(e){if(lock===ticket){status.textContent=e.message;$('garage-build').disabled=false;}}
    };
})();
