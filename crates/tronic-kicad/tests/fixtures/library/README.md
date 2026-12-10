# Test library in KiCad format

Written for TronicCAD's tests in KiCad's file format, not copied from KiCad's
libraries. Apache-2.0, like the rest of TronicCAD.

`3dmodels/TestFootprints.3dshapes/R_0805_Test.step` is a plain box of
2 × 1.25 × 0.5 mm written by TronicCAD's own STEP writer. The footprint names
it as a `.wrl` file, shifted and turned by 90°, to test that a missing WRL is
swapped for the STEP file and that the model is placed as KiCad places it.
