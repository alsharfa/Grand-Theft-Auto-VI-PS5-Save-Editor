"""Build v0.16.12 from the supplied v0.16.11 Workout guidance executable.

Usage: python rebuild_ui.py INPUT_EXE UI_OVERRIDES NEW_EXE
Python 3.10+. Uses the Brotli Python package or system Brotli libraries.
"""
import argparse
from hashlib import sha256
from pathlib import Path
from struct import pack_into, unpack_from

from workout_guidance import dec, enc, resources

BASE_SHA256 = "844b9f1dddf3eab1b5127352499e97ba2a6d2ec3a3ac3819bf4d12159aaa6307"


def ui_section(image):
    pe = unpack_from("<I", image, 60)[0]
    optional = pe + 24
    table = optional + unpack_from("<H", image, pe + 20)[0]
    base = unpack_from("<Q", image, optional + 24)[0]
    for i in range(unpack_from("<H", image, pe + 6)[0]):
        header = table + i * 40
        name, size, rva, capacity, start = unpack_from("<8sIIII", image, header)
        if name.rstrip(b"\0") == b".uipics":
            return header, base + rva, start, size, capacity
    raise ValueError("Missing interface resources section")


def build(original, directory):
    if sha256(original).hexdigest() != BASE_SHA256:
        raise ValueError("The selected base executable does not match the required SHA-256")
    entries = resources(original)
    replacements = {}
    for path in sorted(directory.iterdir()):
        if not path.is_file() or path.name not in entries or path.suffix not in {".js", ".css", ".html"}:
            raise ValueError(f"Unexpected interface override: {path.name}")
        data = path.read_bytes()
        data.decode("utf-8")
        replacements[path.name] = data
    if not replacements:
        raise ValueError("No interface overrides supplied")

    header, address, start, size, capacity = ui_section(original)
    streams = {}
    for key, (_, offset, length) in sorted(entries.items(), key=lambda row: row[1][1]):
        if key in replacements:
            streams[key] = enc(replacements[key])
        elif start <= offset and offset + length <= start + size:
            streams[key] = original[offset:offset + length]

    # Preserve section addresses and the trailing donor catalogue so copies
    # made by the preset importer keep the same resource table and native code.
    # The original catalogue script has spare compression headroom.
    if sum(map(len, streams.values())) > capacity and "catalog.js" not in replacements:
        streams["catalog.js"] = enc(dec(streams["catalog.js"]))
    used = sum(map(len, streams.values()))
    if used > capacity:
        raise ValueError("The revised UI exceeds the existing resource section")

    result = bytearray(original)
    cursor = 0
    for key, data in streams.items():
        entry = entries[key][0]
        pack_into("<QQ", result, entry + 16, address + cursor, len(data))
        result[start + cursor:start + cursor + len(data)] = data
        cursor += len(data)
    result[start + cursor:start + capacity] = bytes(capacity - cursor)
    # Keep the mapped extent of the resource section even when a new Brotli
    # stream is smaller. The following import section remains at its fixed RVA.
    pack_into("<I", result, header + 8, max(size, used))

    # Resource streams may grow within their reserved file space. Validate the
    # resulting virtual boundary against the next fixed section (or image end).
    pe = unpack_from("<I", result, 60)[0]
    optional = pe + 24
    alignment = unpack_from("<I", result, optional + 32)[0]
    table = optional + unpack_from("<H", result, pe + 20)[0]
    tables_end = table + 40 * unpack_from("<H", result, pe + 6)[0]
    following = header + 40
    boundary_offset = following + 12 if following < tables_end else optional + 56
    boundary = unpack_from("<I", result, boundary_offset)[0]
    virtual_size, rva = unpack_from("<II", result, header + 8)
    if not alignment or (rva + virtual_size + alignment - 1) // alignment * alignment != boundary:
        raise ValueError("The revised UI would leave an invalid gap or overlap in the Windows image")

    updated = resources(result)
    if updated.keys() != entries.keys():
        raise ValueError("Embedded asset inventory changed")
    for key, (_, old_offset, old_size) in entries.items():
        _, offset, length = updated[key]
        expected = replacements.get(key)
        original_stream = original[old_offset:old_offset + old_size]
        stream = result[offset:offset + length]
        if expected is None:
            if stream == original_stream:
                continue
            expected = dec(original_stream)
        if dec(bytes(stream)) != expected:
            raise ValueError(f"Embedded resource failed verification: {key}")
    return bytes(result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("original", "overrides", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    data = build(args.original.read_bytes(), args.overrides)
    with args.output.open("xb") as stream:
        stream.write(data)
    print(sha256(data).hexdigest(), args.output)
