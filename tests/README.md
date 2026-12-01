# Browser regression tests

The browser tests exercise the interface in `ui/`. Character, layout and vehicle-action tests generate sample data. The profile dialog test takes a decoded story file as input. You can run them from the extracted project's root on Windows, Linux or macOS.

## Setup

Use Python 3.9 or later. Install the Python browser driver and Chromium in your Python environment.

```shell
python -m pip install playwright
python -m playwright install chromium
```

On Linux, Playwright can install system browser dependencies with `python -m playwright install --with-deps chromium`. To use an existing Chromium installation, supply `--chromium` followed by the path to its executable. On Windows, `py` can be used in place of `python`.

## Single-window interactions

```shell
python tests/test_character_window.py
```

This test controls the file-picker and save responses. It checks a 390-pixel window, keyboard navigation, per-character bounds, clothing selection, repair requests, queued changes across slots, close confirmation, cancellation, and editing the queue after a failed validation. In Vehicle presets it opens a target file and a target folder, tests a cancelled or failed picker, and returns to an open save with a pending edit. It checks donor import independently, along with the read-only cargo view in occupied and empty slots.

## Workspace layout and keyboard controls

Run `python tests/test_workspace_layout.py` to check four window sizes from 320 × 568 to 1060 × 640. This covers section selection, keyboard focus after opening and resuming, menu and dialog return focus, garage search, vehicle row alignment, and access to the save action while scrolling.

## Character save round trip

Install Go 1.23 or later and make `go` available on your PATH.

```shell
python tests/test_wallet_roundtrip.py
```

This test builds a temporary test executable from `desktop/` and its synthetic wallet fixture. It starts the production Go HTTP handler and a local server for the shipped interface on two automatically assigned loopback ports. Only the startup connection values and the file-picker selections are supplied by the test.

Chromium opens the generated story file, changes Lucia’s pocket cash from 146 to 212, reviews the change, and exports a copy. Go then reads that copy from disk, checks the wallet and its corresponding cash records, confirms Jason still has 9,999, and compares the original with its initial bytes. All test saves and the test executable live in a temporary directory.

You can select a specific Go installation with `--go` followed by its executable path. A successful run ends with `PASS`. These browser tests cover the source interface and the wallet codec. Desktop packaging, interactive Windows dialogs, and console gameplay require their own checks.

## Saved vehicle actions

Run the lossless removal and ZIP checks with a recent Node.js:

```shell
node tests/test_vehicle_removal.cjs
node --test tests/vehicle-files.test.cjs
```

The removal test accepts an optional decoded JSAV path for additional in-memory read-back checks. The synthetic tests cover removing first, middle and last entries, repeated model IDs, tracked vehicles and malformed indexes. The file tests cover source identity, manual and autosave targeting, archive preservation, cancellation and simulated destination read-back.

Run `python tests/test_vehicle_actions.py` with Playwright and Chromium installed. It exercises the Saved vehicles buttons on desktop and compact layouts, checks which registration and slot are sent to the native export command, and checks pending-edit handling. The native picker and export command use controlled responses in this test.

## v0.18.4 release check

The Windows x64 package reproduced byte-for-byte with the bundled launcher. All 487 embedded interface resources read back correctly. The native engine code, runtime DLLs and vehicle preset catalog matched the previous release. The GUI and Windows version resources identify v0.18.4.

On a decoded manual save with six registered cars, two individual removals produced copies with five registered cars. An independent parser verified that the outgoing body and registration were removed, the other vehicle bodies and their CRCs matched, and all 80 unrelated story blocks matched byte-for-byte. Both slots of a test ZIP were checked to distinguish the edited manual slot from the unchanged autosave. The release's embedded UI was also exercised in Linux QtWebEngine using the real input bytes and simulated Windows picker responses. Native Windows dialogs and in-game loading were not exercised.

## Criminal profile scores

Run `node --test tests/test_criminal_profile.cjs` for the profile codec. To also check game-written stories, set `CRIMINAL_PROFILE_SAVES` to decoded JSAV paths separated by the operating system's path separator. Run `python tests/test_criminal_profiles_ui.py PATH_TO_DECODED_STORY` with Playwright and Chromium for the dialog scenarios.

The validation inputs included one loose manual save and both story slots from a decoded ZIP. For one- and two-character changes, an independent reader verified only the requested score tokens changed in the PlayerCharacter payload and compared the remaining 81 blocks byte-for-byte. The ZIP comparison checked all remaining local member records, including the other story slot. Existing vehicle-removal and ZIP tests were also run after sharing the JSAV reader between features. A Linux browser exercised the packaged dialog with real story bytes and simulated picker responses. Native Windows 11 operation and profile changes seen in PS5 gameplay remain unverified.

## v0.18.6 profile and garage checks

The profile browser tests cover the Professional preset for one or both characters, distinct Manual and Autosave drafts, returning to an edited slot, validation before review, canceling the destination picker, and saving both slots in one ZIP. The ZIP codec test reopens every requested slot after the last change and compares unrelated members against their original bytes.

The garage tests exercise a single source selection for two slots, distinct removal decisions and replacement targets for two registrations of the same model, attempts to use a different file, and conflicts with pending edits in the main editor and Characters. The real loose story used for release testing had six registrations. Removing either eligible car from an independent in-memory copy produced five registrations. The other five registration links still matched the input.

The real two-slot ZIP had 21 members. One test set Jason to 0 in Manual and Lucia to 0 in Autosave. After export, an independent ZIP and JSAV reader found that 19 members were unchanged and only the PlayerCharacter payload differed in each 82-block story. These checks verify the edited files on the host. The displayed profile and vehicle behavior after loading a copy on PS5 still require a console test.

## v0.18.7 workspace and export checks

Run the vehicle and profile UI tests above for registration search, recovery from a vehicle list with no reported entries, per-slot removal checks, close confirmation during a profile edit or write, and the combined-workspace export path.

The release checks also exercised a cancelled main export, a failed export, a successful retry, and a receipt showing the reopened value. The profile and garage checks used a decoded loose story and a two-slot ZIP. Native file pickers were simulated in the Linux browser runs. Native Windows execution and PS5 gameplay require separate tests.
