'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const {createHash} = require('node:crypto');
const {deflateRawSync, crc32} = require('node:zlib');

const ui = path.join(__dirname, '..', 'ui');
const shipped = fs.readFileSync(path.join(ui, 'add-items.js'), 'utf8');
const start = shipped.indexOf('const GarageArchive = '), end = shipped.indexOf('\n\n(() => {', start);
assert.ok(start >= 0 && end > start);
vm.runInThisContext(shipped.slice(start,end));
const vehicleFiles = require(path.join(ui, 'vehicle-files.js'));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const source = (bytes, name) => new File([bytes],name);
const story = text => Buffer.concat([Buffer.from('JSAV\x03\0\0\0'),Buffer.alloc(8),Buffer.from(text)]);
const original = story('original'), edited = story('edited');

function zip(rows) {
    const locals=[], directory=[];
    let offset=0;
    for(const [name,data,descriptor] of rows){
        const nameBytes=Buffer.from(name), compressed=deflateRawSync(data), sum=crc32(data);
        const local=Buffer.alloc(30), central=Buffer.alloc(46);
        local.writeUInt32LE(0x04034b50); local.writeUInt16LE(20,4);local.writeUInt16LE(descriptor?8:0,6);
        local.writeUInt16LE(8,8); local.writeUInt16LE(nameBytes.length,26);
        if(!descriptor){local.writeUInt32LE(sum,14);local.writeUInt32LE(compressed.length,18);local.writeUInt32LE(data.length,22);}
        central.writeUInt32LE(0x02014b50);central.writeUInt16LE(20,6);central.writeUInt16LE(descriptor?8:0,8);
        central.writeUInt16LE(8,10);central.writeUInt32LE(sum,16);central.writeUInt32LE(compressed.length,20);
        central.writeUInt32LE(data.length,24);central.writeUInt16LE(nameBytes.length,28);central.writeUInt32LE(offset,42);
        const tail=Buffer.alloc(descriptor?16:0);
        if(descriptor){tail.writeUInt32LE(0x08074b50);tail.writeUInt32LE(sum,4);tail.writeUInt32LE(compressed.length,8);tail.writeUInt32LE(data.length,12);}
        locals.push(local,nameBytes,compressed,tail);directory.push(central,nameBytes);
        offset+=local.length+nameBytes.length+compressed.length+tail.length;
    }
    const cd=Buffer.concat(directory), eocd=Buffer.alloc(22), comment=Buffer.from('fixture metadata');
    eocd.writeUInt32LE(0x06054b50);eocd.writeUInt16LE(rows.length,8);eocd.writeUInt16LE(rows.length,10);
    eocd.writeUInt32LE(cd.length,12);eocd.writeUInt32LE(offset,16);eocd.writeUInt16LE(comment.length,20);
    return Buffer.concat([...locals,cd,eocd,comment]);
}

test('verifies complete source fingerprint and preserves a loose save',async()=>{
    const raw=source(original,'SARC0000');
    await assert.rejects(vehicleFiles.open(raw,'manual',{fingerprint:'0'.repeat(64)}),/differs from the open save/);
    const opened=await vehicleFiles.open(raw,'manual',{fingerprint:hash(original)});
    assert.deepEqual(Buffer.from(opened.story),original);
    assert.deepEqual(Buffer.from(await opened.pack(new Uint8Array(edited))),edited);
    assert.deepEqual(Buffer.from(await raw.arrayBuffer()),original);
    assert.equal(opened.outputName,'SARC0000_edited');
});

test('matches a single-file native loose-set fingerprint and rejects a different member',async()=>{
    const role=Buffer.from('GTA VI loose files v1\0sdimg_SAVEDATASARC0000/SARC0000\0');
    const size=Buffer.alloc(8);size.writeBigUInt64LE(BigInt(original.length));
    const fp=hash(Buffer.concat([role,size,Buffer.from(hash(original),'hex')]));
    const ctx={sourceFiles:['SARC0000'],fingerprint:fp};
    const opened=await vehicleFiles.open(source(original,'SARC0000'),'manual',ctx);
    assert.deepEqual(Buffer.from(opened.story),original);
    await assert.rejects(vehicleFiles.open(source(edited,'SARC0000'),'manual',ctx),/individual decoded story/);
});

test('replaces only selected member in a deflated dual-slot ZIP with a descriptor',async()=>{
    const archive=zip([['A/SARC0000',original,true],['A/memory.dat',story('auto')],['A/sce_sys/extra.bin',Buffer.from([1,2,3,4,5]),true]]);
    const key=hash(archive), target=await vehicleFiles.open(source(archive,'save.zip'),'manual',{fingerprint:key});
    const changed=await target.pack(new Uint8Array(edited));
    const before=GarageArchive.open(archive,'save.zip'), after=GarageArchive.open(changed,'save.zip');
    assert.equal(after.entries[0].method,0);
    assert.deepEqual(Buffer.from(await GarageArchive.read(after,after.entries[0])),edited);
    for(let i=1;i<before.entries.length;i++){
        const old=before.entries[i], fresh=after.entries[i];
        assert.deepEqual(Buffer.from(changed.subarray(fresh.local,fresh.localEnd)),archive.subarray(old.local,old.localEnd));
    }
    assert.deepEqual(Buffer.from(changed.subarray(after.end+22)),archive.subarray(before.end+22));
    assert.equal(hash(archive),key);
    assert.equal(target.outputName,'save_vehicle_edited.zip');
});

test('recognizes a renamed decoded member only through its canonical slot directory',async()=>{
    const archive=zip([['A/sdimg_SAVEDATASARC0000/story-custom.jsav',original],['A/sdimg_sce_sdmemory/memory.dat',story('auto')]]);
    const selected=await vehicleFiles.open(source(archive,'save.zip'),'manual',{fingerprint:hash(archive)});
    assert.deepEqual(Buffer.from(selected.story),original);
    const broken=zip([['A/sdimg_SAVEDATASARC0000/story-custom.jsav',Buffer.alloc(24)],['A/sdimg_sce_sdmemory/memory.dat',story('auto')]]);
    await assert.rejects(vehicleFiles.open(source(broken,'save.zip'),'manual',{fingerprint:hash(broken)}),/packed|unsupported/);
});

test('does not guess among two manuals, and rejects unsafe ZIP paths',async()=>{
    for(const rows of [
        [['SARC0000',original],['SARC0001',original]],
        [['SARC0000',original],['../other',Buffer.from('x')]],
    ]){
        const bytes=zip(rows);
        await assert.rejects(vehicleFiles.open(source(bytes,'save.zip'),'manual',{fingerprint:hash(bytes)}),/uniquely|unsupported path/);
    }
});

test('respects the original packed sidecar fixed-terminator hint',async()=>{
    const name=Buffer.from('SARC0000'), header=Buffer.alloc(24+name.length), packed=Buffer.alloc(0x180);
    header.write('SLAYER1\0');header.writeUInt32LE(1,8);header.writeUInt32LE(name.length,12);
    name.copy(header,16);header.writeBigUInt64LE(BigInt(packed.length),16+name.length);
    packed.write('ASAV');packed.writeUInt32LE(1,4);packed.writeUInt32LE(1,8);packed.writeUInt32LE(3,12);
    packed.writeUInt32LE(0x170,0x14);packed.writeUInt32LE(0x17a,0x18);packed.writeUInt32LE(0x201,0x1c);packed.writeUInt32LE(0x180,0x168);
    const sidecar=Buffer.concat([header,packed]), dir='A/sdimg_SAVEDATASARC0000/';
    const aligned=Buffer.concat([story('PAYLOAD!]\r\n}'),Buffer.alloc(4)]);
    assert.equal(aligned.length,32);
    const bytes=zip([[dir+'SARC0000',aligned],[dir+'chives.dat',sidecar]]);
    const src=await vehicleFiles.open(source(bytes,'case.zip'),'manual',{fingerprint:hash(bytes)});
    const copy=await src.pack(new Uint8Array(aligned)), out=GarageArchive.open(copy,'case.zip');
    assert.deepEqual(Buffer.from(await GarageArchive.read(out,out.slots[0])),Buffer.concat([aligned.subarray(0,-4),Buffer.alloc(5)]));
});

test('native web save declines occupied destinations, checks disk bytes, and handles cancellation',async()=>{
    const src={outputName:'SARC0000_edited',raw:true};
    try{
        globalThis.showSaveFilePicker=async()=>({getFile:async()=>source(original,'SARC0000')});
        await assert.rejects(vehicleFiles.save(edited,src),/unused filename/);
        globalThis.showSaveFilePicker=async()=>{throw new DOMException('cancel','AbortError');};
        assert.deepEqual(await vehicleFiles.save(edited,src),{mode:'cancelled'});
        let saved=Buffer.alloc(0);
        globalThis.showSaveFilePicker=async()=>({name:src.outputName,getFile:async()=>source(saved,src.outputName),
            createWritable:async()=>({write:async b=>{saved=Buffer.from(b);},close:async()=>{}})});
        assert.deepEqual(await vehicleFiles.save(edited,src),{mode:'saved',name:src.outputName});
        assert.deepEqual(saved,edited);
    }finally{delete globalThis.showSaveFilePicker;}
});

test('edits both verified slots atomically, preserving archive companions and source', async () => {
    const auto = story('autosave original');
    const desired = {manual:story('manual verified edit'), autosave:story('autosave verified edit')};
    const bytes = zip([['SARC0000',original,true],['memory.dat',auto],['settings.bin',Buffer.from([23,0,8]),true]]);
    const fingerprint = hash(bytes), opened = await vehicleFiles.open(source(bytes,'pair.zip'),'manual',{fingerprint,feature:'profiles'});
    const replaced = await opened.editSlots(['autosave','manual'], (id, before) => {
        assert.deepEqual(Buffer.from(before), id === 'manual' ? original : auto);
        return desired[id];
    });
    const originalZip = GarageArchive.open(bytes,'pair.zip'), result = GarageArchive.open(replaced,'pair.zip');
    for (const member of result.slots) assert.deepEqual(Buffer.from(await GarageArchive.read(result,member)),desired[member.slotId]);
    const a=originalZip.entries[2], b=result.entries[2];
    assert.deepEqual(Buffer.from(replaced.subarray(b.local,b.localEnd)),bytes.subarray(a.local,a.localEnd));
    assert.equal(hash(bytes),fingerprint);
    await assert.rejects(opened.editSlots(['manual','manual'],()=>edited),/distinct slots/);
    await assert.rejects(opened.editSlots(['manual','autosave'],id=>id==='manual'?desired.manual:new Uint8Array(9)),/could not be verified/);
    assert.equal(hash(bytes),fingerprint);
});

test('preserves data committed to an initially empty destination before the writer opened', async () => {
    let occupied = false, aborted = false, wrote = false;
    globalThis.showSaveFilePicker = async () => ({
        getFile: async () => source(occupied ? original : Buffer.alloc(0), 'shared-name'),
        createWritable: async () => {
            occupied = true;
            return {write:async () => { wrote = true; }, abort:async () => { aborted = true; }};
        },
    });
    try {
        await assert.rejects(vehicleFiles.save(edited, {outputName:'shared-name', raw:true}), /destination acquired data/);
        assert.equal(wrote, false);
        assert.equal(aborted, true);
    } finally { delete globalThis.showSaveFilePicker; }
});
