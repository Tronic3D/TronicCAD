# ADR 0002: 3D-Darstellung und eigener Simulator

Stand 04.11.2026. Status: entschieden für Phase 4.

## 3D-Darstellung mit WebGL2 statt wgpu

**Vorgabe:** Der Auftrag nennt wgpu als Grafikbasis. ADR 0001 hat das für Schaltplan und Leiterplatte begründet abgelöst und die 3D-Entscheidung auf Phase 4 verschoben.

**Entscheidung:** Ein eigener WebGL2-Renderer in `apps/desktop/src/view3d`. Die Geometrie entsteht in Rust (`tronic-3d`), die Oberfläche zeichnet sie nur.

**Begründung:**

- WebGL2 ist in WebView2, WebKitGTK und WKWebView vorhanden. WebGPU ist in den WebKit-Varianten nicht zuverlässig verfügbar, und Tauri-Fenster mit eigenem wgpu-Oberflächenzugriff bräuchten ein zweites Fenstersystem neben der React-Oberfläche.
- Keine neue Abhängigkeit, also keine neue Lizenzfrage.
- Gemessen reicht es: 600 000 Dreiecke mit etwa 60 Bildern je Sekunde auf dem Entwicklungsrechner ([PERFORMANCE](../../reports/PERFORMANCE.md)). Das gilt nur für diesen Rechner. Auf macOS und Linux ist es nicht geprüft.

**Folgen:** Ohne WebGL2 zeigt die Anwendung eine Meldung statt der Ansicht, die mechanische Prüfung arbeitet weiter, weil sie im Backend läuft. Der Verlust des Grafikkontexts wird behandelt und per Test ausgelöst.

## Eigener Simulator statt ngspice

**Vorgabe:** Der Auftrag verlangt eine rechtlich geprüfte Simulations-Engine, die Roadmap nannte ngspice und eine Lizenzfreigabe als Abnahme.

**Entscheidung:** Eine eigene Engine in Rust (`tronic-sim`). ngspice wird weder ausgeliefert noch gebunden. Es dient nur auf Entwicklerrechnern als unabhängige Gegenprobe (`scripts/verify_sim.py`).

**Begründung:**

- Eine ngspice-Freigabe hängt am Build, an einzelnen Gerätemodellen und an einer juristischen Prüfung, die wir nicht selbst leisten können (IP_COMPLIANCE.md). Eigener Code hat diese Abhängigkeit nicht.
- Für den geforderten Umfang (Arbeitspunkt, DC, AC, Transient) ist die Mathematik überschaubar: modifizierte Knotenanalyse, Newton-Verfahren, Trapezregel.
- Nachvollziehbarkeit: Die Anwendung zeigt zu jedem Lauf die verwendeten Modelle und die gleichwertige SPICE-Netzliste. Jeder kann das Ergebnis mit einem anderen Simulator nachrechnen.

**Preis:** Der Funktionsumfang bleibt deutlich hinter ngspice zurück. Es fehlen Sperrschichtkapazitäten, BSIM-Modelle, Herstellermodelle und `.subckt`. Die Grenzen stehen in [docs/specs/simulation.md](../specs/simulation.md). Wenn diese Tiefe gebraucht wird, ist die Frage neu zu stellen, ngspice dann als separater Prozess und nach juristischer Prüfung.

## STEP ist nicht umgesetzt (Lesen)

STEP zuverlässig zu lesen braucht einen CAD-Kern. Der einzige ernsthafte freie Kandidat, Open CASCADE, ist nicht freigegeben (LGPL-2.1 mit Ausnahme, IP_COMPLIANCE.md). Der Auftrag fordert STEP nur „soweit technisch und lizenzrechtlich möglich“. Die Anwendung lehnt STEP-Dateien daher mit einer klaren Begründung ab und empfiehlt den Export als STL oder WRL.

**Nachtrag 20.11.2026, Schreiben:** Die Platine als STEP zu schreiben braucht keinen CAD-Kern. Das ist umgesetzt (`tronic-step`, N6 Stufe 1).

**Nachtrag 20.11.2026, Bewertung von truck-stepio fürs Lesen (N6 Stufe 2).** Gemessen wurde `truck-stepio` 0.3.0 mit `truck-meshalgo` 0.4.0. Die Stichprobe umfasst 622 Modelle der KiCad-10-Bibliothek, zufällig und anteilig aus allen 105 Ordnern gezogen (Startwert 42). Die Referenz für die Maße ist Open CASCADE in FreeCAD 1.1.4 mit enger Hüllbox.

| Messgröße | Ergebnis |
|---|---|
| Ohne Fehler in Dreiecke umgesetzt | 610 von 622 (98,1 %); 12 brauchten länger als 60 s |
| Hüllbox auf 0,01 mm gleich | 533 von 610 |
| Gleich bis auf den Sehnenfehler der Dreiecke (0,1 % der Teilegröße) | weitere 54, zusammen 587 von 610 (96,2 %) |
| Deutlich falsch | 23 von 610 (3,8 %); bis 9 mm, etwa Hirose-FFC-Stecker, Tantal-Elkos, axiale Spulen |
| Zeit je Modell | Median 53 ms, 95 % unter 318 ms |
| Lizenzen | `truck-*` Apache-2.0; 125 Crates im Baum, alle in der erlaubten Liste von `deny.toml` |
| Was fehlt | Farben werden nicht gelesen, die Längeneinheit der Datei auch nicht (KiCad-Modelle sind in mm) |

Insgesamt sind 587 der 622 Modelle (94,4 %) fehlerfrei und maßhaltig. **Einschätzung:** Für die 3D-Ansicht und die Kollisionsprüfung brauchbar, wenn TronicCAD vier Dinge selbst übernimmt:

- eine Zeitgrenze mit dem angenäherten Körper als Ersatz,
- eine Plausibilitätsprüfung der Hüllbox gegen den Footprint,
- die Einheit aus der Datei,
- den Hinweis, dass Farben fehlen.

**Nachtrag 15.12.2026:** Farben werden inzwischen gelesen, aus dem Text der Datei neben truck-stepio (`crates/tronic-stepread/src/colors.rs`), siehe [bibliothek-plan.md](../specs/bibliothek-plan.md), Etappe B1.

Nicht erkennbar bleiben die rund 4 % falscher Modelle, die innerhalb des Footprints bleiben. **Entscheidung 20.11.2026:** Der Projektinhaber hat truck-stepio freigegeben. Umgesetzt in `crates/tronic-stepread`: Zeitgrenze 30 s, die Einheit wird aus der Datei gelesen, und Panics werden abgefangen. Eine Warnung erscheint, wenn ein Modell mehr als 2 mm und mehr als die halbe Footprint-Größe übersteht. Die VTK-Ausgabe von truck-meshalgo ist abgeschaltet, damit entfallen `vtkio` und zwei veraltete Pakete. Im Baum bleiben 107 Pakete. Messprogramm und Rohdaten lagen nur im Arbeitsverzeichnis und sind nicht im Repository.
