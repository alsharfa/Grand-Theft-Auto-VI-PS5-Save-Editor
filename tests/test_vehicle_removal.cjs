// Run with Node 18+. Optional argument: path to a decoded real story for additional read-only checks.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { inspect, remove } = require("../ui/vehicle-removal.js");
const INV = 0xd3f59a5e, VEH = 0x7e56d644;
const guid="$0xb4bfeab1", parent="$0xc5730137", slot="$0x12ae4287", qty="$0xe3fead7a", link="$0xd65b1f97", serial="$0x851442d9";
const reg="$0xd558e4da", index="$0xabb1e011", tables=["$0xfc8f2620","$0x6ebbccb1","$0xc500ddf4","$0x9098d12e","$0x1085013f"];
const cols=[guid,parent,"$0xbe8e255c",slot,qty,"$0x63b44f39",link,serial,"$0x953769aa","$0x3ac987de","$0xc63eb2eb","$0xb3d46c50","$0xa5a2cfed","$0x28ce0fff","$0xfb1eff6a","$0xb4ca9f4d","$0xa0481ea1","$0xcba9e511","$0x6a775761"];
const ownerID="8800000000000000000", guids=["8800000000000000011","8800000000000000012","8800000000000000013"];
const ids=[0xe167dc01,0xe167dc02,0xe167dc03], serials=[0x73343581,0x73343582,0x73343583];
const names=["e167dc01","e167dc02","e167dc03"];
function crc(bytes) {
    let c=0xffffffff;
    for(const b of bytes){c^=b;for(let i=0;i<8;i++)c=(c>>>1)^(c&1?0xedb88320:0);}
    return (~c)>>>0;
}
const typed=(kind,values)=>values.length?{$content:kind,$data:values}:{$content:kind};
const sign=n=>n|0;
function record(id){
    const b=Buffer.alloc(64);b.writeUInt32LE(64);b.writeUInt32LE(10,8);b.writeUInt32LE(1,12);b.writeUInt32LE(0x734c5e50,20);
    return {"$0x1b60404d":id,"$0x68c27e33":1,"$0x5405a4f4":crc(b),"$0x08ccb621":typed("char_array",[...b])};
}
function fixture(change=()=>{},fixed=false){
    const cars={},groups=[{"$0x3e226822":-1073741822,[reg]:typed("int64_array",[ownerID]),[index]:typed("int_array",[18,1,34,2])}];
    for(const key of cols){
        if(key==="$0x63b44f39" || key==="$0x953769aa")cars[key]=[true,false,true];
        else {
            const values= key===guid?guids:key===qty?[1,1,1]:key===link?ids.map(sign):key===serial?serials:key===slot?[101,102,103]:[0,0,0];
            cars[key]=typed(key===guid||key===qty?"int64_array":"int_array",values);
        }
    }
    for(const [i,k] of tables.entries()){
        groups[0][k]=i===1?cars:{[guid]:typed("int64_array",i===0?[ownerID]:[]),[parent]:typed("int_array",i===0?[0]:[])};
    }
    const side={note:"Original カー",opaque:"number spelling marker"}, vehicle={"$0x74b31be3":ids.map(record)};
    change(groups[0],cars,vehicle,side);
    const all=[[INV,{"$0x789bdd41":groups}],[VEH,vehicle],[7,side]];
    const chunks=[],directory=Buffer.alloc(16+20*all.length);directory.write("JSAV");directory.writeUInt32LE(3,4);directory.writeUInt32LE(3,8);
    chunks.push(directory,Buffer.alloc((16-directory.length%16)%16),Buffer.from('{"CodeSaveBlocks":[\r\n'));
    let at=chunks.reduce((n,b)=>n+b.length,0);
    for(const [i,[id,obj]] of all.entries()){
        if(i){chunks.push(Buffer.from(",\r\n"));at+=3;}
        const wrapper={"$0x7a47cb05":{["$0x"+id.toString(16).padStart(8,"0")]:obj}};
        const bytes=Buffer.from(JSON.stringify(wrapper).replace(/"(8800000000000000\d+)"/g,"$1").replace(/"integer:(-?\d+)"/g,"$1").replace('"number spelling marker"',"2.500e+01"));
        directory.writeUInt32LE(id,16+20*i);directory.writeUInt32LE(1,20+20*i);directory.writeUInt32LE(at,28+20*i);directory.writeUInt32LE(bytes.length,32+20*i);chunks.push(bytes);at+=bytes.length;
    }
    chunks.push(Buffer.from('],\r\n"ScriptSaveBlocks":[\r\n]\r\n}'));at+=chunks.at(-1).length;
    chunks.push(Buffer.alloc(fixed?5:16-at%16));
    return Buffer.concat(chunks);
}
function readBlocks(bytes){
    const b=Buffer.from(bytes), result=new Map();
    const n=b.readUInt32LE(8)+b.readUInt32LE(12);
    for(let i=0;i<n;i++) {const at=16+20*i,off=b.readUInt32LE(at+12),len=b.readUInt32LE(at+16);result.set(b.readUInt32LE(at),b.subarray(off,off+len));}
    return result;
}
function assertOutput(input,target){
    const original=Buffer.from(input), a=inspect(original), b=remove(input,target), actual=inspect(b);
    assert.deepEqual(actual.map(r=>[r.link,r.model]),a.filter(r=>r.link!==target).map(r=>[r.link,r.model]));
    const inBlocks=readBlocks(input),outBlocks=readBlocks(b);
    assert.deepEqual([...inBlocks.keys()],[...outBlocks.keys()]);
    for(const [id,data] of inBlocks)if(id!==INV && id!==VEH)assert.deepEqual(data,outBlocks.get(id));
    assert.deepEqual(Buffer.from(input),original);
    return b;
}
for(const fixed of [false,true]){
    const b=fixture(undefined,fixed);
    assert.deepEqual(inspect(b).map(r=>r.canRemove),[true,true,true]); // identical models, distinct registrations
    for(const [i,n] of names.entries()){
        const blocks=readBlocks(assertOutput(b,n)), t=blocks.get(INV).toString();
        assert.ok(!t.includes(guids[i]));
        for(const g of guids.filter((_,i2)=>i2!==i))assert.ok(t.includes(g));
        const root=JSON.parse(t)["$0x7a47cb05"]["$0xd3f59a5e"]["$0x789bdd41"][0];
        const expected=[18,1,34,2].filter(v=>v!==16*i+2).map(v=>v%16===2 && v>16*i+2?v-16:v);
        assert.deepEqual(root[index].$data,expected);
    }
    const b2=remove(remove(b,names[1]),names[0]), empty=remove(b2,names[2]);
    assert.deepEqual(inspect(empty),[]);
    assert.throws(()=>remove(b2,names[1]));
}
// GUIDs are bit patterns; signed and unsigned spellings can coexist in a file.
const highBit="integer:18446744073709551601";
const negativeGuid=(g,c)=>{
    c[guid].$data=[...c[guid].$data];
    g[tables[0]][guid].$data=[highBit];
    g[reg].$data=["integer:-15"];
    // Put the car under a different primary GUID. Its own GUID is unregistered.
    c[guid].$data[0]="integer:-17";
};
const high=fixture(negativeGuid);
assert.equal(inspect(high)[0].canRemove,true);
assertOutput(high,names[0]);
const externalHigh=fixture((g,c,v,s)=>{negativeGuid(g,c);s.reference="integer:18446744073709551599";});
assert.equal(inspect(externalHigh)[0].canRemove,false);
const duplicateHigh=fixture((g,c)=>{negativeGuid(g,c);c[guid].$data[1]="integer:18446744073709551599";});
assert.throws(()=>inspect(duplicateHigh),/identity/);
const tooWide=fixture((g,c)=>{negativeGuid(g,c);c[guid].$data[0]="integer:18446744073709551616";});
assert.throws(()=>inspect(tooWide),/width/);
for(const change of [
    (g,c,v,s)=>{s.tracking=ids[0];},
    (g,c,v,s)=>{s.tracking=String(serials[0]);},
    (g,c,v,s)=>{s.tracking=typed("char_array",[0x01,0xdc,0x67,0xe1]);},
    (g,c,v,s)=>{s.tracking=typed("int_array",[Number(BigInt(guids[0])&0xffffffffn),Number(BigInt(guids[0])>>32n)]);},
    g=>{g[reg].$data.push(guids[0]);},
]){
    const b=fixture(change);assert.equal(inspect(b)[0].canRemove,false);assert.throws(()=>remove(b,names[0]));
}
for(const change of [
    g=>{g[index].$data[0]=2;},
    (g,c)=>{c.extra=typed("int_array",[0,0,0]);},
    (g,c)=>{c[link].$data[0]=c[link].$data[1];},
    (g,c,v)=>{v["$0x74b31be3"][0]["$0x5405a4f4"]++;},
])assert.throws(()=>inspect(fixture(change)));
console.log("PASS synthetic removal, first/middle/last, all registrations removed, signed aliases, duplicate models, external references, fixed/aligned footers, CRC and index rejection");
if(process.argv[2]){
    const source=fs.readFileSync(process.argv[2]), rows=inspect(source);
    for(const r of rows){
        if(r.canRemove)assertOutput(source,r.link);
        else assert.throws(()=>remove(source,r.link));
    }
    console.log("PASS real save:",rows.length,"registered;",rows.filter(r=>r.canRemove).length,"independently removed and reopened");
}
