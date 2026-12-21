# Veröffentlichung und Schlüsselverwaltung

Stand 10.12.2026. **Erste Veröffentlichung: 0.2.0 auf GitHub.** Dieser Ablauf ist einzeln erprobt, aber nie als Ganzes gegen einen echten Server gelaufen. Die Sätze mit „erprobt“ nennen, was tatsächlich lief.

## Schlüssel

| Schlüssel | Zweck | Liegt | Öffentlicher Teil |
|---|---|---|---|
| Release-Schlüssel | Signiert Update-Manifeste | Offline, nie auf einem Server | `TRONICCAD_UPDATE_PUBLIC_KEYS` beim Bauen |
| Nächster Release-Schlüssel | Vorbereiteter Wechsel | Getrennt vom ersten | Ebenfalls beim Bauen eingetragen |
| Windows-Codesignatur | Phase 10 | Noch keiner | – |

**Regeln:**

- Private Schlüssel gehören nie ins Repository. `tronic-release` verweigert Schlüssel innerhalb eines Git-Repositories, `scripts/secrets_check.mjs` sucht in der Qualitätsprüfung nach Schlüsseln.
- Der Release-Schlüssel berührt keinen mit dem Internet verbundenen Rechner. Das ist Vorgabe, keine Technik: **Das Werkzeug liest einen Schlüssel aus einer Datei und unterstützt noch keinen Hardware-Schlüssel.** Bis dahin liegt die Datei auf einem verschlüsselten Datenträger, getrennt von einer ebenfalls verschlüsselten Sicherung an einem zweiten Ort.
- Wer Zugriff hat, ist namentlich festzuhalten. Das ist vor dem ersten Release zu entscheiden.

**Geht der Schlüssel verloren:** Mit dem vorbereiteten nächsten Schlüssel weiter signieren. Sind beide weg, können bestehende Installationen keine Updates mehr annehmen. Kunden müssen dann von Hand neu installieren.

**Wird der Schlüssel bekannt:** Das ist der schwerste Fall, denn ein Angreifer kann dann Schadprogramme signieren.

1. Sofort mit dem nächsten Schlüssel ein Sicherheitsupdate signieren, das den bekannten Schlüssel nicht mehr enthält.
2. Weil beide Schlüssel gelten, kann der Angreifer bis dahin ebenfalls signieren. Kunden müssen über alle Wege gewarnt werden.
3. Meldepflichten prüfen (CRA Artikel 14).
4. Neuen „nächsten“ Schlüssel erzeugen.

Eine Sperrliste für Schlüssel gibt es nicht.

**Geplanter Wechsel:** Jede Fassung enthält zwei Schlüssel. Eine Fassung, die beide kennt, wird veröffentlicht. Sobald sie ausreichend verbreitet ist, wird mit dem zweiten signiert, und die nächste Fassung trägt einen neuen zweiten Schlüssel. Fassungen, die den neuen Schlüssel nicht kennen, bekommen keine Updates mehr.

## Ablauf

1. **Stand festlegen:** Version mit `node scripts/set_version.mjs 1.2.0` setzen. Das ändert `Cargo.toml`, `tauri.conf.json`, `package.json` und `package-lock.json` zusammen; `node scripts/check_versions.mjs` prüft das, auch in der CI. Weichen sie ab, meldet das Programm eine andere Version, als Windows anzeigt, und ein Update vergleicht falsch. Dann auf einem sauberen Stand mit Git-Tag festhalten.
2. **Prüfen:** `node scripts/quality.mjs` muss grün sein, mit allen Testwerkzeugen. Die CI muss auf allen drei Systemen grün sein: den Workflow „CI“ von Hand mit der Option `macos` starten (`gh workflow run ci.yml -f macos=true --ref <Zweig>`). Nur hier läuft macOS.
3. **Bauen:** Auf einem sauberen Rechner, mit `--locked` und den Umgebungsvariablen für Schlüssel und Adressen. Die Werkzeugversion legt `rust-toolchain.toml` fest.

   ```bash
   TRONICCAD_UPDATE_URL=https://... TRONICCAD_LIBRARY_URL=https://github.com/Tronic3D/TronicCAD-Bibliothek/releases/latest/download TRONICCAD_UPDATE_PUBLIC_KEYS=<aktuell>,<nächster> node scripts/release_build.mjs
   ```

   Pakete entstehen zusätzlich mit `TRONICCAD_RELEASE_BUNDLES=nsis` oder `deb`. **AppImage nicht ausliefern,** solange die LGPL-Pflichten für das enthaltene WebKitGTK nicht geklärt sind. Danach signieren: `signtool` unter Windows, Paketsignatur unter Linux, Notarisierung unter macOS. **Dafür fehlen noch die Zertifikate, und keiner dieser Schritte ist erprobt.** Wird die Programmdatei signiert, ist das vor dem Hash im Manifest zu tun.

   **Setup für Tests und Download:** `node scripts/setup.mjs --library <Ordner der Basisbibliothek>` (oder `TRONICCAD_BASE_LIBRARY_SRC`; ohne Bibliothek nur ausdrücklich mit `--without-library`, siehe [Basisbibliothek](specs/basisbibliothek.md)) baut mit `TRONICCAD_RELEASE_BUNDLES=nsis` und legt das Setup als `dist-setup/TronicCAD-Setup-<Version>.exe` ab (`--no-build` nimmt den vorhandenen Bau, `--out <ordner>` ein anderes Ziel). Das Skript bricht ab, wenn `target/release/troniccad.exe` als Konsolenprogramm gebaut ist: ein Debug-Bau öffnet neben TronicCAD ein Konsolenfenster und darf nie weitergegeben werden. Es gibt Pfad, Größe und SHA-256 aus und veröffentlicht nichts. Programm- und Setup-Symbol entstehen aus `src-tauri/icons/source.svg` (dem Logo von troniccad.de) mit `npx tauri icon src-tauri/icons/source.svg -o src-tauri/icons`.

4. **Kontrollieren:** `node scripts/check_release_binary.mjs <programm>` stellt sicher, dass keine Testschalter und alle Schlüssel enthalten sind. Erprobt.
5. **Stückliste:** `node scripts/licenses.mjs --check` erzeugt die Stückliste, auch als `sbom.cdx.json`. Ungeklärte Lizenzen blockieren die Veröffentlichung.
6. **Signieren,** auf dem Rechner mit dem Schlüssel. Erprobt im End-to-End-Test.

   ```bash
   tronic-release sign --key <datei außerhalb des repos> --channel stable --version 1.2.0 --kind feature --previous <letztes manifest> --valid-days 90 --notes notes.json --artifact windows-x86_64=troniccad.exe=https://.../troniccad.exe --out stable.json
   ```

   Das Änderungsprotokoll muss alle vier Sprachen enthalten. `--previous` ist Pflicht, damit die Nummer nicht versehentlich neu beginnt.
7. **Veröffentlichen:** Erst die Programmdatei, dann das Manifest. Der Server muss https sprechen und ohne Weiterleitung antworten.
8. **Beobachten:** Auf einem Testrechner installieren. Fehlerberichte beobachten. Danach `gh workflow run update-live.yml -f latest=<version>` starten: Der Workflow „Update live“ liest unter Linux und macOS das veröffentlichte Manifest mit den echten Schlüsseln; unter Linux startet er zusätzlich das Programm als ältere Version und wartet, bis der Knopf oben rechts die neue Version nennt. Unter Windows deckt das der eigene Update-Test ab (Fassung installieren, Update aus dem Programm).

**Manifest erneuern:** Manifeste laufen ab, damit niemand Updates zurückhalten kann. Spätestens vor Ablauf ist also neu zu signieren, auch ohne neue Version, sonst melden alle Installationen `update.expired`. Das ist eine dauerhafte Betriebsaufgabe.

**Zurückziehen:** Eine fehlerhafte Fassung lässt sich nicht zurückrollen, weil ältere Versionen abgelehnt werden. Es braucht eine neue, höhere Version.

## Verteilung über GitHub

Beschlossen am 10.12.2026: **Download und Updates laufen über GitHub Releases in `Tronic3D/TronicCAD`.** troniccad.de verlinkt nur noch auf `https://github.com/Tronic3D/TronicCAD/releases/latest`. Das Manifest wird offline signiert; GitHub legt es nur ab.

| Was | Wo | Hinweis |
|---|---|---|
| Update-Adresse beim Bauen | `TRONICCAD_UPDATE_URL=https://github.com/Tronic3D/TronicCAD/releases/latest/download` | Das Programm lädt `<adresse>/stable.json` aus dem neuesten Release und folgt der Weiterleitung von GitHub (nur https, nur GitHub-Server) |
| Bibliotheks-Adresse beim Bauen | `TRONICCAD_LIBRARY_URL=https://github.com/Tronic3D/TronicCAD-Bibliothek/releases/latest/download` | Das Programm lädt `<adresse>/library.json` aus dem neuesten Release von `Tronic3D/TronicCAD-Bibliothek`; Ablauf unten unter „Neue Fassung der Bibliothek“ |
| Öffentliche Schlüssel | `TRONICCAD_UPDATE_PUBLIC_KEYS=309de6ef727a17d6b3547a59ef848714e18349a942a2b0f13c1fe994a101c0b3,cda1314f16c48270fde5f7231107b30a6e274cf95aba2dc75dbb919470c3d08d` | Angelegt am 10.12.2026 mit `tronic-release generate-key`; die geheimen Teile liegen außerhalb des Repositorys beim Rechteinhaber |
| Manifest | Datei `stable.json` als Anhang des Releases | Im Manifest steht **die Programmdatei, nie das Setup**: `target/release/troniccad.exe` aus demselben Bau wie das Setup, als Anhang `TronicCAD-<version>-windows-x64.exe`, Adresse `https://github.com/Tronic3D/TronicCAD/releases/download/v<version>/TronicCAD-<version>-windows-x64.exe`. Der Updater legt die Datei an die Stelle des laufenden Programms und startet sie; ein Setup dort zerstört die Installation (so geschehen beim ersten Manifest von 0.3.0, siehe [KNOWN_ISSUES](../reports/KNOWN_ISSUES.md)). `tronic-release sign` verweigert deshalb jede Datei, die ein Installer ist |
| Windows | `node scripts/setup.mjs --library <Ordner> --library-index <letztes library-n.index.gz>` mit den drei Umgebungsvariablen | `TronicCAD-Setup-<version>.exe` |
| macOS, Linux | Workflow „Release packages“ von Hand starten (`gh workflow run release-packages.yml`), mit Update-Adresse und öffentlichen Schlüsseln gebaut (seit 13.12.2026) | universelle `.dmg` (unsigniert), `.deb` für Ubuntu 22.04 und neuer. AppImage weiter nicht, siehe oben |
| Release-Seite | `node scripts/release_notes.mjs` aus [.github/RELEASE_TEMPLATE.md](../.github/RELEASE_TEMPLATE.md), englisch | Veröffentlichen nur nach Freigabe |

Alle drei Systeme suchen nach Updates (seit 13.12.2026), 30 Sekunden nach dem Start und dann alle 24 Stunden, abschaltbar in den Einstellungen. **Installieren kann nur Windows:** Das Manifest enthält nur die Windows-Programmdatei. Unter macOS und Linux prüft das Programm die Signatur genauso, meldet die neue Version im Knopf oben rechts und öffnet mit ihm die Release-Seite; installiert wird von Hand über die alte Fassung. Ohne neue Version zeigt der Knopf `v<version>` und öffnet ebenfalls die Release-Seite.

## Neue Fassung der Bibliothek

Unabhängig vom Programm, Aufbau in [library-download.md](specs/library-download.md). Repository: `Tronic3D/TronicCAD-Bibliothek` (öffentlich, angelegt am 20.12.2026). Fassung 1 (Basisbibliothek 9.0.9) ist dort seit dem 20.12.2026 veröffentlicht; ihr Verzeichnis `library-1.index.gz` liegt beim Rechteinhaber in `dist-setup/bibliothek-v1`. Jede weitere Veröffentlichung braucht eine eigene Freigabe.

0. **Angenommene Bauteile übernehmen** (falls es welche gibt), einmalig in den Quellordner der Bibliothek:

   ```bash
   cargo run -p tronic-share --bin tronic-accept -- --library <Ordner> --date 2026-12-20 <einreichung.json> ...
   ```

   Übernommen wird nur, was im Designer entstanden ist, unter CC BY-SA 4.0 steht und keinen Namen der Bibliothek doppelt belegt; sonst nennt das Werkzeug den Grund und schreibt nichts. Die Kontakt-E-Mail der Einreichung wird nirgends gespeichert. Die Nennungen stehen danach in `LIZENZEN/EINREICHUNGEN.md` der Bibliothek. Die Einreichungen selbst gehören nicht in die Bibliothek. Vor der ersten Übernahme die offene Lizenzfrage in `IP_COMPLIANCE.md` klären.
1. **Packen,** ohne Schlüssel. `--previous` nennt das Verzeichnis der letzten Fassung, nur bei der ersten `none`; sonst müssten alle alles neu laden:

   ```bash
   node scripts/library_release.mjs --library <Ordner> --version 2 --previous library-1.index.gz --url https://github.com/Tronic3D/TronicCAD-Bibliothek/releases/download/v2 --out <leerer Ordner>
   ```

   Die Modelle packt das Skript in `target/base-library`. Dieser Ordner sollte zwischen zwei Fassungen erhalten bleiben: Packt eine andere Node-Version sie neu, können sich die gepackten Dateien unterscheiden, und sie gelten dann als geändert.
2. **Signieren,** auf dem Rechner mit dem Schlüssel. Neuerungen in allen vier Sprachen, `--min-app` ist das älteste TronicCAD, das die Dateien liest:

   ```bash
   tronic-release sign-library --key <datei außerhalb des repos> --index library-2.index.gz --url https://github.com/Tronic3D/TronicCAD-Bibliothek/releases/download/v2 --name "Basisbibliothek 9.0.9" --min-app 0.4.0 --previous <letztes library.json> --notes notes.json --out library.json
   tronic-release verify-library library.json <öffentlicher Schlüssel>
   ```
3. **Veröffentlichen:** ein Release `v2` mit allen `library-2-*.pack`, `library-2.index.gz` und `library.json`. Erst wenn alle Dateien hochgeladen sind, das Release freigeben. **Ältere Releases nie löschen:** Ihre Pakete werden weiter gebraucht.
4. **Verzeichnis aufheben** (`library-2.index.gz`): für die nächste Fassung und für das Setup (`setup.mjs --library-index`).

Damit das Programm sucht, muss es mit `TRONICCAD_LIBRARY_URL=https://github.com/Tronic3D/TronicCAD-Bibliothek/releases/latest/download` gebaut sein. Im Workflow „Release packages“ steht sie seit dem 20.12.2026; das Windows-Setup bekommt sie wie die Update-Adresse beim Bauen.

## Beta

`node scripts/build_beta.mjs --label "Beta 1" --support <kontakt>` baut das Paket auf einem sauberen Stand nach `dist-beta/`. Der Workflow „Beta package“ baut von Hand Windows und Debian, sobald er auf dem Standardzweig liegt. Veröffentlicht wird dabei nichts. `node apps/desktop/e2e/beta.mjs dist-beta/beta-1` prüft das Windows-Paket wie bei einer Testperson. Unter Windows liegt das Setup zusätzlich als `…-update-setup.exe` bei: dieselben Bytes unter einem Namen für alle, die schon eine Beta haben. `node apps/desktop/e2e/beta_upgrade.mjs dist-beta/beta-8 dist-beta/beta-9` installiert die alte Beta, legt eine Einstellung und ein Projekt an, installiert die neue darüber und prüft Version, Einstellungen und Projekt, und dass nach der Deinstallation nichts übrig bleibt. Erprobt von Beta 8 auf Beta 9.

## Reproduzierbarkeit

Festgelegt sind Abhängigkeiten über `Cargo.lock` und `package-lock.json` sowie die Rust-Version in `rust-toolchain.toml`. `scripts/release_build.mjs` hält Pfade und Linkzeiten aus dem Programm heraus. Das Ergebnis der Messung steht in [reports/PERFORMANCE.md](../reports/PERFORMANCE.md). **Geprüft ist das nur auf einem Rechner.** Andere Rechner, Node- und Visual-Studio-Versionen sowie macOS und Linux sind nicht geprüft, und die Versionen von Node und Visual Studio sind nicht festgelegt.
