<p align="center">
  <img src="docs/assets/hero.svg" alt="GTA VI PS5 Save Editor — Your story. Your save." width="100%">
</p>

<h1 align="center">GTA VI PS5 Save Editor</h1>

<p align="center">A Windows desktop editor for decoded GTA VI PS5 story saves.</p>

<p align="center">
  <a href="https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.21/GTA_VI_Save_Editor_v0.20.21_Windows_x64.zip"><img src="docs/assets/download-windows.svg" alt="Download for Windows" height="56"></a>
  &nbsp;
  <a href="https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.20.21"><img src="docs/assets/view-release.svg" alt="View release" height="56"></a>
</p>

<p align="center"><strong>v0.20.21</strong> &nbsp; · &nbsp; Windows x64 &nbsp; · &nbsp; 32.0 MB ZIP</p>

<p align="center"><a href="https://alsharfa.github.io/Grand-Theft-Auto-VI-PS5-Save-Editor/"><strong>Visit the website</strong></a></p>

---

## Your cars, made simple

Open **Vehicles** to see **Your cars**.

- **Add a car** — choose from the cars available for your save.
- **Replace…** — pick a new car for the saved car you selected.
- **Remove…** — check the car and add its removal to your changes.

Each change appears in **Changes waiting to save**, with **Undo** beside it. Finish with **Review & save copy…**. Technical IDs and extra tools are tucked under **Details** and **More options**.

A complete vehicle record and compatible location are still required. [Read the v0.20.21 guide](docs/releases/v0.20.21.md).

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

- **[Windows x64 download](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.21/GTA_VI_Save_Editor_v0.20.21_Windows_x64.zip)** — the packaged desktop editor, 32.0 MB.
- **[Source ZIP](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.21/GTA_VI_Save_Editor_v0.20.21_Source.zip)** — maintained source and build notes, 56.1 MB.
- **[Release page](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.20.21)** — release information and assets.
- **[SHA-256 checksums](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.21/SHA256SUMS.txt)** — verify the Windows and source downloads.

<details>
<summary><strong>Package details</strong></summary>

Run `GTA_VI_Save_Editor.exe` from the extracted Windows package. The separate **Source ZIP** supplies the maintained Go launcher/importer, web UI and Rust story-worker source, with build notes. The pinned desktop host remains a runtime dependency; its historical source does not reproduce that host executable.

Use the attached **Source ZIP** for application source. GitHub's automatic **Source code** archives contain this repository's website and documentation.

This release simplifies the vehicle interface and retains the existing registration checks and save writers. The [release notes](docs/releases/v0.20.21.md) describe the validation scope. Windows application launch and PS5 loading, gameplay acceptance and persistence have not been tested for this build.

**Windows ZIP · SHA-256**

```text
0936c8825a12e917e27113b7a15b0a31e75a131cac8d76c7712f836ee7689503
```

**Source ZIP · SHA-256**

```text
ac78c53382c5c2d868ccf9155855d0252c2e7428142d73532a4e5bc87523d14d
```

**Windows executable · SHA-256**

```text
ad8637189d2e130e6eda1b2fc3970c8ad02fd830cc3f98838b8246ea6aa61637
```

</details>

---

<p align="center">GTA VI PS5 Save Editor &nbsp; · &nbsp; <a href="https://github.com/alsharfa">alsharfa</a></p>
