# TronicCAD

**English** · [Deutsch](README.de.md)

Electronics CAD for schematics and PCBs. Rust core, Tauri desktop app, React interface.

## 🎉 TronicCAD 0.4.0 is out

**The TronicCAD part library is here** – a large library of symbols, footprints and 3D models, included in the Windows setup and available as a signed download on macOS and Linux. Also new: parts in units (U1A, U1B …), real pad shapes and slots, colored 3D models, footprint assignment for several parts at once and by keyboard, and three finished example projects.

**Projects from the Pi HAT and Pico templates of 0.3.0 or earlier:** check the corner pins of the connector before ordering, neighboring pins were shorted.

| | |
|---|---|
| **Download** | [GitHub release 0.4.0](https://github.com/Tronic3D/TronicCAD/releases/tag/v0.4.0) · [troniccad.de/en/download](https://troniccad.de/en/download) |
| **Files** | Windows setup (`.exe`), macOS universal for Apple Silicon and Intel (`.dmg`), Debian/Ubuntu (`.deb`) |
| **Support** | [Ko-fi](https://ko-fi.com/H4Q12B1F4G) |

**TronicCAD is open source and will stay open source.** Free software under the [Apache License 2.0](LICENSE): every feature for everyone, with no activation, no account and no telemetry.

> **Not signed yet:** Windows and macOS warn on the first start. Fully tested on Windows 11; the macOS and Linux packages are built but not yet tested on real computers. **No manufacturer has checked the manufacturing data yet.** Status per criterion: [docs/RELEASE_READINESS.md](docs/RELEASE_READINESS.md), known limitations: [reports/KNOWN_ISSUES.md](reports/KNOWN_ISSUES.md). Most of the project documentation is in German.

## What works today

- Create, save, save as, open and close projects (`.tronic`, format in [docs/specs/project-file-format.md](docs/specs/project-file-format.md))
- Atomic saving, a backup of the previous version, a checksum check on opening
- Detection of changes made outside TronicCAD instead of silent overwriting
- Protection of unsaved changes on closing
- Automatic backup every 30 seconds, recovery after a crash
- Start page with the five newest projects from "Recently opened" and the projects folder; older projects are updated and saved on opening, the old file stays as `.bak`
- Languages de-DE, en-US, zh-CN and fr-FR, switchable at any time and remembered
- Schematic: parts, wires, buses, net labels, several sheets, hierarchical blocks, undo, copy, mirror, rotate, reference numbering
- Own part library with 18 categories, symbol editor, footprint editor and footprint assignment, own library folders with one file per part ([specification](docs/specs/libraries.md)), KiCad libraries as a source
- ERC with markers in the drawing, netlist with export
- PCB: 1 to 8 layers, sync with the schematic, placing, tracks, vias, copper zones, ratsnest, length display
- Autorouter with preview and undo, whose results pass the DRC
- DRC with markers in the drawing
- Manufacturing data: Gerber, Excellon, bill of materials, pick-and-place list
- Simulation: operating point, DC sweep, AC and transient with an own engine, charts, CSV, SPICE netlist for comparison. Simplified models; ICs without a model are reported ([limits](docs/specs/simulation.md))
- AI assistant: rule analysis without a model or network, your own local server or a cloud provider of your choice, consent before anything is sent, keys in the operating system's key store, changes only with preview and approval. **No model included, not yet tested with a real model** ([limits](docs/specs/ai.md))
- Sync and backup: folder or NAS, WebDAV, S3 and an own cloud service, versions, comparison, restore, conflicts without silent data loss, usable offline. **No TronicCAD cloud service is running** ([limits](docs/specs/cloud.md))
- Installer for Windows, without administrator rights and fully uninstallable. Disk image for macOS (universal), Debian package for Linux. None of them signed. Handbook in four languages inside the app.
- Updates: a signed process with channels that rejects tampered and older updates, an automatic rollback if a new version does not start; after a successful start only the newest version stays installed. Updates come from GitHub Releases. **Installing from within the program on Windows only;** on macOS and Linux, "Check for updates" opens the release page.
- Extensions: own tools in any language ([guide](docs/EXTENSIONS.md)), only after consent and only in the checked version.
- Third-party components: all programs and source code used, with their licenses, are listed in the app under Help.
- Teamwork: teams with five roles, invitations, areas and locks that the server checks against the content, automatic merging of separate areas, comments, audit log, a team server to host yourself ([limits](docs/specs/team.md), [guide](docs/SELF_HOSTING.md))
- 3D view: board with copper and parts, import of STEP, STL, OBJ and WRL, collision, clearance and height checks, export of the board as STEP ([limits](docs/specs/view3d.md))

Fully tested on Windows 11 only. On Ubuntu 26.04 in WSL, all Rust and interface tests pass, and the app installs and starts (`scripts/verify_linux.py`). In CI, `e2e/linux.mjs` drives part of the interface on Linux. On macOS, only the Rust tests have run.

## Development

Requirements: Rust (stable), Node.js LTS, on Windows the MSVC build tools and WebView2, on Linux the [Tauri system libraries](.github/workflows/ci.yml).

```bash
cd apps/desktop && npm ci
```

```bash
cd apps/desktop && npx tauri dev
```

Run all checks and regenerate `reports/QUALITY_REPORT.md`:

```bash
node scripts/quality.mjs
```

## Structure

| Path | Content |
|---|---|
| `crates/tronic-core` | Domain model, without I/O and UI |
| `crates/tronic-project` | File format, atomic saving, session, automatic backup, archive, library folders |
| `crates/tronic-appdata` | Settings and project list in SQLite |
| `crates/tronic-schematic` | Schematic model, commands, connections, netlist |
| `crates/tronic-library` | Built-in part library, library file |
| `crates/tronic-erc` | Electrical rule check |
| `crates/tronic-pcb` | Board model, commands, copper analysis, zones |
| `crates/tronic-drc` | Design rule check |
| `crates/tronic-router` | Autorouter |
| `crates/tronic-fab` | Gerber, Excellon, lists |
| `crates/tronic-gerber` | Own reader for Gerber and Excellon, comparison with the board |
| `crates/tronic-readiness` | "Ready to order" checklist |
| `crates/tronic-profiles` | Manufacturer profiles |
| `crates/tronic-prices` | Prices and availability for the bill of materials |
| `crates/tronic-step` | STEP export of the board |
| `crates/tronic-stepread` | STEP reader for 3D models |
| `crates/tronic-sim` | Own simulation engine |
| `crates/tronic-3d` | 3D scene, model import, mechanical checks |
| `crates/tronic-storage` | Storage providers, sync, backup |
| `services/cloud` | Cloud service: accounts, storage, events |
| `crates/tronic-ai` | AI providers, consent, change proposals, rule analysis |
| `crates/tronic-kicad` | Import of KiCad libraries, schematics and boards |
| `crates/tronic-easyeda` | Import of EasyEDA Standard files |
| `crates/tronic-update` | Signed updates |
| `crates/tronic-extensions` | Extensions |
| `apps/desktop/src-tauri` | Thin Tauri command layer |
| `apps/desktop/src` | React interface and translations |
| `apps/desktop/e2e` | End-to-end tests against the real app |
| `scripts` | License, SBOM and quality reports |

## Documentation

Mostly in German: [ROADMAP](ROADMAP.md) · [ARCHITECTURE](ARCHITECTURE.md) · [TESTPLAN](TESTPLAN.md) · [SECURITY](SECURITY.md) · [IP_COMPLIANCE](IP_COMPLIANCE.md) · [COPYRIGHT](COPYRIGHT.md) · [TRADEMARKS](TRADEMARKS.md) · [CONTRIBUTING](CONTRIBUTING.md) · [Risks](docs/RISKS.md) · [Development report](reports/DEVELOPMENT_REPORT.md) · [Quality report](reports/QUALITY_REPORT.md) · [Measurements](reports/PERFORMANCE.md) · [Library provenance](docs/LIBRARY_PROVENANCE.md)

## License

[Apache-2.0](LICENSE), see also [NOTICE](NOTICE) and the [limitation of liability](DISCLAIMER.md). Third-party components are under their own licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
