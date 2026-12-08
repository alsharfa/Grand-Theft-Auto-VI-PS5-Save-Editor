<p align="center">
  <img src="docs/assets/hero.svg" alt="GTA VI PS5 Save Editor — Your story. Your save." width="100%">
</p>

<h1 align="center">GTA VI PS5 Save Editor</h1>

<p align="center">A Windows desktop editor for decoded GTA VI PS5 story saves.</p>

<p align="center">
  <a href="https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.20/GTA_VI_Save_Editor_v0.20.20_Windows_x64.zip"><img src="docs/assets/download-windows.svg" alt="Download for Windows" height="56"></a>
  &nbsp;
  <a href="https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.20.20"><img src="docs/assets/view-release.svg" alt="View release" height="56"></a>
</p>

<p align="center"><strong>v0.20.20</strong> &nbsp; · &nbsp; Windows x64 &nbsp; · &nbsp; 31.7 MB ZIP</p>

<p align="center"><a href="https://alsharfa.github.io/Grand-Theft-Auto-VI-PS5-Save-Editor/"><strong>Visit the website</strong></a></p>

---

## A clearer way to manage your cars

- **Find a supported model** by name or model ID, with registration status and destination filters.
- **Register or replace** using the save's available destinations. Duplicate models stay distinct by their exact registration ID.
- **Review and undo queued changes**, including changes affecting both story slots, before saving a copy.
- **Import complete donor registrations**, including models absent from the name dictionary. Unknown names appear as `Vehicle 0xXXXXXXXX`.

A complete donor record and a compatible destination or replacement target are still required. A model ID alone cannot create a vehicle. [Read the v0.20.20 release notes](docs/releases/v0.20.20.md).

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

- **[Windows x64 download](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.20/GTA_VI_Save_Editor_v0.20.20_Windows_x64.zip)** — the packaged desktop editor, 31.7 MB.
- **[Source ZIP](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.20/GTA_VI_Save_Editor_v0.20.20_Source.zip)** — maintained source and build notes, 56.1 MB.
- **[Release page](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/tag/v0.20.20)** — release information and assets.
- **[SHA-256 checksums](https://github.com/alsharfa/Grand-Theft-Auto-VI-PS5-Save-Editor/releases/download/v0.20.20/SHA256SUMS.txt)** — verify the Windows and source downloads.

<details>
<summary><strong>Package details</strong></summary>

Run `GTA_VI_Save_Editor.exe` from the extracted Windows package. The separate **Source ZIP** supplies the maintained Go launcher/importer, web UI and Rust story-worker source, with build notes. The pinned desktop host remains a runtime dependency; its historical source does not reproduce that host executable.

Use the attached **Source ZIP** for application source. GitHub's automatic **Source code** archives contain this repository's website and documentation.

Validation: **185 Node tests passed** (38 optional skips), **73 top-level Go tests passed** (32 optional skips), and **81 Rust tests passed**. The vehicle manager passed desktop and mobile Chromium checks, and the rebuilt worker passed registration, replacement and read-back integration checks. These checks do not establish in-game compatibility. The Windows application was compiled but not launched; PS5 loading, gameplay acceptance and persistence were not tested.

**Windows ZIP · SHA-256**

```text
0103dd8123bb09db8add3691ca47cdfaacf60bf8de1df0db361e4578cdc2479f
```

**Source ZIP · SHA-256**

```text
7aec9552ef4bbd955b86bc92b1e9eb3a49ae5087e336b79176854ab0ced9e4e4
```

**Windows executable · SHA-256**

```text
5994c7a97ba0119b4940d7872648cea3a52a6076c16043154e6bd8ae5f7e4812
```

</details>

---

<p align="center">GTA VI PS5 Save Editor &nbsp; · &nbsp; <a href="https://github.com/alsharfa">alsharfa</a></p>
