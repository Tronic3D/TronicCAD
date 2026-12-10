//! The 3D model a KiCad footprint names: where its file is, and how KiCad
//! places it on the footprint (offset in millimetres, scale, rotation in
//! degrees about X, Y and Z).

use std::path::{Path, PathBuf};

use crate::sexpr::Sexpr;

#[derive(Debug, Clone, PartialEq)]
pub struct ModelRef {
    /// As written in the footprint, often starting with `${KICAD…_3DMODEL_DIR}`.
    pub path: String,
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    pub rotate: [f64; 3],
}

fn xyz(model: &Sexpr, name: &str, default: [f64; 3]) -> [f64; 3] {
    let Some(values) = model.child(name).and_then(|item| item.child("xyz")) else {
        return default;
    };
    [0, 1, 2].map(|i| values.number(i).unwrap_or(default[i]))
}

/// Hidden as KiCad 7 and later write it, `(hide yes)`, or as older files
/// do, a bare `hide`.
fn hidden(model: &Sexpr) -> bool {
    model
        .child("hide")
        .is_some_and(|hide| hide.arg(0).is_none_or(|value| value == "yes"))
        || model.args().iter().any(|arg| arg_is(arg, "hide"))
}

/// The first model of a footprint that is not hidden. A few footprints name
/// several variants and show one; KiCad would show all visible ones.
pub fn model_ref(root: &Sexpr) -> Option<ModelRef> {
    let model = root.children("model").find(|model| !hidden(model))?;
    Some(ModelRef {
        path: model.arg(0)?.to_owned(),
        offset: xyz(model, "offset", [0.0; 3]),
        scale: xyz(model, "scale", [1.0; 3]),
        rotate: xyz(model, "rotate", [0.0; 3]),
    })
}

fn arg_is(arg: &Sexpr, word: &str) -> bool {
    matches!(arg, Sexpr::Atom(text) if text == word)
}

impl ModelRef {
    /// Candidate files for the model, most likely first. `${…3DMODEL_DIR}`
    /// and `${KISYS3DMOD}` stand for the `3dmodels` folder beside the
    /// `footprints` folder of the library; KiCad itself swaps a missing WRL
    /// for the STEP file of the same name, and so does this.
    pub fn candidates(&self, footprint_file: &Path) -> Vec<PathBuf> {
        let library_root = footprint_file
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent);
        let mut bases = Vec::new();
        if let Some(rest) = self.path.strip_prefix("${").and_then(|p| p.split_once('}')) {
            let (variable, rest) = rest;
            let rest = rest.trim_start_matches(['/', '\\']);
            if let Ok(value) = std::env::var(variable) {
                bases.push(Path::new(&value).join(rest));
            }
            if variable.ends_with("3DMODEL_DIR") || variable == "KISYS3DMOD" {
                if let Some(root) = library_root {
                    bases.push(root.join("3dmodels").join(rest));
                }
            }
        } else {
            let path = Path::new(&self.path);
            if path.is_absolute() {
                bases.push(path.to_path_buf());
            } else if let Some(folder) = footprint_file.parent() {
                bases.push(folder.join(path));
            }
        }
        let mut out = Vec::new();
        for base in bases {
            out.push(base.clone());
            for extension in ["step", "stp", "STEP", "STP"] {
                let other = base.with_extension(extension);
                if !out.contains(&other) {
                    out.push(other);
                }
            }
        }
        out
    }

    /// Moves model triangles (x, y, z per corner, millimetres, Y up) the way
    /// KiCad does: scale, then turn about X, Y and Z by the negated angles,
    /// then shift by the offset.
    pub fn place(&self, positions: &mut [f32]) {
        let [ax, ay, az] = self.rotate.map(|degrees| (-degrees).to_radians());
        let (sx, cx) = ax.sin_cos();
        let (sy, cy) = ay.sin_cos();
        let (sz, cz) = az.sin_cos();
        for p in positions.as_chunks_mut::<3>().0 {
            let mut v = [0, 1, 2].map(|i| f64::from(p[i]) * self.scale[i]);
            // About X, then Y, then Z.
            v = [v[0], cx * v[1] - sx * v[2], sx * v[1] + cx * v[2]];
            v = [cy * v[0] + sy * v[2], v[1], -sy * v[0] + cy * v[2]];
            v = [cz * v[0] - sz * v[1], sz * v[0] + cz * v[1], v[2]];
            for i in 0..3 {
                p[i] = (v[i] + self.offset[i]) as f32;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sexpr::parse;

    const FOOTPRINT: &str = r#"(footprint "X" (layer "F.Cu")
        (model "${KICAD10_3DMODEL_DIR}/Module.3dshapes/X.wrl" (offset (xyz 8.89 -24.13 0)) (scale (xyz 2 2 2)) (rotate (xyz 0 0 90)))
        (model "${KICAD10_3DMODEL_DIR}/Other.step" hide))"#;

    #[test]
    fn hidden_variants_are_passed_over() {
        let text = r#"(footprint "P"
            (model "a.step" (hide yes) (offset (xyz 1 2 0)))
            (model "b.step" (hide no))
            (model "c.step"))"#;
        assert_eq!(model_ref(&parse(text).unwrap()).unwrap().path, "b.step");
        let all_hidden = r#"(footprint "P" (model "a.step" (hide yes)) (model "b.step" hide))"#;
        assert!(model_ref(&parse(all_hidden).unwrap()).is_none());
    }

    #[test]
    fn the_first_model_with_its_placement() {
        let model = model_ref(&parse(FOOTPRINT).unwrap()).unwrap();
        assert_eq!(model.path, "${KICAD10_3DMODEL_DIR}/Module.3dshapes/X.wrl");
        assert_eq!(model.offset, [8.89, -24.13, 0.0]);
        assert_eq!(model.scale, [2.0; 3]);
        assert_eq!(model.rotate, [0.0, 0.0, 90.0]);
        assert!(model_ref(&parse(r#"(footprint "Y")"#).unwrap()).is_none());
    }

    #[test]
    fn the_variable_points_beside_the_footprints() {
        let model = model_ref(&parse(FOOTPRINT).unwrap()).unwrap();
        let file = Path::new("/kicad/share/footprints/Module.pretty/X.kicad_mod");
        let candidates = model.candidates(file);
        assert!(candidates.contains(&PathBuf::from(
            "/kicad/share/3dmodels/Module.3dshapes/X.wrl"
        )));
        assert!(candidates.contains(&PathBuf::from(
            "/kicad/share/3dmodels/Module.3dshapes/X.step"
        )));
    }

    #[test]
    fn placing_scales_turns_and_shifts() {
        let model = ModelRef {
            path: String::new(),
            offset: [1.0, 2.0, 3.0],
            scale: [2.0; 3],
            rotate: [0.0, 0.0, 90.0],
        };
        let mut p = [1.0f32, 0.0, 0.5];
        model.place(&mut p);
        // (2, 0, 1) turned by -90° about Z is (0, -2, 1), then shifted.
        let expected = [1.0, 0.0, 4.0];
        for i in 0..3 {
            assert!((p[i] - expected[i]).abs() < 1e-5, "{p:?}");
        }
    }
}
