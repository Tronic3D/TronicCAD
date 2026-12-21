<!--
  Vorlage der Release-Seite in Tronic3D/TronicCAD, auf Englisch (beschlossen am
  10.12.2026). Ausgefüllt wird sie von `node scripts/release_notes.mjs`, siehe
  docs/RELEASE.md. Platzhalter: {{…}}. Veröffentlicht wird nur von Hand und nach Freigabe.
-->
<p align="center">
  <img src="https://raw.githubusercontent.com/Tronic3D/TronicCAD/{{tag}}/apps/desktop/src-tauri/icons/128x128.png" width="96" alt="TronicCAD" />
</p>

<h1 align="center">TronicCAD {{version}}</h1>

<p align="center">
  <b>Free and open-source electronics CAD: schematic, PCB, simulation and 3D.</b><br />
  In English, German, French and Chinese, for Windows, macOS and Linux.
</p>

<p align="center">
  <a href="https://ko-fi.com/H4Q12B1F4G"><img src="https://storage.ko-fi.com/cdn/kofi2.png?v=3" height="36" alt="Support TronicCAD on Ko-fi" /></a>
</p>

> **TronicCAD is open source and will stay open source.** The complete source code is in this repository under the [Apache License 2.0](https://github.com/Tronic3D/TronicCAD/blob/{{tag}}/LICENSE). There is no paid edition, no account and no telemetry. If you like TronicCAD, you can support its development on [Ko-fi](https://ko-fi.com/H4Q12B1F4G).

📖 **What TronicCAD can do, how it is built and how to build it yourself:** [README](https://github.com/Tronic3D/TronicCAD#readme) · [Deutsch](https://github.com/Tronic3D/TronicCAD/blob/main/README.de.md)

---

## What's new

{{highlights}}

<p align="center">
  <img src="https://raw.githubusercontent.com/Tronic3D/TronicCAD/{{tag}}/apps/desktop/src/help/images/en-US/schematic.jpg" width="49%" alt="Schematic editor" />
  <img src="https://raw.githubusercontent.com/Tronic3D/TronicCAD/{{tag}}/apps/desktop/src/help/images/en-US/pcb.jpg" width="49%" alt="PCB editor" />
</p>
<p align="center">
  <img src="https://raw.githubusercontent.com/Tronic3D/TronicCAD/{{tag}}/apps/desktop/src/help/images/en-US/view3d.jpg" width="49%" alt="3D view of the board" />
  <img src="https://raw.githubusercontent.com/Tronic3D/TronicCAD/{{tag}}/apps/desktop/src/help/images/en-US/simulation.jpg" width="49%" alt="Circuit simulation" />
</p>

## What TronicCAD does

- **Schematic:** symbols from the built-in library or your own, wires, buses, net labels, hierarchical sheets, electrical rule check (ERC).
- **Libraries:** symbol editor and footprint editor, footprint assignment in three columns, import of part data from datasheets.
- **PCB:** board outline, 1 to 8 copper layers, tracks and vias, an autorouter with several proposals, copper zones, design rule check (DRC), text and graphics on copper and silkscreen.
- **Manufacturing:** a ready-to-order checklist, Gerber, drill files, pick-and-place, bill of materials and STEP export of the board.
- **Simulation:** its own circuit simulator for operating point, DC, AC and transient analysis.
- **3D:** a 3D view of the assembled board.
- **Import:** KiCad and EasyEDA projects.

## Download

All files of this release are attached below under **Assets**.

| System | File | Size | SHA-256 |
|---|---|---|---|
{{files}}

**Windows:** run the setup and follow the steps; no administrator rights are needed. The setup is not code-signed yet, so Windows SmartScreen warns on the first start: click **More info → Run anyway**.

**macOS:** open the `.dmg` and drag TronicCAD into *Applications*. The app is not signed or notarized yet, so macOS blocks the first start: right-click TronicCAD in *Applications* and choose **Open**, or allow it under **System Settings → Privacy & Security**. The file runs on Apple Silicon and Intel Macs.

**Linux:** install the package with `sudo apt install ./<file>.deb` (Debian, Ubuntu 22.04 or newer, and derivatives).

**Check a download:** compare the SHA-256 in the table with `Get-FileHash .\<file>` (PowerShell), `shasum -a 256 <file>` (macOS) or `sha256sum <file>` (Linux).

## Updates

For now, downloads and updates come from GitHub only.

- **Windows:** TronicCAD checks this page for a new version (**Help → Check for updates**). Updates are signed; TronicCAD installs only an update whose signature and checksum match.
- **macOS and Linux:** **Help → Check for updates** opens this release page. Download the new file and install it over the old version.

Settings and projects are kept. Projects from an older version are brought up to date when you open them and saved in the current format; the previous file stays next to it as a `.bak` file.

## Requirements

- Windows 10 or 11 (64-bit) with WebView2 (included in Windows 11), macOS 11 or newer, or a 64-bit Linux with WebKitGTK 4.1
- 4 GB RAM; free disk space: about 2.5 GB on Windows (the setup brings the part library), 500 MB on macOS and Linux plus 1 GB if you download the part library
- A graphics card with WebGL2 for the 3D view

## Known issues

{{known_issues}}

All open points: [reports/KNOWN_ISSUES.md](https://github.com/Tronic3D/TronicCAD/blob/{{tag}}/reports/KNOWN_ISSUES.md) (in German).

## Help and feedback

- Handbook inside the program: **Help → Handbook**
- Project overview: [README](https://github.com/Tronic3D/TronicCAD#readme) (English) · [README.de.md](https://github.com/Tronic3D/TronicCAD/blob/main/README.de.md) (Deutsch)
- Report a bug or ask for a feature: [Issues](https://github.com/Tronic3D/TronicCAD/issues). Please give the version and the steps.
- Website: [troniccad.de](https://troniccad.de)

## License

TronicCAD is free and open-source software under the [Apache License 2.0](https://github.com/Tronic3D/TronicCAD/blob/{{tag}}/LICENSE). Third-party components: [THIRD_PARTY_NOTICES.md](https://github.com/Tronic3D/TronicCAD/blob/{{tag}}/THIRD_PARTY_NOTICES.md). © 2026 TronicCAD.

The parts and pinouts that come with TronicCAD have not been checked against their datasheets. Please check them yourself before you manufacture a board.

<p align="center">
  <a href="https://ko-fi.com/H4Q12B1F4G"><img src="https://storage.ko-fi.com/cdn/kofi2.png?v=3" height="36" alt="Support TronicCAD on Ko-fi" /></a>
</p>
