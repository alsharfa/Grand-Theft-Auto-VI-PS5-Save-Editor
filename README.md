<p align="center">
  <img src="docs/assets/hero.svg" alt="GTA VI PS5 Save Editor — Your story. Your save." width="100%">
</p>

<h1 align="center">GTA VI PS5 Save Editor</h1>

<p align="center">A Windows desktop editor for decoded GTA VI PS5 story saves.</p>

<p align="center">
  <a href="https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.23/GTA_VI_Save_Editor_v0.20.23_Windows_x64.zip"><img src="docs/assets/download-windows.svg" alt="Download for Windows" height="56"></a>
  &nbsp;
  <a href="https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.20.23"><img src="docs/assets/view-release.svg" alt="View release" height="56"></a>
</p>

<p align="center"><strong>v0.20.23</strong> &nbsp; · &nbsp; Windows x64 &nbsp; · &nbsp; 32.96 MB ZIP</p>

<p align="center"><a href="https://alsharfa.github.io/Grand-Theft-Auto-VI-PS5-Save-Editor/"><strong>Visit the website</strong></a></p>

---

## Collections, at a glance

**v0.20.23** adds a visual **Collections** screen inspired by the game's menu. Choose one story slot, select a category and open a tile for its details.

- **Collectible cards** — 20 community reference families, with the separate saved card-set checklist alongside them.
- **WAiNK locations** — 128 map references, with the saved checklist percentage shown separately.
- **Exploration** — eight groups covering magazines, bottles, flamingos, street art, doubloons, book swaps, watches and basketball hoops.

The view keeps **saved progress**, **pending changes** and **Unknown** status clear. Supported bottle and magazine edits enter the established review-and-save-copy workflow. **Saved fields & cheats** opens the existing controls; **Back to collections** returns to the visual view. [Read the Collections release notes](docs/releases/v0.20.23.md).

## Expanded game database

The compact, offline **Game guide** includes **10,978 entries**. Open **Game database**, choose a category and search a name. Open a result for its available details and source link.

- **208 weapons**, including **127 explicitly identified unique variants** such as Assassin Nipper .38. Use **Unique weapons only**, then compare published damage, accuracy or range ratings, magazine size and prices.
- **560 vehicles**, with performance ratings, top speed in mph and seat counts where the source supplies them.
- **2,655 collectibles**, **7,161 places and activities**, **198 missions**, **80 challenges**, **61 cheats** and **55 trophies**.

**Show story spoilers** starts off. Mission names and flagged entries appear when enabled; map sources do not flag every location. Unknown statistics show **Not published**. Ratings use a 0–10 scale and are separate from values with physical units, such as top speed in mph. No fire-rate or DPS values are guessed.

Switch to **Save items** for the established inventory, wardrobe and supported save edits. Its static catalogue expands to **40,035 records**, with **13,832 new reference-only definitions** and **754 clearer existing labels**. Reference entries do not grant unsupported writes.

The package includes all records from the selected source snapshots checked on **9 December 2026**. It does not guarantee that every game item is documented. [Read database coverage and sources](docs/releases/v0.20.22.md).

## Your cars, made simple

Open **Vehicles** to see **Your cars**.

- **Add a car** — choose from the cars available for your save.
- **Replace…** — pick a new car for the saved car you selected.
- **Remove…** — check the car and add its removal to your changes.

Each change appears in **Changes waiting to save**, with **Undo** beside it. Finish with **Review & save copy…**. Technical IDs and extra tools are tucked under **Details** and **More options**.

A complete vehicle record and compatible location are still required. The bundled registration catalogue supports **57 models across 105 model-and-location choices**. The larger reference guide does not add compatible donor records or new registrations.

## Ready in three steps

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>Download &amp; extract</h3>
      <p>Download the Windows ZIP and extract it to a folder.</p>
    </td>
    <td width="34%" valign="top">
      <h3>Open your save</h3>
      <p>Run <code>GTA_VI_Save_Editor.exe</code>, then open a decoded story save or complete decoded save ZIP.</p>
    </td>
    <td width="33%" valign="top">
      <h3>Review &amp; save a copy</h3>
      <p>Make your changes and choose <strong>Review &amp; save copy</strong>. Keep your original save.</p>
    </td>
  </tr>
</table>

## Downloads & links

- **[Windows x64 download](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.23/GTA_VI_Save_Editor_v0.20.23_Windows_x64.zip)** — the packaged desktop editor, 32.96 MB.
- **[Source ZIP](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.23/GTA_VI_Save_Editor_v0.20.23_Source.zip)** — maintained source and build notes, 57.10 MB.
- **[Release page](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.20.23)** — release information and assets.
- **[SHA-256 checksums](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.23/SHA256SUMS.txt)** — verify the Windows and source downloads.

<details>
<summary><strong>Package details</strong></summary>

Run `GTA_VI_Save_Editor.exe` from the extracted Windows package. The separate **Source ZIP** supplies the maintained Go launcher/importer, web UI and Rust story-worker source, with build notes. The pinned desktop host remains a runtime dependency; its historical source does not reproduce that host executable.

Use the attached **Source ZIP** for application source. GitHub's automatic **Source code** archives contain this repository's website and documentation.

This release adds the Collections view and preserves existing save-edit permissions and vehicle registration checks. The 20 reference card families are not the saved 15-set checklist, and the 128 WAiNK references are not a saved discovery count. Individual card/location mappings remain unknown. The [release notes](docs/releases/v0.20.23.md) describe the validation scope. Windows application launch and PS5 loading, gameplay acceptance and persistence have not been tested for this build.

**Windows ZIP · SHA-256**

```text
b3293a2eff43de4e3cbb10f362f3b4bb8416f854dee024f7cdc6fb5320798013
```

**Source ZIP · SHA-256**

```text
8df91a6b092df2820e16df168a88a8b4e76d77810ae93f790aa6f23a7601ad70
```

**Windows executable · SHA-256**

```text
c84098aebfa2459b4c9b281c9a134b5aa4ddd592bd43738ab3ac680a606bbb13
```

</details>

## Data credits

Source: [gtatown.com](https://gtatown.com/creators/data). Map data from [Open GTA 6 Map (fbritoferreira)](https://github.com/fbritoferreira/gta6), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Save definitions use the pinned [NotHGM GTA VI hash database](https://github.com/NotHGM/gta6-hash-database/tree/66a512b7943ac226c3d1a6764b65f2f2eeac1410). Attribution, per-entry source links and licence notices are included in the application. This website hosts release information, not raw source feeds.

---

<p align="center">GTA VI PS5 Save Editor &nbsp; · &nbsp; <a href="https://github.com/alsharfa">alsharfa</a></p>
