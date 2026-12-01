"""Rebuild the single Windows x64 save editor from the adjacent source tree."""
import argparse
from base64 import b64encode
import ctypes
import ctypes.util
from collections import Counter
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo
import zlib

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "tools"))
from rebuild_ui import ui_section
from test_windows_image_layout import check_layout
from workout_guidance import dec, enc, resources

ENGINE = "GTA VI Save Editor.exe"
NAMES = (ENGINE, "focus_repair.dll", "WebView2Loader.dll")
VENDOR_SHA256 = {
    ENGINE: "c9c089e1e06f755f6ff7a6c81664605a829c47a15d2fc33cf5bb8ac05cfd20ae",
    "focus_repair.dll": "dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682",
    "WebView2Loader.dll": "86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5",
}
RELEASE_SHA256 = "dabe4cfd02d54168205c57fcf98336a081821abe62fb0c573a1c2d60932d3514"
STUB_SHA256 = "381a58c477ee30c8cf97f19905a10912f457f9d3c763e98482bfd4403255bd4c"
ENGINE_SHA256 = "5499abfe639ab77e6ce6b24afea4fca092b8665507bc16bf0c7121e7da9caf12"
SHARED_EDITS = {"app.js", "index.html", "style.css", "close-guard.js"}
ADDRESS = b"http://127.0.0.1:61849"
TOKEN = b"50e1913b4795864321ea02da378ba7f8bf98ffeefbeffe31ba73841fb1737568"
BASE_CSP = (b"default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; "
            b"connect-src 'self' ipc: http://ipc.localhost")
CSP = b"default-src 'self'; img-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost " + ADDRESS
MAGIC = b"GTAOneFile-0180!"


def digest(data):
    return sha256(data).hexdigest()


def vendor_files():
    files = {}
    for name in NAMES:
        data = (ROOT / "vendor" / name).read_bytes()
        if digest(data) != VENDOR_SHA256[name]:
            raise ValueError(f"Unexpected vendor input: {name}")
        check_layout(data)
        files[name] = data
    return files


def compress_asset(name, raw):
    if name != "close-guard.js":
        return enc(raw)
    if raw.count(ADDRESS) != 1 or raw.count(TOKEN) != 1:
        raise ValueError("close-guard.js must contain the two desktop session setting placeholders")
    if not 1 <= len(raw) <= 65536:
        raise ValueError("The session bootstrap must fit a single 64 KiB Brotli stored block")
    # Leave both settings present verbatim so the launcher can personalize
    # this stream in its temporary runtime copy before opening the window.
    stream = ((len(raw) - 1) << 7 | 0x80000B).to_bytes(3, "little") + raw + b"\x03"
    if dec(stream) != raw:
        raise ValueError("Session bootstrap failed Brotli read-back")
    return stream


BUNDLED_SCRIPTS = ("story-blocks.js", "vehicle-removal.js", "vehicle-files.js", "vehicle-flow.js",
                   "criminal-profile-data.js", "criminal-profiles.js")


def source_assets(directory):
    sources = {p.relative_to(directory).as_posix(): p.read_bytes()
               for p in directory.rglob("*") if p.is_file()}
    # The native manifest has no slot for the logo. Keep a normal file for
    # source previews and embed its exact bytes in the release page.
    logo_path = "art/gta-vi-logo.png"
    link = f'src="{logo_path}"'.encode()
    if sources["index.html"].count(link) != 1:
        raise ValueError("Expected exactly one application logo in the header")
    logo_uri = b'src="data:image/png;base64,' + b64encode(sources.pop(logo_path)) + b'"'
    sources["index.html"] = sources["index.html"].replace(link, logo_uri)
    # The native host has a fixed resource manifest. Serve separate scripts in
    # development and append their identical bytes to its registered app script.
    for name in BUNDLED_SCRIPTS:
        line = f'  <script defer="" src="{name}"></script>\n'.encode()
        if sources["index.html"].count(line) != 1:
            raise ValueError(f"Missing or duplicate script tag for {name}")
        sources["index.html"] = sources["index.html"].replace(line, b"")
        sources["app.js"] += b"\n;\n" + sources.pop(name)
    return sources


def wide_brotli(raw):
    # A larger Brotli window compresses repeating picture data across the
    # catalog, leaving room for more UI code without changing any native RVAs.
    try:
        import brotli
    except ImportError:
        lib = ctypes.CDLL(ctypes.util.find_library("brotlienc") or "libbrotlienc.so")
        compress = lib.BrotliEncoderCompress
        compress.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_size_t,
                             ctypes.c_char_p, ctypes.POINTER(ctypes.c_size_t), ctypes.c_void_p]
        buffer = ctypes.create_string_buffer(len(raw) + 65536)
        size = ctypes.c_size_t(len(buffer))
        if not compress(9, 24, 0, len(raw), raw, ctypes.byref(size), buffer):
            raise ValueError("Picture resource compression failed")
        return buffer.raw[:size.value]
    return brotli.compress(raw, quality=9, lgwin=24)


def build_engine(base, directory):
    if digest(base) != VENDOR_SHA256[ENGINE]:
        raise ValueError("The native engine requires the pinned base")
    entries = resources(base)
    sources = source_assets(directory)
    if sources.keys() != entries.keys():
        absent = sorted(entries.keys() - sources.keys())
        extra = sorted(sources.keys() - entries.keys())
        raise ValueError(f"Registered UI files differ: missing {absent}, unexpected {extra}")
    header, va, start, previous_size, capacity = ui_section(base)
    shared = {}
    image = bytearray(base)
    aliases = Counter((off, n) for _, off, n in entries.values())
    # Keep unmodified streams bit-for-bit. Most picture streams reside in
    # their original image sections outside the shared, repackable area.
    for name, (entry, off, size) in sorted(entries.items(), key=lambda x: x[1][1]):
        old = base[off:off + size]
        raw = sources[name]
        if Path(name).suffix in {".js", ".css", ".html"}:
            raw.decode("utf-8")
        changed = raw != dec(old)
        in_shared = start <= off and off + size <= start + previous_size
        if not changed:
            if in_shared:
                shared[name] = old
            continue
        compressed = compress_asset(name, raw)
        if (not in_shared and name not in SHARED_EDITS and len(compressed) <= size
                and aliases[(off, size)] == 1):
            image[off:off + size] = compressed.ljust(size, b"\0")
            struct.pack_into("<Q", image, entry + 24, len(compressed))
        else:
            shared[name] = compressed

    used = sum(map(len, shared.values()))
    if used > capacity:
        name = "picture-data.js"
        compact = wide_brotli(sources[name])
        if len(compact) < len(shared[name]):
            used -= len(shared[name]) - len(compact)
            shared[name] = compact
    # Some original scripts and styles use a faster compression setting.
    # Repack only as many small, unchanged streams as the new interface needs.
    for name, stream in shared.items():
        if used <= capacity:
            break
        _, offset, length = entries[name]
        if (Path(name).suffix not in {".js", ".css", ".html"} or length > 65536
                or stream != base[offset:offset + length]):
            continue
        compact = enc(sources[name])
        if len(compact) < len(stream):
            shared[name] = compact
            used -= len(stream) - len(compact)
    if used > capacity:
        raise ValueError(f"UI streams require {used:,} bytes; the reserved region holds {capacity:,}. "
                         "Reduce the size of the changed resources.")
    cursor = 0
    for name, stream in shared.items():
        entry = entries[name][0]
        struct.pack_into("<QQ", image, entry + 16, va + cursor, len(stream))
        image[start + cursor:start + cursor + len(stream)] = stream
        cursor += len(stream)
    image[start + cursor:start + capacity] = bytes(capacity - cursor)
    struct.pack_into("<I", image, header + 8, max(previous_size, used))
    if image.count(BASE_CSP) != 1:
        raise ValueError("Cannot locate the expected native content-security policy")
    image = bytes(image).replace(BASE_CSP, CSP.ljust(len(BASE_CSP)))
    if image.count(ADDRESS) != 2 or image.count(TOKEN) != 1:
        raise ValueError("Personalizable session settings are missing or ambiguous")
    check_layout(image)
    updated = resources(image)
    if updated.keys() != entries.keys():
        raise ValueError("Repacked runtime has a different asset table")
    for name, (_, off, size) in updated.items():
        if dec(image[off:off + size]) != sources[name]:
            raise ValueError(f"Embedded file differs from source: {name}")
    return image


def build_stub(go, directory):
    program = shutil.which(str(go))
    if not program:
        raise ValueError("Go is unavailable. Put go on PATH or provide --go PATH.")
    env = dict(os.environ, GOOS="windows", GOARCH="amd64", GOAMD64="v1", CGO_ENABLED="0",
               GOWORK="off", GOTOOLCHAIN="local", GOFLAGS="")
    path = Path(directory) / "stub.exe"
    subprocess.run([program, "build", "-trimpath", "-buildvcs=false", "-ldflags=-s -w -H windowsgui",
                    "-o", str(path), "."], cwd=ROOT / "desktop", env=env, check=True)
    result = path.read_bytes()
    check_layout(result)
    return result


def pack(stub, files):
    memory = BytesIO()
    with ZipFile(memory, "w") as archive:
        for name in NAMES:
            info = ZipInfo(name, (2026, 11, 29, 0, 0, 0))
            info.create_system = 3  # The reference archive has Unix ZIP creator metadata on every OS.
            archive.writestr(info, files[name], compress_type=ZIP_DEFLATED, compresslevel=9)
    payload = memory.getvalue()
    image = stub + payload + MAGIC + struct.pack("<Q", len(payload)) + sha256(payload).digest()
    check_layout(image)
    return image


def atomic_write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp_name = Path(tmp.name)
    try:
        tmp_name.write_bytes(data)
        os.replace(tmp_name, path)
    finally:
        tmp_name.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--go", default="go", help="Go command or executable path (reference: 1.23.12)")
    parser.add_argument("--bundled-launcher", action="store_true",
                        help="reuse the checksum-verified v0.18.8 Go launcher supplied in vendor")
    parser.add_argument("--ui-dir", type=Path, default=ROOT / "ui", help="full editable UI tree")
    parser.add_argument("--output", "-o", type=Path, default=ROOT / "build" / "GTA_VI_Save_Editor.exe")
    parser.add_argument("--verify-release", action="store_true",
                        help="require the reference v0.18.8 executable SHA-256 before writing")
    args = parser.parse_args()
    output = args.output.resolve()
    protected = [(ROOT / p).resolve() for p in ("desktop", "tools", "ui", "vendor", "tests")]
    protected.append(args.ui_dir.resolve())
    if output in {Path(__file__).resolve()} or any(area == output or area in output.parents for area in protected):
        parser.error("Choose an output location outside the source and vendor directories.")
    try:
        files = vendor_files()
        files[ENGINE] = build_engine(files[ENGINE], args.ui_dir.resolve())
        if args.bundled_launcher:
            stub = (ROOT / "vendor" / "desktop-launcher.exe").read_bytes()
            if digest(stub) != STUB_SHA256:
                raise ValueError("The bundled launcher failed its reference hash check")
            check_layout(stub)
        else:
            with tempfile.TemporaryDirectory() as tmp:
                stub = build_stub(args.go, tmp)
        image = pack(stub, files)
        if args.verify_release and digest(image) != RELEASE_SHA256:
            raise ValueError(f"Release digest mismatch. Application {digest(image)}, expected {RELEASE_SHA256}. "
                             f"Launcher {digest(stub)} (reference {STUB_SHA256}), "
                             f"engine {digest(files[ENGINE])} (reference {ENGINE_SHA256}). "
                             "Use the unedited sources, Go 1.23.12, Brotli 1.1.0 and the release "
                             f"DEFLATE encoder (zlib 1.3.2; current {zlib.ZLIB_RUNTIME_VERSION}).")
        atomic_write(output, image)
        print(f"{digest(image)}  {output}")
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"Build failed: {exc}\n")


if __name__ == "__main__":
    main()
