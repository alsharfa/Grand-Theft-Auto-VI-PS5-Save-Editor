# Build the single-file Windows editor

The packaged Windows x64 editor uses Rust 1.100.0, Tauri 2.12.7 and LLVM-MinGW 20261117 (x64 UCRT). To reproduce the Linux cross-build, install that Rust toolchain and its `x86_64-pc-windows-gnullvm` target, install LLVM-MinGW, and set `LLVM_MINGW_BIN` to its absolute `bin` directory. Run the following from the project root with Python 3.9 or newer.

```sh
export PATH="$LLVM_MINGW_BIN:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
export CXX_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang++
export AR_x86_64_pc_windows_gnullvm=llvm-ar

cargo test --locked
cargo build --locked --release --target x86_64-pc-windows-gnullvm --features desktop --bins
release="${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnullvm/release"
python3 tools/portable/build.py --app "$release/gta-vi-bank-editor.exe" \
  --dll "$release/WebView2Loader.dll" --llvm-bin "$LLVM_MINGW_BIN" \
  --out "dist/GTA_VI_Save_Editor_Windows_x64.exe"
```

The packager verifies the Windows x64 GUI executable and its imported DLLs. It embeds the original executable, the loader supplied by the pinned WebView2 dependency, and the editor icon. On launch, the wrapper extracts the executable and loader to a unique temporary folder, starts the editor, and removes the folder on normal closure.

The desktop app requires Windows 10/11 x64 and Microsoft Edge WebView2 Runtime. The WebView2 loader is included in the portable executable. The operating system supplies the WebView2 Runtime separately.
