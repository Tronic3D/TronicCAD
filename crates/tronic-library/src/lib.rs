//! TronicCAD's own component library.
//!
//! Every symbol here was drawn for this project and carries a provenance
//! record. Pin numbers of real part types are not yet checked against
//! datasheets by a person, which `reviewed: false` states.

mod builtin;
pub mod datasheet_match;
mod designer;
mod draw;
mod file;
mod footprints;
mod groups;
mod iec;
mod land_pattern;
mod packages;
mod templates;

pub use builtin::{builtin, technical, CATEGORIES, TECHNICAL_CATEGORIES};
pub use designer::{
    build_footprint, template_pads, BodySpec, DesignError, FootprintDesign, FootprintTemplate,
    TablePackage, TightPads,
};
pub use draw::{
    check_drawn, compose_units, rectangular_part, CustomPartSpec, DrawnError, DrawnSymbol, PinSide,
    SpecPin,
};
pub use file::{decode_full, encode_full, Library, LibraryError, LIBRARY_EXTENSION};
pub use footprints::{find_footprint, footprints};
pub use groups::{footprint_group, PackageGroup};
pub use land_pattern::{
    dimensions_from_rows, land_pattern, Density, DimensionRow, LandPattern, PackageDimensions,
    PackageError, PackageFamily, Range,
};
pub use packages::{
    alternatives, chip_size, fits, mount_of, package_choices, Mount, PackageChoice, CHIP_SIZES,
};
pub use templates::{template, Template, TemplateError, TEMPLATES};
