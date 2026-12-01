"""Derive named wearable variants from the PS5 kit archive and native wardrobe templates."""
import argparse
import collections
import json
from pathlib import Path
import re
import struct

KIT_TABLE = 0xF795E8BA
WEAR_TABLE = 0x37E52277
OUTFIT_MEMBER = 0x67E54CB2
NORMAL_STATE = 0x44E21C90
BODIES = {0x28B9713F: "mr1", 0xF31883A7: "fr1"}


def joaat(name):
    value = 0
    for byte in name.lower().encode("ascii"):
        value = (value + byte) & 0xFFFFFFFF
        value = (value + (value << 10)) & 0xFFFFFFFF
        value ^= value >> 6
    value = (value + (value << 3)) & 0xFFFFFFFF
    value ^= value >> 11
    return (value + (value << 15)) & 0xFFFFFFFF


def wardrobe_archive(path):
    with path.open("rb") as stream:
        stream.seek(0x3C0000)
        magic, size = struct.unpack(">4sI", stream.read(8))
        if magic != b"PSIN" or size > 32 * 1024 * 1024:
            raise ValueError("The expected wardrobe PSIN block is missing")
        data = magic + struct.pack(">I", size) + stream.read(size - 8)
    sections = []
    header = 8
    while data[header + 8:header + 16] == b"\xaa" * 8:
        sections.append(struct.unpack_from("<II", data, header))
        header += 16
    offset = (header + 15) & ~15
    directory = {}
    for index, (kind, length) in enumerate(sections, 1):
        directory[index] = offset, length, kind
        offset = (offset + length + 15) & ~15
    if offset != len(data) or len(data) != size:
        raise ValueError("Incomplete PSIN directory")
    kits, outfits = {}, collections.defaultdict(set)
    for offset, length, kind in directory.values():
        if kind == OUTFIT_MEMBER:
            for key, wear in struct.iter_unpack("<II", data[offset:offset + length]):
                outfits[key].add(wear)
        elif kind == KIT_TABLE:
            if length % 88:
                raise ValueError("Unrecognized kit stride")
            for at in range(offset, offset + length, 88):
                key, family, count, capacity, pointer, category = struct.unpack_from("<4IQI", data, at)
                if count != capacity:
                    raise ValueError("Unexpected wear state count")
                states = ()
                if count:
                    start, size, typ = directory[pointer & 0xFFF]
                    delta = pointer >> 20
                    if typ != WEAR_TABLE or delta % 184 or delta + count * 184 > size:
                        raise ValueError("Invalid wear state span")
                    states = tuple(struct.unpack_from("<I", data, start + delta + i * 184)[0] for i in range(count))
                definition = (family, category, states)
                if key in kits and kits[key] != definition:
                    raise ValueError("Conflicting kit definition")
                kits[key] = definition
    return kits, outfits


def derive(catalog, archive, native):
    kits, outfits = wardrobe_archive(archive)
    items = {int(r["id"], 16): r for r in json.loads(catalog.read_text()) if r.get("domain") == "wardrobe"}
    donors = collections.defaultdict(list)
    states_by_slot = collections.defaultdict(set)
    native_rows = [tuple(int(s, 16) for s in m) for m in re.findall(
        r"\(0x([0-9a-f]+), 0x([0-9a-f]+), 0x([0-9a-f]+), 0x([0-9a-f]+)\)", native.read_text()
    )]
    existing = {key for _, key, _, _ in native_rows}
    for body, key, slot, wear in native_rows:
        states_by_slot[body, slot].add(wear)
        token = items[key].get("internal", "")
        if token and joaat(token) == key and re.fullmatch(r"garment_[a-z0-9_]+_\d{3}", token):
            stem = token.rsplit("_", 1)[0]
            if "_" + BODIES[body] + "_" in stem:
                donors[body, stem, kits[key]].append((key, slot, wear))
    rows = []
    for key, item in items.items():
        token = item.get("internal", "")
        if key in existing or not token or joaat(token) != key:
            continue
        style, sep, color = token.rpartition("_")
        if not sep or not re.fullmatch(r"\d{3}", color):
            continue
        for body in BODIES:
            references = donors.get((body, style, kits[key]), [])
            slots = {slot for _, slot, _ in references}
            if len(slots) != 1:
                continue
            slot = slots.pop()
            possible = (set(kits[key][2]) | outfits[key]) & states_by_slot[body, slot]
            if possible:
                # A target-declared state already seen on the same native body and
                # slot is preferred, using the common neutral wear status first.
                wear = min(possible, key=lambda s: (s != NORMAL_STATE, s == 0, s))
                anchor = min(references, key=lambda d: (d[2] != wear, d[0]))[0]
                rows.append((body, key, slot, wear, anchor))
    return sorted(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("catalog", "archive", "native", "output"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    rows = derive(args.catalog, args.archive, args.native)
    text = ["// Archive-verified variants: body, kit, wardrobe slot, wear state and native source kit.", "&["]
    text.extend("    (" + ", ".join(f"0x{v:08x}" for v in row) + ")," for row in rows)
    args.output.write_text("\n".join(text + ["]", ""]))
    print(f"{len(rows)} named archive variants")


if __name__ == "__main__":
    main()
