// Shared boundaries for decoded JSAV v3 stories. Preserve all original bytes outside edited spans.
(function (root, factory) {
    const api = factory();
    if (typeof module !== "undefined" && module.exports) module.exports = api;
    else root.StoryBlocks = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
    "use strict";
    const decoder = new TextDecoder("utf-8", {fatal:true, ignoreBOM:true}), encoder = new TextEncoder();
    const hex = n => n.toString(16).padStart(8,"0");
    function requireValue(ok, message) { if (!ok) throw Error(message); }
    function view(bytes) { return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength); }
    const equal = (a, b) => a.length === b.length && a.every((v, i) => b[i] === v);
    function readDirectory(input) {
        requireValue(input instanceof Uint8Array && input.length >= 16 && input.length <= 64*1024*1024, "Choose a decoded JSAV story file under 64 MiB.");
        const d = view(input), u = off => d.getUint32(off,true);
        requireValue(u(0) === 0x5641534a && u(4) === 3,"This file is not a decoded JSAV v3 story.");
        const code = u(8), script = u(12), count = code + script, end = 16 + count * 20;
        requireValue(count >= 1 && count <= 65536 && end < input.length,"Invalid story block directory.");
        let pos = Math.ceil(end / 16) * 16;
        requireValue(input.subarray(end,pos).every(b=>!b),"Unsupported story directory padding.");
        function consume(str) {
            const expected = encoder.encode(str);
            requireValue(equal(input.subarray(pos,pos+expected.length),expected),"Unsupported story framing.");
            pos += expected.length;
        }
        consume('{"CodeSaveBlocks":[\r\n');
        const blocks = [], ids = new Set();
        for (let i=0; i<count; i++) {
            if(i===code) consume('],\r\n"ScriptSaveBlocks":[\r\n');
            else if(i) consume(',\r\n');
            const at = 16+i*20, id=u(at), off=u(at+12), len=u(at+16);
            requireValue(!ids.has(id) && u(at+4)===1 && u(at+8)===0 && pos===off && len>=4 && len<=input.length-off,"Invalid or ambiguous story block.");
            ids.add(id);
            const text = decoder.decode(input.subarray(off,off+len)), outer = i<code?"$0x7a47cb05":"$0x24d043f2";
            requireValue(text.startsWith('{"'+outer+'":{"$0x'+hex(id)+'":') && text.endsWith("}}"),"Unsupported story block wrapper.");
            blocks.push({id,off,len,at,text,outer});
            pos = off+len;
        }
        if (!script) consume('],\r\n"ScriptSaveBlocks":[\r\n');
        consume(']\r\n}');
        const pad = input.length-pos, aligned = pad===16-pos%16;
        requireValue(input.subarray(pos).every(b=>!b) && (aligned || pad===5),"Unsupported story footer.");
        return {input,blocks,end:pos,fixed:!aligned};
    }

    // The caller validates JSON syntax before requesting exact token boundaries.
    function tokenTree(text) {
        let pos=0, count=0;
        const ws=()=>{while(/[ \t\r\n]/.test(text.charAt(pos)) && pos<text.length) pos++;};
        function stringToken() {
            const begin=pos++;
            while(pos<text.length) {
                const c=text[pos++];
                if(c==='\\') pos++;
                else if(c==='"') return {begin,end:pos};
            }
            throw Error("Unterminated story string.");
        }
        function read(depth) {
            requireValue(depth<=192 && ++count<=1800000,"Story structure exceeds the supported inspection limit.");
            ws();
            const begin=pos, c=text[pos++];
            if(c==='"') {pos--;return stringToken();}
            if(c==='{') {
                const fields=new Map(); ws();
                while(text[pos]!=='}') {
                    const key=stringToken(), name=JSON.parse(text.slice(key.begin,key.end)); ws();pos++;
                    requireValue(!fields.has(name),"The selected story block contains an ambiguous JSON member.");
                    const value=read(depth+1);fields.set(name,value);ws();
                    if(text[pos]===','){pos++;ws();} else break;
                }
                pos++;return {begin,end:pos,fields};
            }
            if(c==='[') {
                const elements=[];ws();
                while(text[pos]!==']') {
                    elements.push(read(depth+1));ws();if(text[pos]===','){pos++;ws();}else break;
                }
                pos++;return {begin,end:pos,elements};
            }
            while(pos<text.length && !/[,\]}\s]/.test(text[pos])) pos++;
            return {begin,end:pos};
        }
        const tree=read(0);return tree;
    }
    function applySpans(s,edits) {
        edits.sort((a,b)=>a[0]-b[0]);let at=0;const out=[];
        for(const [begin,end,newValue] of edits){
            requireValue(begin>=at && end>=begin,"Overlapping save field edits.");
            out.push(s.slice(at,begin),newValue);at=end;
        }
        out.push(s.slice(at));return out.join("");
    }
    function rebuild(story, changed) {
        let length=story.end;
        for(const b of story.blocks)if(changed.has(b.id))length+=changed.get(b.id).length-b.len;
        const result=new Uint8Array(length+(story.fixed?5:16-length%16));
        let orig=0,at=0;
        for(const b of story.blocks){
            const content=changed.get(b.id)||story.input.subarray(b.off,b.off+b.len);
            const gap=story.input.subarray(orig,b.off);result.set(gap,at);at+=gap.length;
            view(result).setUint32(b.at+12,at,true);view(result).setUint32(b.at+16,content.length,true);
            result.set(content,at);at+=content.length;orig=b.off+b.len;
        }
        result.set(story.input.subarray(orig,story.end),at);
        return result;
    }
    return Object.freeze({readDirectory, tokenTree, applySpans, rebuild});
});
