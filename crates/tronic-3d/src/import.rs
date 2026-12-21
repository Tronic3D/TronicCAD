//! Reads 3D models: STL (binary and text), Wavefront OBJ, VRML 2 (WRL) and
//! STEP. STEP goes through `tronic-stepread` (truck, see ADR 0002), with a
//! time limit and the colours of its faces.

use std::time::Duration;

use thiserror::Error;

use crate::mesh::{Mesh, V3};

/// Longest time a STEP file may take; most KiCad models need well under a second.
pub const STEP_LIMIT: Duration = Duration::from_secs(30);

fn parse_step(bytes: &[u8]) -> Result<Mesh, ImportError> {
    parse_step_within(bytes, STEP_LIMIT)
}

/// A STEP file with a time limit of its own.
pub fn parse_step_within(bytes: &[u8], limit: Duration) -> Result<Mesh, ImportError> {
    use tronic_stepread::StepReadError;
    let model = tronic_stepread::read(bytes, limit).map_err(|error| match error {
        StepReadError::Timeout => ImportError::StepTimeout,
        StepReadError::UnknownUnit => ImportError::StepUnit,
        StepReadError::Empty => ImportError::Empty,
        StepReadError::Invalid => ImportError::Invalid,
    })?;
    if model.positions.len() / 9 > MAX_TRIANGLES {
        return Err(ImportError::TooLarge);
    }
    let mut mesh = Mesh::default();
    for t in model.positions.as_chunks::<9>().0 {
        mesh.triangle([t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]);
    }
    mesh.colors = model
        .colors
        .iter()
        .map(|run| tronic_pcb::ModelColor {
            first: run.first,
            color: run.color.unwrap_or(tronic_pcb::MODEL_GREY),
        })
        .collect();
    checked(mesh)
}

/// How far, in millimetres, a model reaches beyond the courtyard of its
/// footprint, seen from above. Model coordinates have Y up, the footprint's
/// Y down. A large overhang points at a wrong unit, a wrong origin or a wrong
/// model; small ones are normal for leads and connectors.
pub fn overhang(positions: &[f32], scale: f32, courtyard: [tronic_schematic::Point; 2]) -> f64 {
    let nm = tronic_pcb::MM as f64;
    let (x0, x1) = (courtyard[0].x as f64 / nm, courtyard[1].x as f64 / nm);
    let (y0, y1) = (-(courtyard[1].y as f64) / nm, -(courtyard[0].y as f64) / nm);
    let mut worst: f64 = 0.0;
    for p in positions.as_chunks::<3>().0 {
        let (x, y) = (f64::from(p[0] * scale), f64::from(p[1] * scale));
        worst = worst.max(x0 - x).max(x - x1).max(y0 - y).max(y - y1);
    }
    worst
}

/// Whether an overhang is worth a warning: more than 2 mm and more than half
/// the courtyard's larger side.
pub fn overhang_is_suspicious(overhang: f64, courtyard: [tronic_schematic::Point; 2]) -> bool {
    let nm = tronic_pcb::MM as f64;
    let side = ((courtyard[1].x - courtyard[0].x).max(courtyard[1].y - courtyard[0].y)) as f64 / nm;
    overhang > 2.0 && overhang > side / 2.0
}

/// Upper limit, to keep projects and the viewer usable.
pub const MAX_TRIANGLES: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ImportError {
    #[error("the file format is not supported")]
    UnsupportedFormat,
    #[error("reading the STEP file took too long")]
    StepTimeout,
    #[error("the length unit of the STEP file is not known")]
    StepUnit,
    #[error("the file is damaged or not a valid model")]
    Invalid,
    #[error("the model contains no triangles")]
    Empty,
    #[error("the model has too many triangles")]
    TooLarge,
}

fn checked(mesh: Mesh) -> Result<Mesh, ImportError> {
    if mesh.positions.is_empty() {
        return Err(ImportError::Empty);
    }
    if mesh.triangle_count() > MAX_TRIANGLES {
        return Err(ImportError::TooLarge);
    }
    if mesh.positions.iter().any(|value| !value.is_finite()) {
        return Err(ImportError::Invalid);
    }
    Ok(mesh)
}

fn parse_stl(bytes: &[u8]) -> Result<Mesh, ImportError> {
    // A binary file's length follows from its triangle count, which tells it
    // apart from text files that also begin with "solid".
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        if count.checked_mul(50).and_then(|n| n.checked_add(84)) == Some(bytes.len()) {
            if count > MAX_TRIANGLES {
                return Err(ImportError::TooLarge);
            }
            let mut mesh = Mesh::default();
            for record in bytes[84..].as_chunks::<50>().0 {
                let corner = |offset: usize| -> V3 {
                    let value = |at: usize| {
                        f32::from_le_bytes([
                            record[at],
                            record[at + 1],
                            record[at + 2],
                            record[at + 3],
                        ])
                    };
                    [value(offset), value(offset + 4), value(offset + 8)]
                };
                mesh.triangle(corner(12), corner(24), corner(36));
            }
            return checked(mesh);
        }
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::Invalid)?;
    if !text.trim_start().to_ascii_lowercase().starts_with("solid") {
        return Err(ImportError::Invalid);
    }
    let mut mesh = Mesh::default();
    let mut corners: Vec<V3> = Vec::with_capacity(3);
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("vertex"))
        {
            let values: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
            let [x, y, z] = values[..] else {
                return Err(ImportError::Invalid);
            };
            corners.push([x, y, z]);
            if corners.len() == 3 {
                mesh.triangle(corners[0], corners[1], corners[2]);
                corners.clear();
                if mesh.triangle_count() > MAX_TRIANGLES {
                    return Err(ImportError::TooLarge);
                }
            }
        }
    }
    checked(mesh)
}

fn parse_obj(bytes: &[u8]) -> Result<Mesh, ImportError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::Invalid)?;
    let mut vertices: Vec<V3> = Vec::new();
    let mut mesh = Mesh::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let values: Vec<f32> = parts.take(3).filter_map(|p| p.parse().ok()).collect();
                let [x, y, z] = values[..] else {
                    return Err(ImportError::Invalid);
                };
                vertices.push([x, y, z]);
            }
            Some("f") => {
                let mut corners = Vec::new();
                for part in parts {
                    let index: i64 = part
                        .split('/')
                        .next()
                        .and_then(|p| p.parse().ok())
                        .ok_or(ImportError::Invalid)?;
                    // Indices count from one; negative ones count from the end.
                    let resolved = if index < 0 {
                        vertices.len() as i64 + index
                    } else {
                        index - 1
                    };
                    let corner = usize::try_from(resolved)
                        .ok()
                        .and_then(|i| vertices.get(i))
                        .ok_or(ImportError::Invalid)?;
                    corners.push(*corner);
                }
                for i in 1..corners.len().saturating_sub(1) {
                    mesh.triangle(corners[0], corners[i], corners[i + 1]);
                }
                if mesh.triangle_count() > MAX_TRIANGLES {
                    return Err(ImportError::TooLarge);
                }
            }
            _ => {}
        }
    }
    checked(mesh)
}

/// Reads `IndexedFaceSet` nodes. Transforms and other geometry nodes are not
/// evaluated, which is fine for most models exported per part.
fn parse_wrl(bytes: &[u8]) -> Result<Mesh, ImportError> {
    let text = String::from_utf8_lossy(bytes);
    if !text.trim_start().starts_with("#VRML") {
        return Err(ImportError::Invalid);
    }
    let mut mesh = Mesh::default();
    let mut rest: &str = &text;
    let list_after = |source: &str, keyword: &str| -> Option<(String, usize)> {
        let at = source.find(keyword)?;
        let open = at + source[at..].find('[')?;
        let close = open + source[open..].find(']')?;
        Some((source[open + 1..close].to_owned(), close + 1))
    };
    while let Some(start) = rest.find("IndexedFaceSet") {
        rest = &rest[start..];
        let (points, _) = list_after(rest, "point").ok_or(ImportError::Invalid)?;
        let (indices, consumed) = list_after(rest, "coordIndex").ok_or(ImportError::Invalid)?;
        let numbers: Vec<f32> = points
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().map_err(|_| ImportError::Invalid))
            .collect::<Result<_, _>>()?;
        let vertices: Vec<V3> = numbers.as_chunks::<3>().0.to_vec();
        let mut face: Vec<V3> = Vec::new();
        for part in indices
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
        {
            let index: i64 = part.parse().map_err(|_| ImportError::Invalid)?;
            if index < 0 {
                for i in 1..face.len().saturating_sub(1) {
                    mesh.triangle(face[0], face[i], face[i + 1]);
                }
                face.clear();
                if mesh.triangle_count() > MAX_TRIANGLES {
                    return Err(ImportError::TooLarge);
                }
            } else {
                face.push(*vertices.get(index as usize).ok_or(ImportError::Invalid)?);
            }
        }
        rest = &rest[consumed..];
    }
    checked(mesh)
}

/// Reads a model; the file extension selects the format.
pub fn parse_model(extension: &str, bytes: &[u8]) -> Result<Mesh, ImportError> {
    match extension.to_ascii_lowercase().as_str() {
        "stl" => parse_stl(bytes),
        "obj" => parse_obj(bytes),
        "wrl" | "vrml" => parse_wrl(bytes),
        "step" | "stp" => parse_step(bytes),
        _ => Err(ImportError::UnsupportedFormat),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const TEXT_STL: &str = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";

    fn binary_stl(triangles: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&triangles.to_le_bytes());
        for _ in 0..triangles {
            bytes.extend_from_slice(&[0u8; 12]);
            for value in [0f32, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&[0u8; 2]);
        }
        bytes
    }

    #[test]
    fn reads_text_stl() {
        let mesh = parse_model("stl", TEXT_STL.as_bytes()).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.bounds(), Some(([0.0; 3], [1.0, 1.0, 0.0])));
    }

    #[test]
    fn reads_binary_stl() {
        let mesh = parse_model("STL", &binary_stl(3)).unwrap();
        assert_eq!(mesh.triangle_count(), 3);
        assert_eq!(mesh.bounds().unwrap().1, [2.0, 2.0, 0.0]);
    }

    #[test]
    fn binary_stl_beginning_with_solid_is_still_binary() {
        let mut bytes = binary_stl(1);
        bytes[..5].copy_from_slice(b"solid");
        assert_eq!(parse_model("stl", &bytes).unwrap().triangle_count(), 1);
    }

    #[test]
    fn reads_obj_with_faces_of_any_size_and_index_forms() {
        let obj = "# comment\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1/1/1 2/2/2 3/3/3 4/4/4\nf -4 -3 -2\n";
        assert_eq!(
            parse_model("obj", obj.as_bytes()).unwrap().triangle_count(),
            3
        );
    }

    #[test]
    fn reads_vrml_face_sets() {
        let wrl = "#VRML V2.0 utf8\nShape { geometry IndexedFaceSet { coord Coordinate { point [ 0 0 0, 1 0 0, 1 1 0, 0 1 0 ] } coordIndex [ 0, 1, 2, 3, -1 ] } }\nShape { geometry IndexedFaceSet { coord Coordinate { point [ 0 0 1, 1 0 1, 1 1 1 ] } coordIndex [ 0 1 2 -1 ] } }\n";
        assert_eq!(
            parse_model("wrl", wrl.as_bytes()).unwrap().triangle_count(),
            3
        );
    }

    #[test]
    fn a_model_far_outside_its_footprint_is_suspicious() {
        let courtyard = [
            tronic_schematic::Point::new(-1_000_000, -1_000_000),
            tronic_schematic::Point::new(1_000_000, 1_000_000),
        ];
        // A 2 × 2 mm footprint: a model 1.5 mm across fits, one in inches read as mm does not.
        let small = [-0.75f32, -0.75, 0.0, 0.75, 0.75, 0.0, 0.0, 0.0, 1.0];
        assert_eq!(overhang(&small, 1.0, courtyard), 0.0);
        assert!(!overhang_is_suspicious(
            overhang(&small, 1.0, courtyard),
            courtyard
        ));
        let off = overhang(&small, 25.4, courtyard);
        assert!((off - (0.75 * 25.4 - 1.0)).abs() < 1e-4, "{off}");
        assert!(overhang_is_suspicious(off, courtyard));
        // Y of the model points up: a model above the footprint lies at negative footprint Y.
        let up = [0.0f32, 5.0, 0.0, 0.1, 5.0, 0.0, 0.0, 5.1, 0.0];
        assert!((overhang(&up, 1.0, courtyard) - 4.1).abs() < 1e-4);
    }

    #[test]
    fn reads_step_and_refuses_a_broken_one() {
        for extension in ["step", "stp", "STEP"] {
            assert_eq!(
                parse_model(extension, b"ISO-10303-21;"),
                Err(ImportError::Invalid)
            );
        }
        assert_eq!(parse_model("dxf", b""), Err(ImportError::UnsupportedFormat));
    }

    #[test]
    fn rejects_damaged_files() {
        for (extension, bytes) in [
            ("stl", &b"not a model"[..]),
            ("stl", b"solid x\nvertex 1 2\n"),
            ("obj", b"v 1 2\n"),
            ("obj", b"v 0 0 0\nf 1 2 3\n"),
            ("obj", b"f x y z\n"),
            ("wrl", b"no header"),
            ("wrl", b"#VRML V2.0 utf8\nIndexedFaceSet { coord Coordinate { point [ 0 0 0 ] } coordIndex [ 5 -1 ] }"),
            ("wrl", b"#VRML V2.0 utf8\nIndexedFaceSet { }"),
        ] {
            assert_eq!(
                parse_model(extension, bytes),
                Err(ImportError::Invalid),
                "{extension}: {}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    #[test]
    fn rejects_empty_models_and_broken_numbers() {
        assert_eq!(parse_model("obj", b"# nothing\n"), Err(ImportError::Empty));
        assert_eq!(
            parse_model("stl", b"solid x\nendsolid x\n"),
            Err(ImportError::Empty)
        );
        assert_eq!(
            parse_model(
                "stl",
                b"solid x\nvertex NaN 0 0\nvertex 0 0 0\nvertex 0 1 0\n"
            ),
            Err(ImportError::Invalid)
        );
    }

    #[test]
    fn a_lying_triangle_count_cannot_exhaust_memory() {
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse_model("stl", &bytes), Err(ImportError::Invalid));
    }
}
