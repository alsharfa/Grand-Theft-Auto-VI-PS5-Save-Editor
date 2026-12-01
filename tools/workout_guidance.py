"""Build the workout guidance edition from the v0.16.11 Windows ZIP.

Usage: python workout_guidance.py ORIGINAL.zip OUTPUT.zip
Requires Python 3.10+ and Brotli (Python package or native Brotli libraries).
"""
import argparse
import ctypes
import ctypes.util
import hashlib
import struct
import tempfile
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

PINNED_EXE = "f8aff412d5d6c0ed81f748bb89bdd639c66f3cffdba7723278d376219859ac34"
EDITOR = "GTA VI Save Editor.exe"
SCRIPT = "Source/workout_guidance.py"
RESET = ("Changing the workout level resets its progress points to zero. Reapplying the same "
         "level also resets those points if its level-up counter needs repair.")
GROUP = ("Changing a Cardio or Focus level resets that workout’s progress points to zero. "
         "Reapplying the same level also resets its points if the level-up counter needs repair.")
BEFORE = 'level on the in-game phone. To repair an older export that already shows the desired level, choose Reapply selected '
AFTER = 'level on the in-game phone. '+RESET+' To repair an older export that already shows the desired level, choose Reapply selected '
GROUP_ANCHOR = '  <p class="detail" id="workout-status" role="status"></p>'

def once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f'Missing or ambiguous source text: {old}')
    return text.replace(old, new)

def enc(raw):
    try:
        import brotli
        return brotli.compress(raw,quality=11)
    except ImportError:
        lib = ctypes.CDLL(ctypes.util.find_library('brotlienc') or 'libbrotlienc.so')
        size = ctypes.c_size_t(len(raw)+2048)
        buf = ctypes.create_string_buffer(size.value)
        fn = lib.BrotliEncoderCompress
        fn.argtypes = [ctypes.c_int]*3+[ctypes.c_size_t,ctypes.c_char_p,ctypes.POINTER(ctypes.c_size_t),ctypes.c_char_p]
        if fn(11,22,0,len(raw),raw,ctypes.byref(size),buf)!=1:
            raise ValueError("Brotli encoding failed")
        return buf.raw[:size.value]

def dec(raw):
    try:
        import brotli
        return brotli.decompress(raw)
    except ImportError:
        lib=ctypes.CDLL(ctypes.util.find_library('brotlidec') or 'libbrotlidec.so')
        fn=lib.BrotliDecoderDecompress
        fn.argtypes=[ctypes.c_size_t,ctypes.c_char_p,ctypes.POINTER(ctypes.c_size_t),ctypes.c_char_p]
        n=max(65536,len(raw)*2)
        while n<=256*1024*1024:
            sz=ctypes.c_size_t(n)
            buf=ctypes.create_string_buffer(n)
            if fn(len(raw),raw,ctypes.byref(sz),buf)==1:
                return buf.raw[:sz.value]
            n*=2
        raise ValueError('Brotli decoding failed')

def resources(image):
    pe=struct.unpack_from('<I',image,60)[0]
    opt=pe+24
    section_table=opt+struct.unpack_from('<H',image,pe+20)[0]
    image_base=struct.unpack_from('<Q',image,opt+24)[0]
    sections=[struct.unpack_from('<8sIIII',image,section_table+40*i) for i in range(struct.unpack_from('<H',image,pe+6)[0])]
    def locate(address,n):
        for _,_,rva,raw_size,offset in sections:
            within=address-image_base-rva
            if 0<=within<=raw_size-n:
                return offset+within
        raise ValueError('Resource address outside image sections')
    result={}
    for idx in range(487):
        entry=0xb13110+32*idx
        np,n,ptr,size=struct.unpack_from('<QQQQ',image,entry)
        off=locate(np,n)
        key=image[off:off+n].decode('ascii').lstrip('/')
        if key in result:
            raise ValueError('Duplicate resource')
        result[key]=(entry,locate(ptr,size),size)
    return result

def patch_image(original):
    if hashlib.sha256(original).hexdigest()!=PINNED_EXE:
        raise ValueError('Select the original v0.16.11 Windows ZIP')
    assets=resources(original)
    result=bytearray(original)
    for key in ('app.js','index.html'):
        entry,off,size=assets[key]
        txt=dec(original[off:off+size]).decode('utf-8')
        if key=='app.js':
            txt=once(txt,BEFORE,AFTER)
        else:
            txt=once(txt,GROUP_ANCHOR,'  <p class="detail">'+GROUP+'</p>\n'+GROUP_ANCHOR)
            txt=once(txt,' v0.16.11</div>',' v0.16.11 · Workout guidance</div>')
        replacement=enc(txt.encode('utf-8'))
        if len(replacement)>size or dec(replacement).decode('utf-8')!=txt:
            raise ValueError('Updated resource failed the in-place storage check')
        result[off:off+len(replacement)]=replacement
        struct.pack_into('<Q',result,entry+24,len(replacement))
    after=resources(result)
    modified=set()
    for key,(_,off,size) in assets.items():
        _,new_off,new_size=after[key]
        if original[off:off+size]!=result[new_off:new_off+new_size]:
            modified.add(key)
    if modified!={'app.js','index.html'}:
        raise ValueError('Unexpected resource changes')
    return bytes(result)

def build(src,dest):
    if dest.exists():
        raise FileExistsError(dest)
    with ZipFile(src) as old, tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        out=Path(tmp)/'build.zip'
        with ZipFile(out,'w',compression=ZIP_DEFLATED) as new:
            new.comment=old.comment
            for member in old.infolist():
                data=old.read(member)
                new.writestr(member,patch_image(data) if member.filename==EDITOR else data)
            new.write(__file__,SCRIPT)
        with ZipFile(out) as z:
            if z.testzip() is not None:
                raise ValueError('Output ZIP failed CRC validation')
        with out.open('rb') as source,dest.open('xb') as target:
            import shutil
            shutil.copyfileobj(source,target)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('original',type=Path)
    parser.add_argument('output',type=Path)
    args=parser.parse_args()
    build(args.original,args.output)
