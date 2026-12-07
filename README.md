# Grand Theft Auto VI PS5 Save Editor

Windows x64 desktop editor for decoded GTA VI PS5 story saves.

## Download v0.20.19

**[Download the Windows x64 ZIP](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.19/GTA_VI_Save_Editor_v0.20.19_Windows_x64.zip)**

[Release notes](docs/releases/v0.20.19.md) · [SHA-256 checksum](downloads/v0.20.19/SHA256SUMS.txt)

The download is the supplied v0.20.19 Windows package, preserved byte for byte. Its filename has been normalized for publication.

## Get started

1. Download the ZIP and extract it to a folder.
2. Run `GTA_VI_Save_Editor.exe` on 64-bit Windows.
3. Open your decoded story save or a complete decoded save ZIP.
4. Make your changes, then choose **Review & save copy** to review them and save a separate copy.

Keep your original save so you can return to it if needed.

## Editing areas

| Area | Controls described in the packaged guide |
| --- | --- |
| **Characters → Edit health, stamina & focus** | Ordinary capacities for Jason, Lucia, or both, using the 0–100 scale |
| **Characters → Set workout levels** | Strength, Cardio, and Focus workout levels, from Level 1 to Level 4 |
| **Characters → Health & armor** | Actual saved health and armor amounts |
| **Bank / Max money** | Existing bank and money tools |

The capacity scale is separate from actual saved health. **A capacity value of 100 does not mean that actual health is limited to 100 HP.**

## Changes in v0.20.19

According to the README included with the Windows package:

- Removed the built-in **999999 health** preset.
- Removed experimental **999 stamina/focus capacity** options.
- Retained **Level 1–4** workouts and **0–100** ordinary capacities.
- Kept actual current health and its saved base maximum separate when changing capacities.
- Preserved existing boosted values until the corresponding fields are edited.
- Separated old capacity boosts in pending recovery so other pending groups can still be recovered.
- Retained the existing bank, maximum-money, and armor tools.

## Verification

Publication checks confirmed that the ZIP is intact and contains a Windows x64 executable with embedded file and product version **0.20.19**.

**Windows launch and PS5 save loading were not tested during publication.** These package checks do not establish gameplay behavior. The packaged guide does not claim verified invincibility or permanent armor.

## Package contents and source

The Windows ZIP contains:

- `GTA_VI_Save_Editor.exe`
- `README.txt`

This repository currently distributes the supplied compiled Windows package and its documentation. Application source code was not included in the supplied ZIP. No personal save or game EBOOT is included as an archive entry.
