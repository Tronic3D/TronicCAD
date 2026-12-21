# Spezifikation: Automatisches Routing

Umsetzung: `crates/tronic-router`, Oberfläche in `apps/desktop/src/pcb`. Status: **implementiert und getestet, nur unter Windows.** Messwerte in [reports/PERFORMANCE.md](../../reports/PERFORMANCE.md).

## Zusagen

1. **Ein Vorschlag verschlechtert die Platine nie.** Zum Schluss prüft der echte DRC das Ergebnis. Jede neue Verbindung, die einen Abstand, die Randregel, die Bohrabstände oder eine andere Regel verletzt, wird wieder entfernt. Für sie sucht der Router einmal einen anderen Weg, diesmal mit einem Abstand, der auch zwischen den Rasterknoten gilt; das Ergebnis prüft wieder der DRC.
2. **Ehrlicher Bericht.** Die offenen Verbindungen im Ergebnis werden auf der fertigen Platine neu gemessen, nicht aus der Wegsuche übernommen.
3. **Vorhandenes Kupfer bleibt unverändert.** Der Router legt nur neue Bahnen und Vias an und verschiebt keine Bauteile.
4. **Vorschau und Freigabe.** Erst „Übernehmen“ ändert die Platine, in einem Rückgängig-Schritt. Wurde die Platine zwischenzeitlich geändert, wird der Vorschlag abgelehnt.
7. **Bis zu fünf Vorschläge** (06.12.2026). Ein Fenster rechts neben der Platine listet sie mit Strategie, verlegten Verbindungen, Vias, Gesamtlänge und offenen Netzen. Ein Klick zeigt den Vorschlag auf der Platine, Doppelklick, Enter oder „Übernehmen“ setzt ihn, „Verwerfen“ schließt das Fenster ohne Änderung.
5. **Abbrechbar.** Die Oberfläche bleibt bedienbar. Abbruch oder Zeitlimit (120 Sekunden) liefern das bisher Erreichte als gültigen Vorschlag.
6. **Deterministisch.** Dieselbe Platine ergibt denselben Vorschlag.

## Verfahren

- **Raster:** Jeder Knoten vermerkt, wer ihn nutzen darf: jeder, nur ein bestimmtes Netz oder niemand. Sperrzonen sind exakt berechnet aus Kupfer, Mindestabstand und halber Breite der neuen Bahn. Rastermaß 0,25 mm oder feiner, auf sehr großen Platinen gröber, bis die Sperrzonen keinen Schritt mehr abdecken würden. Dann meldet der Router, die Platine sei zu groß.
- **Wegsuche:** A* über Knoten, Lage und Richtung, also mit Kosten für Abbiegen. Spitzere Winkel als 90 Grad sind ausgeschlossen. Vias kosten so viel wie 30 Rasterschritte, jede Lage hat eine Vorzugsrichtung.
- **Reihenfolge:** Kurze Verbindungen zuerst (außer Strategie „Lange Verbindungen zuerst“).
- **Strategien** (`tronic_router::STRATEGIES`, parallel in eigenen Threads, jede mit dem vollen Zeitlimit):

  | id | Anzeige (de) | Via-Kosten | Abweichung von der Vorzugsrichtung | Besonderheit |
  |---|---|---|---|---|
  | `standard` | Ausgewogen | 30 Schritte | 25 % | wie bisher |
  | `few_vias` | Wenige Vias | 120 Schritte | 10 % | |
  | `short_tracks` | Kurze Leiterbahnen | 8 Schritte | 25 % | |
  | `turned` | Vorzugsrichtungen gedreht | 30 Schritte | 25 % | oberste Lage senkrecht |
  | `long_first` | Lange Verbindungen zuerst | 30 Schritte | 25 % | lange Verbindungen zuerst |

  Gleiche Ergebnisse (dieselben Bahnen und Vias) erscheinen einmal. Sortiert wird nach offenen Verbindungen, dann Vias, dann Länge. Jeder Vorschlag hält die Zusagen 1 bis 6 ein; die Tests prüfen das für jede Strategie.
- **Schnittstelle:** `pcb_route_start` → Liste `{ strategy, result, length }`; `pcb_route_accept(index)` übernimmt den Vorschlag an dieser Stelle. Fortschritt: Summe über alle Strategien. Ein unerwartet abgebrochener Durchlauf: `pcb.routeFailed`.
- **Umlegen:** Findet eine Verbindung keinen Weg, sucht der Router einen Weg ohne die bereits verlegten Bahnen, entfernt die im Weg liegenden und legt sie danach neu. Jede Verbindung hat höchstens vier Versuche, insgesamt gibt es höchstens 400 Umlegungen.
- **Anschluss:** Kurze Stichleitungen verbinden Rasterknoten mit den genauen Pad-Mitten. Sie dürfen jeden Winkel haben.

## Kupferflächen

Fremde Flächen sind keine Hindernisse, weil ihre Füllung neuen Bahnen ausweicht. Eine neue Bahn kann eine Fläche so zerschneiden, dass ein Teil der Fläche keine Verbindung mehr hat. Das erscheint dann als offene Verbindung im Bericht.

## Abnahme

| Kriterium | Stand |
|---|---|
| Referenzplatinen: LED, 555-Blinker, Bus mit 8 ICs vollständig verlegt | Erfüllt, als Test abgesichert |
| Jedes Ergebnis ohne neue DRC-Befunde | Erfüllt, auf allen Testplatinen und Lagenzahlen abgesichert |
| Nicht verlegte Netze werden gemeldet | Erfüllt, abgesichert |
| Laufzeit, Abbruch, bedienbare Oberfläche | Erfüllt, abgesichert |
| Vergleich mit einem kommerziellen Router | **Nicht gemacht** |
| Praxistest auf einer echten Platine | **Offen** |

## Grenzen

Enge Platinen mit zwei Lagen werden nicht immer vollständig verlegt, siehe Messwerte. Das Umlegen ist einfach gehalten, und ein schlechtes Platzieren löst der Router nicht auf. Ergebnisse sind elektrisch regelkonform, aber nicht optimiert für Signalqualität, EMV, Stromtragfähigkeit oder Impedanz. **Versorgungsleitungen werden genauso schmal verlegt wie Signale.** Alle Bahnen haben die eingestellte Breite. Bahnen werden nicht nachträglich geglättet, und Vias werden nicht eingespart, wenn ein anderer Weg nur etwas länger wäre.
