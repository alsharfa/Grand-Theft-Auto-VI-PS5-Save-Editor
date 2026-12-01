// Lossless removal of an isolated registered vehicle from a decoded PS5 JSAV.
// The caller owns file selection and publication of a separate output copy.
(function (root, factory) {
    const nodeModule = typeof module !== "undefined" && module.exports;
    const api = factory(nodeModule ? require("./story-blocks.js") : root.StoryBlocks);
    if (typeof module !== "undefined" && module.exports) module.exports = api;
    else root.VehicleRemoval = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function (storyBlocks) {
    "use strict";
    const {readDirectory, tokenTree, applySpans, rebuild} = storyBlocks;
    const INV = 0xd3f59a5e, VEH = 0x7e56d644;
    const GROUPS = "$0x789bdd41", OWNER = "$0x3e226822", REGISTRY = "$0xd558e4da", INDEX = "$0xabb1e011";
    const TABLES = ["$0xfc8f2620", "$0x6ebbccb1", "$0xc500ddf4", "$0x9098d12e", "$0x1085013f"];
    const GUID = "$0xb4bfeab1", PARENT = "$0xc5730137", TAG = "$0xbe8e255c", SLOT = "$0x12ae4287";
    const LINK = "$0xd65b1f97", SERIAL = "$0x851442d9", QUANTITY = "$0xe3fead7a";
    const BODY_ROWS = "$0x74b31be3", BODY_ID = "$0x1b60404d", PAYLOAD = "$0x08ccb621";
    const CRC = "$0x5405a4f4", VERSION = "$0x68c27e33";
    const FLAG = "$0x63b44f39", FLAG2 = "$0x953769aa";
    const VEHICLE_COLUMNS = [GUID,PARENT,TAG,SLOT,QUANTITY,FLAG,LINK,SERIAL,FLAG2,"$0x3ac987de",
        "$0xc63eb2eb","$0xb3d46c50","$0xa5a2cfed","$0x28ce0fff","$0xfb1eff6a","$0xb4ca9f4d",
        "$0xa0481ea1","$0xcba9e511","$0x6a775761"];
    const encoder = new TextEncoder();
    const hex = n => n.toString(16).padStart(8,"0");
    function requireValue(ok, message) { if (!ok) throw Error(message); }
    function view(bytes) { return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength); }
    function field(node, name) {
        requireValue(node && node.fields && node.fields.has(name),"Missing vehicle inventory field "+name+".");
        return node.fields.get(name);
    }
    function sameFields(node, keys) {
        return node && node.fields && node.fields.size === keys.length && keys.every(k => node.fields.has(k));
    }
    function tok(text,node) { return text.slice(node.begin,node.end); }
    function integer(text,node) {
        const s=tok(text,node);
        requireValue(/^-?\d{1,20}$/.test(s),"Invalid integer in vehicle data.");
        return BigInt(s);
    }
    function guidWord(text,node) {
        const n=integer(text,node);
        requireValue(n>=-9223372036854775808n && n<=18446744073709551615n,"GUID exceeds its native 64-bit width.");
        return BigInt.asUintN(64,n);
    }
    function word(text,node) {
        const n=integer(text,node);
        requireValue(n>=-2147483648n && n<=4294967295n,"Vehicle identifier exceeds its native width.");
        return Number(BigInt.asUintN(32,n));
    }
    function column(text, object, name, kind) {
        const n=field(object,name);
        if (kind==="bool") {
            requireValue(n.elements && n.elements.every(x=>/^(?:true|false)$/.test(tok(text,x))),"Unsupported vehicle flag column.");
            return {array:n, elements:n.elements};
        }
        requireValue(n.fields && (sameFields(n,["$content","$data"]) || sameFields(n,["$content"])) &&
            JSON.parse(tok(text,field(n,"$content")))===kind,"Unsupported inventory column "+name+".");
        const arr=n.fields.get("$data");
        requireValue(!arr || arr.elements,"Invalid typed inventory array.");
        return {wrapper:n, array:arr, elements:arr ? arr.elements : []};
    }
    function checkedRoot(b) {
        return field(field(tokenTree(b.text),b.outer),"$0x"+hex(b.id));
    }
    const crcTable=Uint32Array.from({length:256},(_,i)=>{
        let x=i;for(let j=0;j<8;j++) x=(x>>>1)^((x&1)?0xedb88320:0);return x>>>0;
    });
    function readBodies(block) {
        const t=block.text, list=field(checkedRoot(block),BODY_ROWS), byID=new Map();
        requireValue(list.elements,"Unsupported vehicle body list.");
        for(const [row,n] of list.elements.entries()) {
            requireValue(sameFields(n,[BODY_ID,PAYLOAD,CRC,VERSION]) && word(t,field(n,VERSION))===1,"Unsupported vehicle body schema.");
            const id=word(t,field(n,BODY_ID)), payload=field(n,PAYLOAD);
            requireValue(sameFields(payload,["$content","$data"]) && tok(t,field(payload,"$content"))==='"char_array"',"Unsupported vehicle body encoding.");
            const a=field(payload,"$data").elements;
            requireValue(a && a.length>=50 && a.length<=65536,"Unsupported vehicle body size.");
            let crc=0xffffffff;
            const bytes=Uint8Array.from(a, x=>{
                const v=Number(integer(t,x));requireValue(v>=-128 && v<=255,"Invalid vehicle body byte.");
                crc=crcTable[(crc^v)&255]^(crc>>>8);return v;
            });
            const v=view(bytes);
            requireValue(((~crc)>>>0)===word(t,field(n,CRC)) && v.getUint32(0,true)===bytes.length &&
                v.getUint32(4,true)===0 && v.getUint32(8,true)===10 && v.getUint32(12,true)===1,"Vehicle body failed its header or checksum check.");
            requireValue(id && !byID.has(id),"Ambiguous vehicle body link.");
            byID.set(id,{row,model:v.getUint32(20,true)});
        }
        return {list, byID};
    }
    function readInventory(block,bodies) {
        const t=block.text, groups=field(checkedRoot(block),GROUPS).elements;
        requireValue(groups,"Missing inventory groups.");
        const owners=groups.filter(g=>word(t,field(g,OWNER))===0xc0000002);
        requireValue(owners.length===1,"A unique player vehicle inventory is required.");
        const owner=owners[0], carTable=field(owner,TABLES[1]);
        requireValue(sameFields(carTable,VEHICLE_COLUMNS),"Unknown vehicle registration columns.");
        const columns=new Map();
        for(const key of VEHICLE_COLUMNS) {
            const kind=key===GUID||key===QUANTITY?"int64_array":key===FLAG||key===FLAG2?"bool":"int_array";
            columns.set(key,column(t,carTable,key,kind));
        }
        const col=k=>columns.get(k).elements, size=col(GUID).length;
        requireValue([...columns.values()].every(c=>c.elements.length===size),"Vehicle registration columns disagree.");
        const registry=column(t,owner,REGISTRY,"int64_array").elements.map(x=>guidWord(t,x));
        requireValue(new Set(registry).size===registry.length,"Ambiguous parent inventory registry.");
        const tableSizes=[], usedGuids=new Set(), primaryGuids=new Set();
        for(const key of TABLES) {
            const table=field(owner,key), ids=column(t,table,GUID,"int64_array").elements, parents=column(t,table,PARENT,"int_array").elements;
            requireValue(ids.length===parents.length,"Mismatched inventory column lengths.");
            for(let i=0;i<ids.length;i++) {
                const uid=guidWord(t,ids[i]), parent=integer(t,parents[i]);
                requireValue(uid!==0n && !usedGuids.has(uid) && parent>=0 && parent<registry.length,"Invalid vehicle inventory identity or parent.");
                usedGuids.add(uid);
                if(key===TABLES[0])primaryGuids.add(uid);
            }
            tableSizes.push(ids.length);
        }
        const index=column(t,owner,INDEX,"int_array"), numbers=index.elements.map(x=>Number(integer(t,x)));
        requireValue(numbers.length===tableSizes.reduce((sum,n)=>sum+n,0) && new Set(numbers).size===numbers.length,"Incomplete or duplicated inventory index.");
        for(const n of numbers) {
            const kind=n%16, row=Math.floor(n/16);
            requireValue(Number.isSafeInteger(n) && n>=0 && n<=2147483647 && kind>=1 && kind<=5 && row<tableSizes[kind-1],"Invalid combined inventory index.");
        }
        const rows=[], usedLinks=new Set(), registrySet=new Set(registry), slotCounts=new Map();
        const purchase=i=>word(t,col(PARENT)[i])+":"+word(t,col(SLOT)[i]);
        for(let i=0;i<size;i++)slotCounts.set(purchase(i),(slotCounts.get(purchase(i))||0)+1);
        for(let i=0;i<size;i++) {
            const id=word(t,col(LINK)[i]);
            if(!id)continue; // Unlinked inventory placeholders have no target body.
            requireValue(bodies.byID.has(id) && !usedLinks.has(id),"Missing or shared registered vehicle body.");
            usedLinks.add(id);
            const guid=guidWord(t,col(GUID)[i]), serial=word(t,col(SERIAL)[i]), body=bodies.byID.get(id);
            const row={i,id,guid,serial,model:body.model,bodyRow:body.row,reason:""};
            if(!primaryGuids.has(registry[word(t,col(PARENT)[i])]) || slotCounts.get(purchase(i))!==1)
                row.reason="The vehicle's purchase slot or parent registration is ambiguous.";
            else if(registrySet.has(guid)) row.reason="This vehicle has an attachment or cargo registration.";
            else if(!serial || serial===0xffffffff || integer(t,col(QUANTITY)[i])!==1n) row.reason="The vehicle's tracking serial or registration quantity is unsupported.";
            rows.push(row);
        }
        return {columns,index,numbers,rows};
    }

    // Match integral JSON tokens at their original precision, including signed
    // aliases of unsigned 32-bit IDs. Detect packed IDs in other byte arrays, too.
    function findReferences(story, rows) {
        const watched=new Map(), packed32=new Map(), packed64=new Map();
        for(const r of rows) {
            r.counts={guid:0,id:0,serial:0};
            for(const [kind,num,width] of [["guid",r.guid,64],["id",r.id,32],["serial",r.serial,32]]) {
                const big=BigInt(num), u=BigInt.asUintN(width,big);
                for(const alias of new Set([String(u),String(BigInt.asIntN(width,big))])) {
                    if(!watched.has(alias)) watched.set(alias,[]);
                    watched.get(alias).push([r,kind]);
                }
                const map=width===32?packed32:packed64, value=width===32?Number(u):u;
                if(!map.has(value))map.set(value,[]);
                map.get(value).push(r);
            }
        }
        function mark(hits,id) {
            if(hits)for(const r of hits)if(r.id!==id)r.packed=true;
        }
        function bytesOf(v,id) {
            if(!Array.isArray(v) || v.length<4)return;
            if(v.some(x=>!Number.isInteger(x)||x< -128||x>255))return;
            const b=Uint8Array.from(v), d=view(b);
            for(let i=0;i<=b.length-4;i++) {
                mark(packed32.get(d.getUint32(i,true)),id);
                mark(packed32.get(d.getUint32(i,false)),id);
                if(i+8<=b.length) {
                    mark(packed64.get(d.getBigUint64(i,true)),id);
                    mark(packed64.get(d.getBigUint64(i,false)),id);
                }
            }
        }
        function packedInventoryIDs(a,id) {
            if(!Array.isArray(a))return;
            let prev;
            for(const value of a) {
                if(!Number.isInteger(value) || value< -2147483648 || value>4294967295) {prev=undefined;continue;}
                const word=value>>>0;
                if(prev!==undefined) {
                    mark(packed64.get((BigInt(prev)<<32n)|BigInt(word)),id);
                    mark(packed64.get((BigInt(word)<<32n)|BigInt(prev)),id);
                }
                prev=word;
            }
        }
        function visit(v,id,depth,isBodies) {
            if(v===null || typeof v!=="object")return;
            requireValue(depth<192,"Story nesting exceeds the inspection limit.");
            if(v.$content==="char_array") {bytesOf(v.$data,id);return;}
            if(v.$content==="int_array") {packedInventoryIDs(v.$data,id);return;}
            if(Array.isArray(v)) {for(const item of v)visit(item,id,depth+1,false);return;}
            for(const key of Object.keys(v)) {
                if(isBodies && key===BODY_ROWS && Array.isArray(v[key])){
                    for(const body of v[key])visit(body,body[BODY_ID]>>>0,depth+1,false);
                } else visit(v[key],id,depth+1,isBodies);
            }
        }
        for(const b of story.blocks) {
            const tokens=/"(?:\\[\s\S]|[^"\\])*"|-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/g;
            let match;
            while((match=tokens.exec(b.text))!==null) {
                let token=match[0];
                if(token[0]==='"' && token.length<=24 && /^"-?\d+"$/.test(token)) token=token.slice(1,-1);
                const hits=watched.get(token);
                if(hits)for(const [r,kind] of hits)r.counts[kind]++;
            }
            visit(JSON.parse(b.text),null,0,b.id===VEH);
        }
        for(const r of rows) {
            if(r.reason)continue;
            if(r.counts.guid!==1 || r.counts.id!==2 || r.counts.serial!==1 || r.packed)
                r.reason="Another saved record refers to this vehicle's identity or tracking serial.";
        }
    }
    function analyze(bytes) {
        const story=readDirectory(bytes), block=id=>story.blocks.find(b=>b.id===id);
        const inv=block(INV), veh=block(VEH);
        requireValue(inv && veh,"Vehicle or inventory block missing.");
        // Token scanning assumes valid JSON, including matching brackets.
        JSON.parse(inv.text);JSON.parse(veh.text);
        const bodies=readBodies(veh), inventory=readInventory(inv,bodies);
        findReferences(story,inventory.rows);
        return {story,inv,veh,bodies,inventory};
    }
    function publicRows(state) {
        return state.inventory.rows.map(r=>({link:hex(r.id),model:hex(r.model),canRemove:!r.reason,reason:r.reason}));
    }
    function deleteElement(list,i) {
        const arr=list.elements;
        requireValue(arr && i>=0 && i<arr.length,"Missing removal target.");
        if(arr.length===1)return [arr[0].begin,arr[0].end,""];
        if(i+1<arr.length)return [arr[i].begin,arr[i+1].begin,""];
        return [arr[i-1].end,arr[i].end,""];
    }
    function outputFor(state,row) {
        const invEdits=[], carRow=row.i, inv=state.inventory;
        for(const c of inv.columns.values()) {
            if(c.elements.length===1 && c.wrapper) {
                // Game-written empty typed columns omit the $data member.
                const kind=tok(state.inv.text,field(c.wrapper,"$content"));
                invEdits.push([c.wrapper.begin,c.wrapper.end,'{"$content":'+kind+'}']);
            } else invEdits.push(deleteElement(c.array,carRow));
        }
        const pos=inv.numbers.indexOf(carRow*16+2);
        // Index deletion and renumbering may touch adjacent values when a
        // packed entry is moved down. Build from the original token fragments.
        let rebuiltIndex="";
        for(const [i,n] of inv.numbers.entries()) if(i!==pos) {
            const text=n%16===2 && Math.floor(n/16)>carRow ? String(n-16) : tok(state.inv.text,inv.index.elements[i]);
            rebuiltIndex+=(rebuiltIndex?",":"")+text;
        }
        invEdits.push([inv.index.array.begin,inv.index.array.end,"["+rebuiltIndex+"]"]);
        const changes=new Map([
            [INV,encoder.encode(applySpans(state.inv.text,invEdits))],
            [VEH,encoder.encode(applySpans(state.veh.text,[deleteElement(state.bodies.list,row.bodyRow)]))]
        ]);
        return rebuild(state.story,changes);
    }
    function remove(bytes,link) {
        requireValue(typeof link==="string" && /^[0-9a-f]{8}$/.test(link),"Choose a saved vehicle link.");
        const before=analyze(bytes), row=before.inventory.rows.find(r=>hex(r.id)===link);
        requireValue(row,"The chosen registration is no longer present.");
        requireValue(!row.reason,row.reason);
        const out=outputFor(before,row), after=analyze(out);
        const expected=before.inventory.rows.filter(r=>r.id!==row.id);
        requireValue(after.inventory.rows.length===expected.length && after.inventory.rows.every((v,i)=>
            v.id===expected[i].id && v.guid===expected[i].guid && v.model===expected[i].model && v.serial===expected[i].serial),
            "Vehicle registration verification failed.");
        requireValue(after.bodies.byID.size===before.bodies.byID.size-1 && !after.bodies.byID.has(row.id) &&
            [...after.bodies.byID].every(([id,b])=>before.bodies.byID.get(id)?.model===b.model),"Vehicle body verification failed.");
        return out;
    }
    return {inspect:bytes=>publicRows(analyze(bytes)), remove};
});
