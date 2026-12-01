"""Build a single-file x64 Windows release from the Tauri release executable."""
import argparse
import os
import pathlib
import re
import shutil
import subprocess
import tempfile

Path = pathlib.Path
HERE = Path(__file__).resolve().parent


def pe_info(reader, path):
    info = subprocess.check_output([reader, '--file-header', '--coff-imports', path], text=True)
    if 'Machine: IMAGE_FILE_MACHINE_AMD64' not in info:
        raise ValueError(f'{path} is not an x64 Windows PE')
    imports = set(re.findall(r'^\s*Name: ([^\r\n]+\.dll)\s*$', info.lower(), re.M | re.I))
    if not imports:
        raise ValueError(f'No import table found in {path}')
    return info, imports


def check_system_imports(deps):
    # Cover inbox Win10/11 and the Universal CRT. Reject unexpected sidecar dependencies.
    system = set('advapi32 bcrypt bcryptprimitives cabinet cfgmgr32 combase comctl32 comdlg32 crypt32 '
                 'd2d1 d3d11 dcomp dnsapi dwmapi dwrite dxgi gdi32 gdiplus imm32 iphlpapi '
                 'kernel32 msvcrt ncrypt ntdll ole32 oleaut32 opengl32 powrprof propsys '
                 'psapi rpcrt4 sechost secur32 setupapi shell32 shcore shlwapi synchronization '
                 'ucrtbase user32 userenv usp10 uxtheme version windowscodecs winhttp wininet '
                 'winmm ws2_32 wtsapi32'.split())
    unknown = {dep for dep in deps if not dep.startswith(('api-ms-win-', 'ext-ms-win-'))
               and dep.removesuffix('.dll') not in system}
    if unknown:
        raise ValueError('Review unbundled imported DLL(s): ' + ', '.join(sorted(unknown)))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ('app', 'dll', 'out', 'llvm-bin'):
        p.add_argument('--' + arg, required=True, type=Path)
    p.add_argument('--rustc', default='rustc')
    args = p.parse_args()
    app, dll, out = (v.resolve() for v in (args.app, args.dll, args.out))
    if out in (app, dll):
        p.error('The output must differ from both inputs.')
    toolbin = args.llvm_bin.resolve()
    reader = toolbin / 'llvm-readobj'
    header, imports = pe_info(reader, app)
    if 'Subsystem: IMAGE_SUBSYSTEM_WINDOWS_GUI' not in header:
        p.error('Expected a Windows GUI release build.')
    use_loader = 'webview2loader.dll' in imports
    check_system_imports(imports - {'webview2loader.dll'})
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        work = Path(tmp)
        built = work / 'packed.exe'
        if use_loader:
            _, deps = pe_info(reader, dll)
            check_system_imports(deps)
            exports = subprocess.check_output([reader, '--coff-exports', dll], text=True)
            if 'Name: CreateCoreWebView2EnvironmentWithOptions' not in exports:
                p.error('The DLL does not export the required WebView2 loader entry point.')
            shutil.copyfile(HERE.parents[1] / 'icons' / 'icon.ico', work / 'app.ico')
            (work / 'icon.rc').write_text('1 ICON "app.ico"\n', encoding='ascii')
            subprocess.run([toolbin / 'x86_64-w64-mingw32-windres', '-i', 'icon.rc', '-o', 'icon.o'],
                           cwd=work, check=True)
            subprocess.run([args.rustc, '--target', 'x86_64-pc-windows-gnullvm', '--edition=2021',
                            '-C', f'linker={toolbin / "x86_64-w64-mingw32-clang"}',
                            '-C', 'link-arg=icon.o', '-C', 'panic=abort', '-C', 'opt-level=z',
                            '-C', 'strip=symbols', '-C', 'codegen-units=1', '-C', 'lto=fat',
                            '--crate-name', 'bank_editor_portable', HERE / 'launcher.rs', '-o', built],
                           cwd=work, env={**os.environ, 'GTA_BANK_APP': str(app), 'GTA_BANK_LOADER': str(dll)},
                           check=True)
            wrapper_header, deps = pe_info(reader, built)
            check_system_imports(deps)
            data = built.read_bytes()
            if ('Subsystem: IMAGE_SUBSYSTEM_WINDOWS_GUI' not in wrapper_header or
                app.read_bytes() not in data or dll.read_bytes() not in data):
                raise ValueError('The launcher did not contain the expected GUI and loader bytes.')
        else:
            shutil.copyfile(app, built)
        built.replace(out)
    print(f'{out.name} ({out.stat().st_size:,} bytes; embedded loader: {use_loader})')


if __name__ == '__main__':
    main()
