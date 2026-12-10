//! Reads a STEP file into triangles for the 3D view.
//!
//! The surfaces are read and triangulated by `truck-stepio` and
//! `truck-meshalgo` (Apache-2.0). TronicCAD adds what they leave out:
//!
//! - the file's length unit (truck reads numbers as they stand),
//! - a time limit, because a few models take minutes,
//! - protection against panics inside the library.
//!
//! Colours are not read. Evaluation and decision: `docs/adr/0002-3d-rendering.md`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc;
use std::time::Duration;

use truck_meshalgo::prelude::*;
use truck_stepio::r#in::Table;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StepReadError {
    #[error("the file is not a readable STEP file")]
    Invalid,
    #[error("the length unit of the file is not known")]
    UnknownUnit,
    #[error("the file holds no solid that could be turned into triangles")]
    Empty,
    #[error("reading took longer than the limit")]
    Timeout,
}

/// Millimetres per length unit of the file, from its unit declaration.
/// Files without one are taken as millimetres, as AP214 writers do.
pub fn unit_scale(text: &str) -> Result<f64, StepReadError> {
    // The entity declaring the length unit, normalised to upper case without blanks.
    let declaration = text
        .split(';')
        .map(|entity| {
            entity
                .to_ascii_uppercase()
                .replace([' ', '\r', '\n', '\t'], "")
        })
        .find(|entity| entity.contains("LENGTH_UNIT()"));
    let Some(unit) = declaration else {
        return Ok(1.0);
    };
    if unit.contains("CONVERSION_BASED_UNIT('INCH'") {
        return Ok(25.4);
    }
    if unit.contains("CONVERSION_BASED_UNIT('FOOT'") {
        return Ok(304.8);
    }
    if unit.contains("CONVERSION_BASED_UNIT(") {
        return Err(StepReadError::UnknownUnit);
    }
    let prefix = unit
        .split("SI_UNIT(")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .ok_or(StepReadError::UnknownUnit)?;
    match prefix {
        ".MILLI." => Ok(1.0),
        "$" => Ok(1000.0),
        ".CENTI." => Ok(10.0),
        ".DECI." => Ok(100.0),
        ".MICRO." => Ok(0.001),
        _ => Err(StepReadError::UnknownUnit),
    }
}

/// Triangles as x, y, z per corner, in millimetres.
fn triangulate(text: &str, scale: f64) -> Result<Vec<f32>, StepReadError> {
    let table = Table::from_step(text).ok_or(StepReadError::Invalid)?;
    let mut positions = Vec::new();
    for shell in table.shell.values() {
        // A shell the library cannot handle is left out, not the whole model.
        let Ok(shell) = table.to_compressed_shell(shell) else {
            continue;
        };
        let rough = shell.robust_triangulation(0.01).to_polygon();
        let tolerance = (rough.bounding_box().diameter() * 0.001).max(1e-4);
        let polygon = shell.robust_triangulation(tolerance).to_polygon();
        let corners = polygon.positions();
        for face in polygon.faces().triangle_iter() {
            for vertex in face {
                let p = corners[vertex.pos];
                positions.extend([p[0], p[1], p[2]].map(|v| (v * scale) as f32));
            }
        }
    }
    if positions.is_empty() {
        return Err(StepReadError::Empty);
    }
    if positions.iter().any(|v| !v.is_finite()) {
        return Err(StepReadError::Invalid);
    }
    Ok(positions)
}

/// Reads a STEP file into triangles in millimetres. Gives up after `limit`;
/// the work then ends in the background and its result is dropped.
pub fn read(bytes: &[u8], limit: Duration) -> Result<Vec<f32>, StepReadError> {
    let text = String::from_utf8_lossy(bytes).into_owned();
    if !text.trim_start().starts_with("ISO-10303-21") {
        return Err(StepReadError::Invalid);
    }
    let scale = unit_scale(&text)?;
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("step-read".to_owned())
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| triangulate(&text, scale)))
                .unwrap_or(Err(StepReadError::Invalid));
            // The receiver is gone after a timeout; nothing to do then.
            let _ = sender.send(result);
        })
        .map_err(|_| StepReadError::Invalid)?;
    receiver
        .recv_timeout(limit)
        .unwrap_or(Err(StepReadError::Timeout))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn units_are_read_from_the_file() {
        let mm = "#1=( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );";
        assert_eq!(unit_scale(mm), Ok(1.0));
        let m = "#1=( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) );";
        assert_eq!(unit_scale(m), Ok(1000.0));
        let inch = "#5=( CONVERSION_BASED_UNIT('INCH',#6) LENGTH_UNIT() NAMED_UNIT(#7) );";
        assert_eq!(unit_scale(inch), Ok(25.4));
        let odd = "#5=( CONVERSION_BASED_UNIT('FURLONG',#6) LENGTH_UNIT() NAMED_UNIT(#7) );";
        assert_eq!(unit_scale(odd), Err(StepReadError::UnknownUnit));
        assert_eq!(unit_scale("#1=CARTESIAN_POINT('',(0.,0.,0.));"), Ok(1.0));
    }

    #[test]
    fn anything_but_step_is_refused() {
        assert_eq!(
            read(b"solid t\nendsolid t\n", Duration::from_secs(5)),
            Err(StepReadError::Invalid)
        );
        assert_eq!(
            read(
                b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n",
                Duration::from_secs(5)
            ),
            Err(StepReadError::Invalid)
        );
        assert_eq!(
            read(b"ISO-10303-21; garbage (((", Duration::from_secs(5)),
            Err(StepReadError::Invalid)
        );
    }
}
