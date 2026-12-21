# Veröffentlichung 0.4.0: Vorbereitung

Stand 21.12.2026. **Veröffentlicht am 21.12.2026** (https://github.com/Tronic3D/TronicCAD/releases/tag/v0.4.0), Update-Datei Folge 4, gültig bis 19.06.2027. Das Update von 0.3.0 wurde unter Windows mit den veröffentlichten Dateien geprüft. Ablauf und Regeln: [RELEASE.md](../../RELEASE.md).

| Datei | Zweck |
|---|---|
| [highlights.md](highlights.md) | Neuerungen für die Release-Seite (englisch) |
| [known.md](known.md) | Bekannte Einschränkungen für die Release-Seite (englisch) |
| [notes.json](notes.json) | Änderungsprotokoll im Update-Manifest, vier Sprachen |

## Vor der Freigabe

- [ ] Prüflauf mit dem Setup 0.4.0
- [x] Volle CI mit Windows, Linux und macOS auf `b007ccc` (21.12.2026, Lauf 50794833979): grün; Team-Test, Cloud-Dienst, S3 und WebDAV liefen nicht
- [x] Fertigungsdaten des Uno-Beispiels und einer Testplatine mit schrägen Langlöchern mit dem fremden Gerber-Parser verglichen: beide Leser stimmen überein (21.12.2026)
- [x] `node scripts/quality.mjs` samt `cargo audit` und `cargo deny check` (21.12.2026: 65 von 65, mit fremdem Gerber-Parser und FreeCAD; Team- und Installer-Test liefen nicht, siehe Bericht)
- [x] Setup aus `b007ccc` gebaut, 14 Bedientests mit 225 Schritten bestanden; SHA-256 Setup `616d2533e17010acfca2f3323267cc89f8dc50ab3f45727d39c279bfff5e0f8d`, Programmdatei `312f0d62bb482a14eb2816844621fda0e265c210b1dc2d394b9db3a4a96763ee`
- [ ] Ankündigung in `README.md` und `README.de.md` von 0.3.0 auf 0.4.0 stellen (erst zusammen mit der Veröffentlichung, sonst zeigen die Links ins Leere)

## Freigabe

1. Stand nach `Tronic3D/TronicCAD` bringen und mit `v0.4.0` markieren.
2. Workflow „Release packages“ dort starten (macOS, Linux).
3. Aus demselben Bau: `TronicCAD-Setup-0.4.0.exe` und `target/release/troniccad.exe` als `TronicCAD-0.4.0-windows-x64.exe`.
4. Release-Seite füllen:

   ```bash
   node scripts/release_notes.mjs --version 0.4.0 --highlights docs/releases/0.4.0/highlights.md --known docs/releases/0.4.0/known.md --out release-0.4.0.md <Setup> <Programmdatei> <dmg> <deb>
   ```

5. Manifest signieren, auf dem Rechner mit dem Schlüssel. **Die Programmdatei nennen, nie das Setup:**

   ```bash
   tronic-release sign --key <datei außerhalb des repos> --channel stable --version 0.4.0 --kind feature --previous <stable.json von 0.3.0, Folge 3> --valid-days 180 --notes docs/releases/0.4.0/notes.json --artifact windows-x86_64=TronicCAD-0.4.0-windows-x64.exe=https://github.com/Tronic3D/TronicCAD/releases/download/v0.4.0/TronicCAD-0.4.0-windows-x64.exe --out stable.json
   ```

6. Erst alle Dateien hochladen, dann das Release freigeben. Danach Update von 0.3.0 unter Windows prüfen und `gh workflow run update-live.yml -f latest=0.4.0` starten.
7. Download- und Blogeintrag auf troniccad.de.

Wer aus dem Programm heraus von 0.3.0 aktualisiert, bekommt nur die Programmdatei; die Bibliothek bietet 0.4.0 danach selbst zum Laden an. Der Schlüssel im Setup und die Bibliotheksfassung 1 sind schon in Betrieb.
