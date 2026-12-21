**The TronicCAD part library.** The Windows setup now brings a large library of symbols, footprints and 3D models, ready to use without any other software. Later versions of the library come as a separate, signed download, with **Settings → Libraries** also on macOS and Linux.

- **Parts in units:** quad amplifiers and logic chips are placed unit by unit (U1A, U1B …), with the De Morgan drawing where there is one. Imported schematics keep their units where they are.
- **Real pad shapes:** rounded, trapezoid, composed and turned pads, slots, and openings of their own in solder mask and paste, from the editor to the Gerber and drill files.
- **3D colors:** STEP models show their colors. Parts without a model appear as their footprint only.
- **Edit any part as your own** from the schematic, the board or the footprint assignment. The project then uses your copy.
- **Look after your libraries:** check them for problems, assign datasheets, and take over changed library parts into a project after a preview.
- **Footprint assignment:** assign or remove footprints for several parts at once, entirely by keyboard if you like, with a filter for SMD and through-hole.
- **Three finished example projects,** from schematic to manufacturing data: an NE555 flasher, an ATmega328 board with ISP and an Uno-compatible board.
- **Older projects** can move to the new library, with a preview of every symbol.
- **Report a problem** from the Help menu, colored toolbar icons, and a clear sign whether the project is saved.

**Fixed**

- The Pi HAT and Pico templates shorted neighboring corner pins in new projects, on the Pi among others 3V3 and 5V. Projects made from these templates with 0.3.0 or earlier keep the fault: check the corner pins of the connector or start the project again.
- Two power flags joined their nets.
- The autorouter crossed keepouts and gave up on connections it could have made with a little more distance.
- A part renamed in the schematic lost its place on the board.
- The interface language could jump back after changing it several times.
- Downloaded update files are removed after an update.
