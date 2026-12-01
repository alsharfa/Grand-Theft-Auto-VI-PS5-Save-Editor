<p align="center"><img src="ui/art/gta-vi-logo.png" width="178" alt="Grand Theft Auto VI"></p>

# GTA VI PS5 Save Editor v0.18.8

This project builds the single-file Windows x64 editor for decoded PS5 story saves. The desktop application opens the character, wardrobe, vehicle and main save tools in the same window.

[Download for Windows x64](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.18.8/GTA_VI_Save_Editor_v0.18.8_Windows_x64.zip) · [Release notes](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.18.8)

Version 0.18.8 adds the GTA VI logo to the editor header and the Windows application icon. It includes the v0.18.7 character, criminal profile, wardrobe and saved vehicle tools.

## Using the workspace

Extract the Windows ZIP, run `GTA_VI_Save_Editor.exe`, and choose **Open saves…**. Use **Open folder…** for a decoded save directory. The open filename appears above the editing area. On a wide window, choose a section in the sidebar. On a narrow window, use the **Section** selector.

The footer keeps **Pending changes** and **Save edited copy…** within reach while the editing panel scrolls. **Reference** opens the item database and trophy tracker. **File → Export files…** opens the separate slot and loose-file export options when the current save supports them.

## Criminal profiles

1. Open a decoded story file or ZIP with **Open saves…**, then select **Criminal profiles…**. If prompted, use **Choose original file…** to select the same input. Profiles and Saved vehicles can reuse a file already verified for the open workspace.
2. Select a save slot. Under **Apply preset to**, choose **Jason**, **Lucia**, or **Both characters**, then select **Set to Professional**. You can also type a temperament score for either character. A preset enters **0** for the selected characters in the selected slot.
3. Switch between Manual and Autosave to edit another slot. Every slot with a draft is marked **edited**. **Review changes** shows the slot and before-and-after values for each character. **Save edited copy…** writes all reviewed profile changes into one copy. Open that copy to continue editing. The main editor and Characters have separate pending-edit queues.
4. On PS5, open **Pause → Jason & Lucia → Criminal Profile** to check the displayed profile.

### Why the preset uses zero

In the inspected game executable (SHA-256 `f32c890c6adfd788ef3ec01035498dc3a3f4c6d4a93098e321091de68c078772`), the loader reads each character’s `temperamentLevelProgress` field (identifier `0x177CAA16`) and copies the value into the live character record. Its profile classifier at EBOOT file offset `0x0168AC00` returns internal value 7 for an input of zero. The profile-name table maps 7 to **Professional**. The preset changes this score only. It carries no verified effect on active wanted stars or a permanent Irredeemable state.

The manual editor accepts −100 through +0.25 in the game's six-decimal format. Other tier cutoffs remain unverified. The serialized field and the observed editing range are also documented in [Save Garage's PlayerCharacter research](https://github.com/NotHGM/save-garage/blob/2378587dc44069787436bdb016607b1fb5a3b20a/engine/player.py).

## Replace or remove a saved car

1. Open **Vehicles → Saved vehicles**. If the garage requests a source, select **Check original file…** and choose the decoded story file or ZIP already open. One selection checks the registrations in all available slots. For multiple loose files, or a packed save paired with a decoded reference, choose **Save workspace copy…** in the main editor first. Use the resulting ZIP for Criminal profiles, garage preparation, or vehicle removal so the export includes the companion files.
2. Use **Find a saved vehicle** to search by name or registration ID. Read each registration’s removal status in the list. An eligible row says **Can remove**. A blocked row explains what the check found, such as cargo, an attachment, or an identity shared with another save record. Multiple registrations for the same model are shown individually by registration ID. Saved bodies without a registration and unlinked inventory rows can be inspected.
3. To replace a car, choose **Replace…** for its registration, select an available model, review the pending change, and choose **Save edited copy…**. A replacement can change fitted parts.
4. To remove an eligible car, choose **Remove…** beside it and save a new copy from the confirmation dialog. Resolve any other pending edits first. Open the exported copy for further edits.

The removal writer rechecks the selected registration, removes its vehicle body and matching inventory row, adjusts the combined inventory index, and verifies the other registrations before export. A supported desktop file picker also reads the destination back after saving. In download mode, the dialog reports that a download was requested.

## Vehicle presets

Choose **Vehicle presets → Open save…** to open a decoded story ZIP or a loose story file directly in **Vehicles → Saved vehicles**. Use **Open folder…** for a decoded save directory. If a save is already open, **View cars** reuses the current workspace and slot. **Open another save…** follows the editor's existing pending-change review.

**Choose donor save…** reads another story file or ZIP to look for additional vehicle placements for a portable copy of the editor. The result shows the donor filename, readable slot count, new placements, existing or repeated placements and unsupported records. A valid donor can have zero new placements. The importer also recognizes renamed decoded story members inside a ZIP by their JSAV signature.

## Changes in v0.18.2

- Inventory descriptions retain item guidance, the missing-character message and the applicable quantity range together.
- The line-based character bridge accepts request payloads up to 2 MiB. It sends one error with ID zero for an oversized line, discards that line and continues with the next request. The desktop window uses the separate HTTP bridge.
- The Windows launcher reports a nonzero child exit in decimal and hexadecimal, then returns the original exit status. A normal zero exit closes quietly. Start and wait failures have separate error messages.
- `desktop/server.go` uses standard Go formatting.

## Build on Windows

Extract the whole ZIP to a local folder first. The desktop build uses Python and Brotli. The included, hash-verified launcher supports UI-only builds. Recompiling the Go launcher requires Go. Go 1.23.12, Python 3.12, and Brotli 1.1.0 were used for the reference rebuild. The compiled Windows icon and manifest resource is included alongside its editable source in `desktop/windows/`.

1. Make Go and Python available in your terminal. You can check with `go version` and `py -3 --version`.
2. From the extracted project folder, install the Python compression dependency with `py -3 -m pip install -r requirements-build.txt`.
3. Run **Build.cmd --bundled-launcher** to reuse the shipped launcher, or run `py -3 build.py` to compile it from Go. The result is **build/GTA_VI_Save_Editor.exe**.

On Linux, the same build uses `python3 build.py` and cross-compiles the Windows x64 executable. A system Brotli library also works on supported Linux hosts. The default build prints the SHA-256 of its output. To check for an exact release reproduction on the reference toolchain, run `py -3 build.py --bundled-launcher --verify-release`. Changes to source, compiler, Brotli, or the zlib used by Python may change the file hash. The v0.18.8 reference build uses the bundled launcher and zlib 1.3.2. The SHA-256 check is exact and compression library versions can affect the result.

## Where to make changes

| Area | Source | What it controls |
| --- | --- | --- |
| Criminal profile scores | `ui/criminal-profile-data.js`, `ui/criminal-profiles.js`, `ui/story-blocks.js` | Matches character identity, validates score changes and builds reviewed copies |
| Character quantities | `desktop/inventory.go`, `desktop/limits.go` | Reads each character’s pocket, checks item and owner ranges, and validates inventory writes |
| Jason-to-Lucia copying | `desktop/plan.go` | Chooses upgrades using the recipient’s allowable range |
| Wallets | `desktop/wallet.go` | Locates each wallet and synchronizes the pocket stack, statistic, and combined cash total |
| Vehicle storage | `desktop/vehicle_storage.go`, `desktop/cargo_reader.go` | Identifies mounted trunk variants, counts directly attached records and shows saved quantities |
| Vehicle preset importing | `desktop/presets/` | Reads donor saves and builds the updated placement catalogue |
| Save export | `desktop/document.go`, `desktop/story.go` | Reads decoded saves and ZIPs, writes edits to a copy, and checks the exported data |
| Editor interface | `ui/index.html`, `ui/app.js`, `ui/style.css` | Main window, Characters dialog, vehicle storage inspector and editing controls |
| Single-file application | `desktop/main_windows.go`, `desktop/server.go`, `desktop/bundle.go`, `build.py` | Starts the local desktop session and packages the native engine and runtime DLLs into the final EXE |

The 45 cataloged pocket rules are editor rules. A larger stack on Jason cannot raise Lucia’s limit. Cargo inspection is read-only. The variant label “Trunk Storage 4” is displayed as saved, and the inspector reports the quantity of each direct cargo record. The maximum cargo weight or slot count allowed by the game remains unverified.

## Native source and build inputs

The release build reuses the pinned desktop launcher built from `desktop/` and embeds the editable frontend from `ui/` into the version-pinned native editor in `vendor/`. All 487 registered UI assets are supplied. The build reads back all embedded UI assets and verifies the packaged runtime. The native host reserves a fixed amount of compressed space for its shared UI resources. The builder bundles the vehicle, profile and shared JSAV scripts into app.js and losslessly recompresses picture-data.js with a larger Brotli window. It verifies all resource bytes after packaging.

The available Rust sources live under `native/`. They include the two Focus crates and the earlier v0.16.0 Rust/Tauri engine. See `native/README.md` for their provenance and coverage. The exact later Rust/Tauri host source used for v0.18.3 was unavailable. The included compiled host and runtime DLLs let this archive reproduce the delivered application. The game EBOOT and personal save files are outside the source package.

## Tests and reference output

From the project root, run the Go module’s tests in PowerShell:

```powershell
Push-Location desktop
go test ./...
Pop-Location
```

Self-contained tests run with generated data. Additional fixture-specific tests skip unless their named inputs are provided. See `tests/README.md` for the Chromium UI tests and the synthetic save round trip.

The v0.18.8 reference Windows x64 executable is 33,546,463 bytes. Its SHA-256 is

```text
dabe4cfd02d54168205c57fcf98336a081821abe62fb0c573a1c2d60932d3514
```

The release was packaged on Linux. The native Windows 11 file dialogs and the game’s handling of exported saves require a Windows and PS5 check respectively.

## Artwork

This is an unofficial, fan-made save editor. The Grand Theft Auto VI name and logo belong to Rockstar Games. The logo was cropped from the transparent artwork on [Rockstar Games’ GTA VI site](https://www.rockstargames.com/VI/media/artwork-wallpapers).
