# TronicCAD

Elektronik-CAD für Schaltplan und Leiterplatte. Rust-Kern, Tauri-Desktop-App, React-Oberfläche.

## 🎉 TronicCAD 0.2.0 ist da

**Die erste Fassung für Windows, macOS und Linux** – mit Symboleditor, Footprinteditor, Footprint-Zuweisung in drei Spalten, einer Startseite mit den fünf neuesten Projekten und Updates über GitHub. Projekte älterer Versionen werden beim Öffnen angepasst; die alte Datei bleibt als `.bak` daneben.

| | |
|---|---|
| **Herunterladen** | [GitHub-Release 0.2.0](https://github.com/Tronic3D/TronicCAD/releases/tag/v0.2.0) · [troniccad.de/de/download](https://troniccad.de/de/download) |
| **Dateien** | Windows-Setup (`.exe`), macOS universell für Apple Silicon und Intel (`.dmg`), Debian/Ubuntu (`.deb`) |
| **Ankündigung** | [Blogbeitrag auf troniccad.de](https://troniccad.de/de/blog/troniccad-0-2-0) |
| **Unterstützen** | [Ko-fi](https://ko-fi.com/H4Q12B1F4G) |

*English:* TronicCAD 0.2.0 is out – the first release for Windows, macOS and Linux. Downloads, screenshots and details are on the [release page](https://github.com/Tronic3D/TronicCAD/releases/tag/v0.2.0).

**TronicCAD ist Open Source und bleibt es.** Freie Software unter der [Apache-Lizenz 2.0](LICENSE): alle Funktionen für alle, ohne Aktivierung, ohne Konto, ohne Telemetrie.

> **Noch nicht signiert:** Windows und macOS warnen beim ersten Start. Vollständig geprüft unter Windows 11; die Pakete für macOS und Linux sind gebaut, aber noch nicht auf echten Rechnern getestet. **Die Fertigungsdaten hat noch kein Fertiger geprüft.** Stand je Kriterium: [docs/RELEASE_READINESS.md](docs/RELEASE_READINESS.md), bekannte Einschränkungen: [reports/KNOWN_ISSUES.md](reports/KNOWN_ISSUES.md).

## Was heute funktioniert

- Projekte anlegen, speichern, speichern unter, öffnen und schließen (`.tronic`, Format in [docs/specs/project-file-format.md](docs/specs/project-file-format.md))
- Atomares Speichern, Sicherungskopie der vorherigen Fassung, Prüfsumme beim Öffnen
- Erkennung externer Dateiänderungen statt stillem Überschreiben
- Schutz ungespeicherter Änderungen beim Schließen
- Automatische Sicherung alle 30 Sekunden, Wiederherstellung nach einem Absturz
- Startseite mit den fünf neuesten Projekten aus „Zuletzt geöffnet“ und dem Projektordner; ältere Projekte werden beim Öffnen angepasst und gespeichert, die alte Datei bleibt als `.bak`
- Sprachen de-DE, en-US, zh-CN und fr-FR, jederzeit umschaltbar und dauerhaft gespeichert
- Schaltplan: Bauteile, Leitungen, Busse, Netzlabel, mehrere Seiten, hierarchische Blöcke, Rückgängig, Kopieren, Spiegeln, Drehen, Referenznummerierung
- Eigene Bauteilbibliothek mit 18 Kategorien, Symboleditor, Footprinteditor und Footprint-Zuweisung, eigene Bibliotheksordner mit einer Datei je Bauteil ([Spezifikation](docs/specs/libraries.md)), KiCad-Bibliotheken als Quelle
- ERC mit Markierung in der Grafik, Netzliste mit Export
- Leiterplatte: 1 bis 8 Lagen, Abgleich mit dem Schaltplan, Platzieren, Leiterbahnen, Vias, Kupferflächen, Luftlinien, Längenanzeige
- Autorouter mit Vorschau und Rückgängig, dessen Ergebnisse den DRC bestehen
- DRC mit Markierung in der Grafik
- Fertigungsdaten: Gerber, Excellon, Stückliste, Bestückungsliste
- Simulation: Arbeitspunkt, DC-Durchlauf, AC und Transient mit eigener Engine, Diagramme, CSV, SPICE-Netzliste zur Kontrolle. Vereinfachte Modelle, ICs ohne Modell werden gemeldet ([Grenzen](docs/specs/simulation.md))
- KI-Assistent: Regelanalyse ohne Modell und Netz, eigener lokaler Server oder Cloud-Anbieter nach Wahl, Zustimmung vor jedem Versand, Schlüssel im Schlüsselspeicher des Betriebssystems, Änderungen nur mit Vorschau und Freigabe. **Kein Modell enthalten, mit einem echten Modell noch nicht geprüft** ([Grenzen](docs/specs/ai.md))
- Synchronisierung und Sicherung: Ordner oder NAS, WebDAV, S3 und eigener Clouddienst, Versionen, Vergleich, Wiederherstellung, Konflikte ohne stillen Datenverlust, offline nutzbar. **Ein laufender TronicCAD-Clouddienst existiert nicht** ([Grenzen](docs/specs/cloud.md))
- Installer für Windows, ohne Administratorrechte und vollständig deinstallierbar. Disk-Image für macOS (universell), Debian-Paket für Linux. Alle nicht signiert. Handbuch in vier Sprachen in der Anwendung.
- Updates: signiertes Verfahren mit Kanälen, das manipulierte und ältere Updates ablehnt, Sicherung vor größeren Schritten und automatische Rücknahme, wenn eine neue Fassung nicht startet. Die Updates kommen über GitHub Releases. **Installation aus dem Programm nur unter Windows;** unter macOS und Linux öffnet „Nach Updates suchen“ die Release-Seite.
- Erweiterungen: eigene Werkzeuge in jeder Sprache ([Anleitung](docs/EXTENSIONS.md)), nur nach Zustimmung und nur in der geprüften Fassung.
- Fremdkomponenten: Alle verwendeten Programme und Quelltexte mit ihren Lizenzen stehen in der Anwendung unter Hilfe.
- Teamarbeit: Teams mit fünf Rollen, Einladungen, Bereiche und Sperren, die der Server am Inhalt prüft, automatisches Zusammenführen getrennter Bereiche, Kommentare, Audit-Protokoll, Teamserver zum Selbstbetrieb ([Grenzen](docs/specs/team.md), [Anleitung](docs/SELF_HOSTING.md))
- 3D-Ansicht: Platte mit Kupfer und Bauteilen, Import von STEP, STL, OBJ und WRL, Kollisions-, Abstands- und Höhenprüfung, Export der Platine als STEP. STEP-Modelle ohne Farben ([Grenzen](docs/specs/view3d.md))

Vollständig geprüft nur unter Windows 11. Unter Ubuntu 26.04 in WSL laufen alle Rust- und Oberflächentests, und die Anwendung installiert und startet (`scripts/verify_linux.py`). In der CI bedient `e2e/linux.mjs` einen Teil der Oberfläche unter Linux. Unter macOS liefen nur die Rust-Tests.

## Entwicklung

Voraussetzungen: Rust (stable), Node.js LTS, unter Windows MSVC-Build-Tools und WebView2, unter Linux die [Tauri-Systembibliotheken](.github/workflows/ci.yml).

```bash
cd apps/desktop && npm ci
```

```bash
cd apps/desktop && npx tauri dev
```

Alle Prüfungen ausführen und `reports/QUALITY_REPORT.md` neu erzeugen:

```bash
node scripts/quality.mjs
```

## Struktur

| Pfad | Inhalt |
|---|---|
| `crates/tronic-core` | Domänenmodell, ohne I/O und UI |
| `crates/tronic-project` | Dateiformat, atomares Speichern, Sitzung, automatische Sicherung, Archiv, Bibliotheksordner |
| `crates/tronic-appdata` | Einstellungen und Projektliste in SQLite |
| `crates/tronic-schematic` | Schaltplan-Modell, Befehle, Verbindungen, Netzliste |
| `crates/tronic-library` | Eingebaute Bauteilbibliothek, Bibliotheksdatei |
| `crates/tronic-erc` | Elektrische Regelprüfung |
| `crates/tronic-pcb` | Platinenmodell, Befehle, Kupferanalyse, Flächen |
| `crates/tronic-drc` | Designregelprüfung |
| `crates/tronic-router` | Autorouter |
| `crates/tronic-fab` | Gerber, Excellon, Listen |
| `crates/tronic-gerber` | Eigener Leser für Gerber und Excellon, Vergleich mit der Platine |
| `crates/tronic-readiness` | Prüfliste „bestellbereit“ |
| `crates/tronic-profiles` | Fertigerprofile |
| `crates/tronic-prices` | Preise und Verfügbarkeit der Stückliste |
| `crates/tronic-step` | STEP-Export der Platine |
| `crates/tronic-stepread` | STEP-Leser für 3D-Modelle |
| `crates/tronic-sim` | Eigene Simulations-Engine |
| `crates/tronic-3d` | 3D-Szene, Modellimport, mechanische Prüfung |
| `crates/tronic-storage` | Speicheranbieter, Synchronisierung, Sicherung |
| `services/cloud` | Clouddienst: Konten, Speicher, Ereignisse |
| `crates/tronic-ai` | KI-Anbieter, Zustimmung, Änderungsvorschläge, Regelanalyse |
| `crates/tronic-kicad` | Import von KiCad-Bibliotheken, -Schaltplänen und -Leiterplatten |
| `crates/tronic-easyeda` | Import von EasyEDA-Standard-Dateien |
| `crates/tronic-update` | Signierte Updates |
| `crates/tronic-extensions` | Erweiterungen |
| `apps/desktop/src-tauri` | Dünne Tauri-Befehlsschicht |
| `apps/desktop/src` | React-Oberfläche und Übersetzungen |
| `apps/desktop/e2e` | End-to-End-Test gegen die echte Anwendung |
| `scripts` | Lizenz-, SBOM- und Qualitätsberichte |

## Dokumentation

[ROADMAP](ROADMAP.md) · [ARCHITECTURE](ARCHITECTURE.md) · [TESTPLAN](TESTPLAN.md) · [SECURITY](SECURITY.md) · [IP_COMPLIANCE](IP_COMPLIANCE.md) · [COPYRIGHT](COPYRIGHT.md) · [TRADEMARKS](TRADEMARKS.md) · [CONTRIBUTING](CONTRIBUTING.md) · [Risiken](docs/RISKS.md) · [Entwicklungsbericht](reports/DEVELOPMENT_REPORT.md) · [Qualitätsbericht](reports/QUALITY_REPORT.md) · [Messwerte](reports/PERFORMANCE.md) · [Bibliotheksherkunft](docs/LIBRARY_PROVENANCE.md)

## Lizenz

[Apache-2.0](LICENSE), siehe auch [NOTICE](NOTICE) und die [Haftungsbeschränkung](DISCLAIMER.md). Fremdkomponenten stehen unter ihren eigenen Lizenzen: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
