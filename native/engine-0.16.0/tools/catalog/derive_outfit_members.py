"""Attach the ordered member kit IDs from the PS5 wardrobe archive to both shipped catalogs."""
import argparse
import json
from pathlib import Path
import struct

from derive_garment_variants import OUTFIT_MEMBER

OUTFIT_TABLE = 0xA9D57751


def archive_members(archive):
    with archive.open("rb") as stream:
        stream.seek(0x3C0000)
        header = stream.read(8)
        magic, size = struct.unpack(">4sI", header)
        if magic != b"PSIN" or not 24 <= size <= 32 * 1024 * 1024:
            raise ValueError("Missing PS5 wardrobe PSIN")
        data = header + stream.read(size - 8)
    header_end = 8
    records = []
    while data[header_end + 8:header_end + 16] == b"\xaa" * 8:
        records.append(struct.unpack_from("<II", data, header_end))
        header_end += 16
    at = (header_end + 15) & ~15
    directory = {}
    for index, (kind, length) in enumerate(records, 1):
        directory[index] = at, length, kind
        at = (at + length + 15) & ~15
    if at != size or len(data) != size:
        raise ValueError("Invalid PSIN directory")

    result = {}
    for offset, length, kind in directory.values():
        if kind != OUTFIT_TABLE:
            continue
        if length % 80:
            raise ValueError("Unexpected outfit row length")
        for row in range(offset, offset + length, 80):
            kit = struct.unpack_from("<I", data, row)[0]
            count, capacity, pointer = struct.unpack_from("<IIQ", data, row + 56)
            if count != capacity or (not count and pointer):
                raise ValueError(f"Invalid outfit list for {kit:08x}")
            members = []
            if count:
                start, span, typ = directory[pointer & 0xfff]
                delta = pointer >> 20
                if typ != OUTFIT_MEMBER or delta % 8 or delta + count * 8 > span:
                    raise ValueError(f"Invalid outfit member span for {kit:08x}")
                for member, _wear_state in struct.iter_unpack("<II", data[start + delta:start + delta + count * 8]):
                    members.append(f"{member:08x}")
            key = f"{kit:08x}"
            if key in result:
                raise ValueError(f"Duplicate outfit ID {key}")
            result[key] = members
    if not result:
        raise ValueError("No outfits in archive")
    return result


def enrich(path, members, prefix="", suffix=""):
    source = path.read_text(encoding="utf-8")
    if not (source.startswith(prefix) and source.endswith(suffix)):
        raise ValueError(f"Unrecognized catalog format: {path}")
    rows = json.loads(source[len(prefix):len(source) - len(suffix)])
    outfits = [r for r in rows if r.get("domain") == "outfit"]
    if len(outfits) != len(members) or {r["id"] for r in outfits} != members.keys():
        raise ValueError(f"{path} and the wardrobe archive have different outfits")
    for row in outfits:
        row["members"] = members[row["id"]]
    output = json.dumps(rows, separators=(",", ":"), ensure_ascii=False)
    path.write_text(prefix + output + suffix, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("catalog", type=Path, help="Catalog/items.json")
    parser.add_argument("embedded", type=Path, help="source/ui/item-data.js")
    args = parser.parse_args()
    members = archive_members(args.archive)
    enrich(args.catalog, members)
    enrich(args.embedded, members, "const ITEM_CATALOG = ", ";\n")
    print(f"{len(members)} outfits, {sum(map(len, members.values()))} member references")


if __name__ == "__main__":
    main()
