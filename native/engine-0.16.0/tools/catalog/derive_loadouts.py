"""Derive transferable stock weapon trees and owned socket choices from a decoded JSAV and its item catalog."""
import argparse
import collections
import json
import struct
from pathlib import Path

TABLES = ["$0x" + x for x in ("fc8f2620", "6ebbccb1", "c500ddf4", "9098d12e", "1085013f")]
GUID, PARENT, ITEM, SLOT, QUANTITY, FLAG = ["$0x" + x for x in ("b4bfeab1", "c5730137", "be8e255c", "12ae4287", "e3fead7a", "63b44f39")]
BASE = {QUANTITY: 1, FLAG: False, "$0x4b22373a": 0, "$0xc0251e62": 0xffffffff,
        "$0x73d707b5": 0, "$0xce559722": 0, "$0xc84eb3e9": True,
        "$0x0882cd47": True, "$0x590ad213": False}
HOLSTERED = 0x7a78c04d
def rows(table):
    columns = {k: v.get("$data",[]) if isinstance(v, dict) else v for k, v in table.items()}
    return [dict(zip(columns, values)) for values in zip(*columns.values(), strict=True)]

def inventory(blob):
    tag, version, a, b = struct.unpack_from("<4sIII", blob)
    assert (tag,version)==(b"JSAV",3)
    blocks=[struct.unpack_from("<5I",blob,16+i*20) for i in range(a+b)]
    (entry,)=[e for e in blocks if e[0]==0xd3f59a5e]
    start,size=entry[3:]
    return json.loads(blob[start:start+size])["$0x7a47cb05"]["$0xd3f59a5e"]["$0x789bdd41"]

def infer_part_names(fits, lookup, labels):
    """Resolve only unique Jenkins matches under the known model and an observed socket family."""
    def mix(value, segment):
        for byte in segment.encode("ascii"):
            value = (value + byte) & 0xffffffff
            value = (value + (value << 10)) & 0xffffffff
            value ^= value >> 6
        return value

    def finish(value):
        value = (value + (value << 3)) & 0xffffffff
        value ^= value >> 11
        return (value + (value << 15)) & 0xffffffff

    parts = {int(i,16): r["internal"].lower().split("_") for (i,d),r in lookup.items()
             if d == "component" and r.get("internal","").lower().startswith("weaponmod_")}
    sockets = {bits[3] for bits in parts.values() if len(bits)>=5}
    variants = {bits[4] for bits in parts.values() if len(bits)>=5} | {"extended","large","modern"}
    by_model = collections.defaultdict(lambda: collections.defaultdict(set))
    for (w, kit, kit_slot, socket), values in fits.items():
        if len(values)>1:
            by_model[w][socket].update(values)
    matches = collections.defaultdict(set)
    for w, per_socket in by_model.items():
        model=lookup.get((f"{w:08x}", "spec"),{}).get("internal","").lower().split("_")
        if len(model)<4 or model[0]!="weaponspec":
            continue
        prefix="weaponmod_"+"_".join(model[1:3])+"_"
        for family in sockets:
            possible=set()
            for values in per_socket.values():
                named_families={parts[id][3] for id in values if id in parts and len(parts[id])>=5}
                if not named_families or family in named_families:
                    possible.update(values)
            if not possible:
                continue
            partial=mix(0,prefix+family+"_")
            for variant in variants:
                seed=mix(partial,variant+"_")
                for index in range(1,13):
                    suffix=f"{index:02d}"
                    id=finish(mix(seed,suffix))
                    if id in possible and (id not in labels or "0x" in labels[id]):
                        matches[id].add(f"{prefix}{family}_{variant}_{suffix}")
    return {id:next(iter(names)) for id,names in sorted(matches.items()) if len(names)==1}


def derive(blob, catalog):
    lookup={(x["id"],x["domain"]):x for x in catalog if "id" in x}
    loadouts={}
    accepted=collections.defaultdict(set)
    models={}
    labels={}
    socket_names={}
    for group in inventory(blob):
        owner=group["$0x3e226822"] & 0xffffffff
        if owner not in (0xc0000002,0xc0000003):
            continue
        tables=[rows(group[key]) for key in TABLES]
        parents=group["$0xd558e4da"]["$data"]
        index=group["$0xabb1e011"]["$data"]
        assert sorted(index)==sorted((row<<4)+table+1 for table,t in enumerate(tables) for row in range(len(t)))
        known={int(v["$data"],16) for v in group["$0x62edb0ef"]}
        by=collections.defaultdict(list)
        for ti,table in enumerate(tables):
            for r in table:
                by[parents[r[PARENT]]].append((ti,r))
        (collection,)=[r for r in tables[0] if r[ITEM]==0x7a2bba25 and r[SLOT]==0x5ff915fb]
        for w in tables[2]:
            wid=w[ITEM]
            model=lookup.get((f"{wid:08x}","spec"),{})
            family=model.get("internal","").lower()
            if not any(family.startswith("weaponspec_"+s+"_") for s in ("pistol","revolver","tacrifle","autorifle","shotgun","sniper","melee")):
                continue
            if w[SLOT]!=HOLSTERED or parents[w[PARENT]]!=collection[GUID] or w[QUANTITY]!=1 or w["$0x37cd3fc1"]!=owner:
                continue
            models[wid]=model["name"]
            tree=[]
            valid=wid in known
            for kt,k in by[w[GUID]]:
                if kt!=0 or k[QUANTITY]!=1:valid=False;continue
                kitslot=k[SLOT]
                tree.append([k[ITEM],kitslot,0,k[FLAG]])
                kit_num=len(tree)
                for pt,p in by[k[GUID]]:
                    if pt!=0 or p[QUANTITY]!=1 or by[p[GUID]]:valid=False;continue
                    tree.append([p[ITEM],p[SLOT],kit_num,p[FLAG]])
                    accepted[wid,k[ITEM],kitslot,p[SLOT]].add(p[ITEM])
                    detail=lookup.get((f"{p[ITEM]:08x}","component"),{})
                    if detail:
                        labels[p[ITEM]]=detail["name"]
                        bits=detail.get("internal","").lower().split("_")
                        if len(bits)>=5 and bits[0]=="weaponmod":
                            s=bits[3]
                            socket_names.setdefault(p[SLOT],set()).add({"hguard":"Handguard","mag":"Magazine","sight":"Sight","deco":"Decoration"}.get(s,s.title()))
            # Use the original holstered stock row and its complete subtree. The alternate
            # holder has shop upgrades. Reject unrecognized extra references or row fields.
            if owner!=0xc0000003 or not valid or not tree or wid in loadouts or wid in (0x6b992eee,0x362c337e):
                continue
            if any(w[k]!=v for k,v in BASE.items()) or set(w)!=set(BASE)|{GUID,PARENT,ITEM,SLOT,"$0x37cd3fc1"}:
                continue
            if len({(p,sl,it) for it,sl,p,fl in tree})!=len(tree):continue
            nodes=[w]+[k for _,k in by[w[GUID]]]+[p for _,k in by[w[GUID]] for _,p in by[k[GUID]]]
            if any(blob.count(str(r[GUID]).encode())!=1+(r[GUID] in parents) for r in nodes):continue
            if any(set(r)!={GUID,PARENT,ITEM,SLOT,QUANTITY,FLAG} for r in nodes[1:]):continue
            loadouts[wid]=tree
    result={"matched_names":infer_part_names(accepted,lookup,labels),"weapons":models,"trees":loadouts,"parts":labels,
            "sockets":{p:next(iter(names)) for p,names in socket_names.items() if len(names)==1},
            "fits":[[w,k,ks,s,sorted(ps)] for (w,k,ks,s),ps in sorted(accepted.items()) if len(ps)>1]}
    return result

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    for name in ("jsav","catalog","output"):ap.add_argument(name,type=Path)
    args=ap.parse_args()
    out=derive(args.jsav.read_bytes(),json.loads(args.catalog.read_text()))
    args.output.write_text(json.dumps(out,ensure_ascii=False,separators=(",",":"))+"\n")
    print(len(out["trees"]),"complete stock templates,",len(out["fits"]),"multi-option sockets")
