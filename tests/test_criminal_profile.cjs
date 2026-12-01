// node --test tests/test_criminal_profile.cjs
// Supply decoded paths with CRIMINAL_PROFILE_SAVES (delimited by the OS path separator).
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const profile = require("../ui/criminal-profile-data.js");

const blockId = 0x22a87829, groups = "$0xdad204f6", owner = "$0xacec22be", score = "$0x177caa16";
const owners = {Jason:"0x257e5bac", Lucia:"0x2fe5af54", stranger:"0xfab4432a"};
const jason = `{"${owner}":{"$data":"${owners.Jason}"},"${score}":-11.000000,"cargo":18446744073709551610}`;
const lucia = `{"${score}":-23.000000,"${owner}":"${owners.Lucia}","accent":"é漢"}`;
const stranger = `{"${owner}":{"$data":"${owners.stranger}"},"${score}":-65.000000}`;
const rows = [stranger, lucia, jason];

function fixture(records = rows, padding = "aligned", extra = '') {
    const hex = n => "$0x" + n.toString(16).padStart(8, "0");
    const payload = `{"${groups}":[${records.join(",")}],"weather":-11.000000,"code":"é"${extra}}`;
    const blocks = [
        [0x12, '{"$0x7a47cb05":{"$0x00000012":{"id":18446744073709551615,"escaped":"\\u002f"}}}'],
        [blockId, `{"$0x7a47cb05":{"${hex(blockId)}":${payload}}}`],
        [0x99, '{"$0x24d043f2":{"$0x00000099":{"nested":{"same":-11.000000},"utf8":"ñ"}}}'],
    ];
    const header = Buffer.alloc(Math.ceil((16 + 20 * blocks.length) / 16) * 16);
    header.write("JSAV");
    header.writeUInt32LE(3, 4); header.writeUInt32LE(2, 8); header.writeUInt32LE(1, 12);
    let n = header.length;
    const parts = [header];
    function append(text) { const b = Buffer.from(text); parts.push(b); n += b.length; }
    append('{"CodeSaveBlocks":[\r\n');
    blocks.forEach(([id, text], i) => {
        if (i === 2) append('],\r\n"ScriptSaveBlocks":[\r\n');
        else if (i) append(',\r\n');
        header.writeUInt32LE(id, 16 + 20 * i);
        header.writeUInt32LE(1, 20 + 20 * i);
        header.writeUInt32LE(n, 28 + 20 * i);
        header.writeUInt32LE(Buffer.byteLength(text), 32 + 20 * i);
        append(text);
    });
    append(']\r\n}');
    parts.push(Buffer.alloc(padding === "fixed" ? 5 : 16 - n % 16));
    return Buffer.concat(parts);
}

// Independent directory reader and byte comparison. Do not use the production codec
// for these offsets or for comparing the rest of the edited block.
function stored(input) {
    const b = Buffer.from(input);
    const count = b.readUInt32LE(8) + b.readUInt32LE(12);
    return Array.from({length:count}, (_, i) => {
        const at = 16 + i * 20, off = b.readUInt32LE(at + 12), n = b.readUInt32LE(at + 16);
        return {id:b.readUInt32LE(at), off, bytes:b.subarray(off, off+n)};
    });
}

test("Both owners use their own record even when rows are reordered", () => {
    assert.deepEqual(profile.inspect(fixture()), {Jason:-11,Lucia:-23});
    assert.deepEqual(profile.inspect(fixture([jason,stranger,lucia])), {Jason:-11,Lucia:-23});
    const original = fixture(), snapshot = Buffer.from(original);
    const changed = profile.edit(original, {Jason:0.25, Lucia:-100});
    const expected = fixture([stranger,lucia.replace("-23.000000","-100.000000"),jason.replace("-11.000000","0.250000")]);
    assert.deepEqual(Buffer.from(changed),expected);
    assert.deepEqual(original,snapshot);
    assert.deepEqual(profile.inspect(changed),{Jason:0.25,Lucia:-100});
});

test("Single-character edits move the following block and preserve five-byte and aligned footers", () => {
    for (const footer of ["fixed","aligned"]) {
        let suffix = '';
        let input = fixture(rows,footer,suffix);
        if (footer === "fixed" && input.length % 16 === 0) {
            suffix = ',"x":0'; input = fixture(rows,footer,suffix);
        }
        const changed = profile.edit(input,{Jason:0});
        assert.deepEqual(Buffer.from(changed),fixture([stranger,lucia,jason.replace("-11.000000","0.000000")],footer,suffix));
        const a=stored(input),b=stored(changed);
        assert.deepEqual(a[2].bytes,b[2].bytes);
        assert.equal(b[2].off-a[2].off,-2);
        assert.deepEqual(profile.inspect(changed),{Jason:0,Lucia:-23});
    }
});

test("Missing character or missing field is visible as unavailable and cannot be synthesized", () => {
    const absent = fixture([lucia,stranger]);
    assert.deepEqual(profile.inspect(absent),{Jason:null,Lucia:-23});
    assert.throws(()=>profile.edit(absent,{Jason:0}),/no saved score/);
    const noScore = fixture([jason, `{"${owner}":"${owners.Lucia}"}`]);
    assert.deepEqual(profile.inspect(noScore),{Jason:-11,Lucia:null});
    assert.deepEqual(profile.inspect(profile.edit(noScore,{Jason:-12})),{Jason:-12,Lucia:null});
});

test("Invalid, ambiguous and malformed inputs fail before writing", () => {
    assert.throws(()=>profile.edit(fixture([jason,jason]),{Jason:-12}),/Duplicate player/);
    assert.throws(()=>profile.edit(fixture([jason.replace('"cargo"', '"$0x177caa16":12.000000,"cargo"')]),{Jason:0}),/ambiguous/);
    assert.throws(()=>profile.edit(fixture([jason.replace('-11.000000','"text"')]),{Jason:-3}),/encoding/);
    assert.throws(()=>profile.edit(fixture([jason.replace(owners.Jason,'unknown')]),{Jason:0}),/identifier/);
    const broken=fixture(); broken.writeUInt32LE(4,28);
    assert.throws(()=>profile.edit(broken,{Lucia:0}),/story block/);
    const corruptJson=fixture(); corruptJson[corruptJson.indexOf('"nested":') + 8] = 59;
    assert.throws(()=>profile.edit(corruptJson,{Lucia:-20}),SyntaxError);
    const footer=fixture(); footer[footer.length-1]=255;
    assert.throws(()=>profile.inspect(footer),/footer/);
    assert.throws(()=>profile.edit(fixture(),{Other:1}),/Unknown character/);
});

test("Observed bounds and native precision are explicit; a no-op preserves every byte", () => {
    const input = fixture();
    assert.equal(profile.min,-100); assert.equal(profile.max,0.25);
    for (const value of [-100.01,0.250001,NaN,Infinity,"0",null,false]) {
        assert.throws(()=>profile.edit(input,{Jason:value}),/score from/);
    }
    for (const value of [0.00000001,-99.123456]) assert.throws(()=>profile.edit(input,{Jason:value}),/six-decimal/);
    for (const value of [-99.25,-25,0,0.125,0.25]) assert.equal(profile.inspect(profile.edit(input,{Jason:value})).Jason,value);
    assert.deepEqual(Buffer.from(profile.edit(input,{Jason:-11})),input);
    assert.deepEqual(Buffer.from(profile.edit(input,{})),input);
});

for (const file of (process.env.CRIMINAL_PROFILE_SAVES || "").split(path.delimiter).filter(Boolean)) {
    test("Real file read-back and unrelated block preservation: " + path.basename(file), () => {
        const input=fs.readFileSync(file), scores=profile.inspect(input), original=stored(input);
        for(const name of ["Lucia","Jason"]) {
            if(scores[name]===null) continue;
            const value=scores[name]===profile.min?profile.max:profile.min;
            const output=profile.edit(input,{[name]:value}), result=stored(output);
            assert.deepEqual(profile.inspect(output),{...scores,[name]:value});
            assert.deepEqual(original.map(x=>x.id),result.map(x=>x.id));
            for(let i=0;i<original.length;i++) if(original[i].id!==blockId) assert.deepEqual(original[i].bytes,result[i].bytes);
        }
    });
}
