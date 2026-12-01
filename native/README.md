# Native source coverage

| Directory | Version and purpose |
| --- | --- |
| `FocusCore/` | The Rust crate supplied with the v0.16.12 base used for v0.18.3. Reads decoded JSAV data and updates character-specific Cardio and Focus records. Includes its CLI, C ABI, tests and lockfile. |
| `FocusBridge/` | The companion x64 Windows adapter from the same base package. It imports `FocusCore` by relative path and exports the entry points the packaged native editor calls. |
| `engine-0.16.0/` | Historical Rust source from the v0.16.0 desktop release. Includes its save library, CLI, Tauri command handlers, Rust manifests and lockfile, native catalogs, application icon and historical packaging tools. |
| `notices/` | Existing component licenses, credits and catalog source notices from the base editor lineage. |

## Focus DLL

The v0.18.3 single-file package embeds the same `focus_repair.dll` supplied with the v0.16.12 base. Its SHA-256 is `dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682`. The two source crates here match the files in that base archive byte for byte. The deployed DLL exports `gta6_focus_level_edit` and `gta6_focus_compare_request`, among other symbols.

Run these commands from this directory with Cargo, the x64 Windows GNU Rust target and its MinGW linker installed.

```sh
cargo test --locked --manifest-path FocusCore/Cargo.toml
cargo build --release --locked --target x86_64-pc-windows-gnu --manifest-path FocusBridge/Cargo.toml
```

The second command builds `gta6_focus_bridge.dll` under `FocusBridge/target/x86_64-pc-windows-gnu/release/` with Cargo's default target location. The release uses the filename `focus_repair.dll` for that adapter. All ten FocusCore tests passed from this staged source, and the Windows x64 bridge compiled with Rust 1.88.0 and MinGW. This rebuild produced a different binary digest from the distributed DLL. The adapter depends on the native host edition's x64 ABI.

## Historical engine and current release

The v0.16.0 archive is the latest complete Rust save-engine source located in the release lineage used here. Its `src/` tree includes the catalog data read by Rust's `include_str!` and `include!` macros. The 27 configuration presets are the earlier release's static vehicle interoperability catalog. Their origin and handling of donor identifiers are recorded in `notices/Vehicle-presets.txt`.

The v0.18.3 packaging workflow uses a pinned later native executable. The matching later desktop-host Rust source was unavailable. The historical source explains earlier behavior and supports work on that version's library and CLI. The following commands target that historical code with a toolchain and registry compatible with its lockfile.

```sh
cargo test --locked --manifest-path engine-0.16.0/Cargo.toml --lib
cargo build --locked --manifest-path engine-0.16.0/Cargo.toml --bin gta-bank-cli
```

Building the historical desktop host also requires the original v0.16.0 `source/ui/` directory at `engine-0.16.0/ui/`, as configured in its `tauri.conf.json`. Its historical cross-build instructions are in `engine-0.16.0/tools/portable/BUILD.md`. The current release's frontend is at `../ui/`. Use the project-level build instructions for the current single-file editor.
