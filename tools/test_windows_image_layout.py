"""Verify adjacent mapped sections in packaged Windows executables.

Usage: python test_windows_image_layout.py path/to/editor.exe [more.exe ...]
"""
import argparse
from pathlib import Path
from struct import unpack_from

def check_layout(image):
    def word(at): return unpack_from('<H',image,at)[0]
    def dword(at): return unpack_from('<I',image,at)[0]

    if image[:2] != b'MZ':
        raise ValueError("Missing DOS file header")
    nt = dword(0x3c)
    if image[nt:nt+4] != b'PE\0\0':
        raise ValueError("Missing PE signature")
    opt = nt+24
    if word(opt) not in (0x10b,0x20b):
        raise ValueError("Expected PE32 or PE32+")
    align = dword(opt+32)
    if not align or align & (align-1):
        raise ValueError("Invalid section alignment")
    def aligned(value): return (value+align-1) & -align

    count = word(nt+6)
    headers = opt+word(nt+20)
    if count == 0 or headers+40*count > dword(opt+60):
        raise ValueError("Invalid section table")
    expected = aligned(dword(opt+60))
    names = []
    for i in range(count):
        name, virtual_size, address, raw_size, at = unpack_from('<8sIIII',image,headers+40*i)
        name = name.rstrip(b'\0').decode('ascii')
        if raw_size and at+raw_size > len(image):
            raise ValueError(f"{name} exceeds the file")
        if address != expected:
            raise ValueError(f"{name} starts at 0x{address:x}; the previous section ends at 0x{expected:x}")
        expected += aligned(virtual_size or raw_size)
        names.append(name)
    if expected != dword(opt+56):
        raise ValueError("Mapped image size disagrees with SizeOfImage")
    return names

if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files",type=Path,nargs="+")
    for path in parser.parse_args().files:
        try:
            names=check_layout(path.read_bytes())
        except ValueError as e:
            parser.exit(1,f"{path.name}: {e}\n")
        print(f"{path.name}: {len(names)} adjacent mapped sections")
