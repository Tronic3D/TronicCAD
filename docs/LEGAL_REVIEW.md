# Prüfliste für die Rechtsberatung

Stand 04.11.2026. **Das ist keine Rechtsberatung und enthält keine Vertragstexte.** Es sammelt, was vor der Veröffentlichung als freie Software extern zu klären ist. Grundlage ist [ADR 0004](adr/0004-open-source.md).

## Beta-Test

- [ ] Auch kostenlose Weitergabe an Testpersonen ist Weitergabe. Vor der ersten Beta klären: kurze Testvereinbarung, Haftung, Umgang mit Rückmeldungen, Datenschutz für Kontaktdaten
- [ ] Lizenz der LZMA-Kompression im Windows-Installer (Common Public License, siehe `assets/third-party/NSIS-COPYING.txt`) und ihre Pflichten

## Freie Software

- [ ] Veröffentlichung als Privatperson unter dem Namen TronicCAD: Ist das so zulässig, und besteht für Website oder Repository eine Impressumspflicht mit Name und Anschrift
- [ ] Persönliche Haftung als Privatperson, ohne den Schutz einer Firma
- [ ] Welche Rechte an KI-gestützt erzeugtem Code bestehen
- [ ] Haftung trotz Ausschluss in der Apache-Lizenz, besonders bei Fertigungsfehlern und gegenüber Verbrauchern
- [ ] Die Haftungsbeschränkung [DISCLAIMER.md](../DISCLAIMER.md) (Fassung 1, 19.11.2026) prüfen lassen. Sie wurde ohne Rechtsberatung entworfen und lehnt sich an Apache-2.0 Abschnitte 7 und 8 sowie §§ 521, 524 BGB für unentgeltliche Überlassung an. TronicCAD verlangt ihre Bestätigung beim ersten Start. Offene Fragen: Wirksamkeit gegenüber Verbrauchern, Ausschluss leichter Fahrlässigkeit bei Kardinalpflichten, Rechtswahl und Gerichtsstand, Rolle der französischen und chinesischen Übersetzung
- [ ] Verträglichkeit aller Fremdlizenzen mit Apache-2.0 und der Weitergabe, auch für das Windows-Installationsprogramm

## Datenschutz

- [ ] Datenschutzerklärung und Rollen, falls ein Clouddienst oder eine Website betrieben wird
- [ ] Das Änderungsprotokoll ist unveränderlich und enthält Kundenkennungen und Gerätenamen. Verhältnis zum Recht auf Löschung
- [ ] Das Audit-Protokoll der Teamfunktion, siehe [SELF_HOSTING.md](SELF_HOSTING.md)

## Weitere Pflichten

- [ ] Open-Source-Lizenzen: [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md), Prüfung nach [IP_COMPLIANCE.md](../IP_COMPLIANCE.md)
- [ ] Marke „TronicCAD“: [TRADEMARKS.md](../TRADEMARKS.md)
- [ ] EU Cyber Resilience Act: Anwendbarkeit und Fristen, Risiko R12
- [ ] Exportkontrolle
- [ ] KI-Funktionen: Hinweise und mögliche Pflichten aus der KI-Verordnung
- [ ] KiCad-Bibliotheken (CC-BY-SA 4.0 mit Ausnahme): Reicht es, dass TronicCAD sie nur aus der Installation des Benutzers liest und Herkunft und Lizenz an jedem übernommenen Teil vermerkt? Welche Pflichten entstehen, wenn ein Projekt mit solchen Teilen weitergegeben wird? Den Wortlaut der Ausnahme hat TronicCAD nicht übernommen, er steht unter kicad.org/libraries/license
