//! The colours of a STEP file (AP214 presentation): which face and which
//! shell has which colour. truck-stepio reads the shapes only, so the styles
//! are read here from the text of the file.
//!
//! A colour sits on a `STYLED_ITEM` (or `OVER_RIDING_STYLED_ITEM`) whose
//! item is a face, a shell or a solid. Its styles lead, over a few levels
//! (`PRESENTATION_STYLE_ASSIGNMENT`, `SURFACE_STYLE_USAGE`,
//! `SURFACE_SIDE_STYLE`, `SURFACE_STYLE_FILL_AREA`, `FILL_AREA_STYLE`,
//! `FILL_AREA_STYLE_COLOUR`), to a `COLOUR_RGB` or a predefined colour.

use std::collections::{HashMap, HashSet};

/// One entity of the data section: its type and its arguments as text.
struct Entity<'a> {
    kind: &'a str,
    args: &'a str,
}

/// The colours found: per face entity and per shell entity.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StepColors {
    pub faces: HashMap<u64, [u8; 3]>,
    pub shells: HashMap<u64, [u8; 3]>,
}

impl StepColors {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.shells.is_empty()
    }
}

/// Splits the data section into `#id=...;` statements, `;` inside strings
/// kept.
fn statements(text: &str) -> Vec<&str> {
    let data = text.find("DATA;").map_or(text, |start| &text[start + 5..]);
    let mut out = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (index, c) in data.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ';' if !quoted => {
                out.push(data[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    out
}

fn entities(text: &str) -> HashMap<u64, Entity<'_>> {
    let mut map = HashMap::new();
    for statement in statements(text) {
        let Some(rest) = statement.strip_prefix('#') else {
            continue;
        };
        let Some((id, body)) = rest.split_once('=') else {
            continue;
        };
        let Ok(id) = id.trim().parse::<u64>() else {
            continue;
        };
        let body = body.trim();
        let kind_end = body.find('(').unwrap_or(body.len());
        let kind = body[..kind_end].trim();
        let args = body[kind_end..].trim();
        map.insert(id, Entity { kind, args });
    }
    map
}

/// The top-level arguments of `(a,(b,c),'x,y',#4)`.
fn arguments(args: &str) -> Vec<&str> {
    let inner = args
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(args);
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quoted = false;
    let mut start = 0;
    for (index, c) in inner.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                out.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    out.push(inner[start..].trim());
    out
}

/// Every `#id` in a piece of text, strings left out.
fn references(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let mut quoted = false;
    let mut chars = text.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        match c {
            '\'' => quoted = !quoted,
            '#' if !quoted => {
                let digits: String = text[index + 1..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(id) = digits.parse() {
                    out.push(id);
                }
                for _ in 0..digits.len() {
                    chars.next();
                }
            }
            _ => {}
        }
    }
    out
}

fn channel(value: &str) -> Option<u8> {
    let value: f64 = value.trim().parse().ok()?;
    value
        .is_finite()
        .then(|| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The predefined colours of STEP by name.
fn predefined(name: &str) -> Option<[u8; 3]> {
    Some(
        match name.trim().trim_matches('\'').to_ascii_lowercase().as_str() {
            "red" => [255, 0, 0],
            "green" => [0, 255, 0],
            "blue" => [0, 0, 255],
            "yellow" => [255, 255, 0],
            "magenta" => [255, 0, 255],
            "cyan" => [0, 255, 255],
            "black" => [0, 0, 0],
            "white" => [255, 255, 255],
            _ => return None,
        },
    )
}

/// The colour a style leads to: the first surface colour below it. Curve
/// styles (the colour of edges) are passed over.
fn style_color(entities: &HashMap<u64, Entity<'_>>, roots: &[u64]) -> Option<[u8; 3]> {
    let mut stack: Vec<(u64, usize)> = roots.iter().rev().map(|&id| (id, 0)).collect();
    let mut seen = HashSet::new();
    while let Some((id, depth)) = stack.pop() {
        if depth > 12 || !seen.insert(id) {
            continue;
        }
        let Some(entity) = entities.get(&id) else {
            continue;
        };
        match entity.kind {
            "COLOUR_RGB" => {
                let args = arguments(entity.args);
                if let [_, r, g, b] = args.as_slice() {
                    if let (Some(r), Some(g), Some(b)) = (channel(r), channel(g), channel(b)) {
                        return Some([r, g, b]);
                    }
                }
            }
            "DRAUGHTING_PRE_DEFINED_COLOUR" => {
                if let Some(found) = arguments(entity.args)
                    .first()
                    .and_then(|name| predefined(name))
                {
                    return Some(found);
                }
            }
            "CURVE_STYLE" => {}
            _ => {
                for next in references(entity.args).into_iter().rev() {
                    stack.push((next, depth + 1));
                }
            }
        }
    }
    None
}

/// The shells a styled solid or surface model stands for.
fn shells_of(entities: &HashMap<u64, Entity<'_>>, id: u64) -> Vec<u64> {
    let Some(entity) = entities.get(&id) else {
        return Vec::new();
    };
    match entity.kind {
        "CLOSED_SHELL" | "OPEN_SHELL" => vec![id],
        "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" | "SHELL_BASED_SURFACE_MODEL" => {
            references(entity.args)
                .into_iter()
                .filter(|next| {
                    entities
                        .get(next)
                        .is_some_and(|e| matches!(e.kind, "CLOSED_SHELL" | "OPEN_SHELL"))
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Reads the colours of faces and shells. A file without styles gives none.
pub fn read_colors(text: &str) -> StepColors {
    let entities = entities(text);
    let mut colors = StepColors::default();
    // Over-riding styles come last, so they win over the plain ones.
    let mut styled: Vec<(&Entity<'_>, bool)> = entities
        .values()
        .filter_map(|entity| match entity.kind {
            "STYLED_ITEM" => Some((entity, false)),
            "OVER_RIDING_STYLED_ITEM" => Some((entity, true)),
            _ => None,
        })
        .collect();
    styled.sort_by_key(|(_, over)| *over);
    for (entity, _) in styled {
        let args = arguments(entity.args);
        let (Some(styles), Some(item)) = (args.get(1), args.get(2)) else {
            continue;
        };
        let Some(&item) = references(item).first() else {
            continue;
        };
        let Some(color) = style_color(&entities, &references(styles)) else {
            continue;
        };
        match entities.get(&item).map(|e| e.kind) {
            Some("ADVANCED_FACE" | "FACE_SURFACE" | "ORIENTED_FACE") => {
                colors.faces.insert(item, color);
            }
            _ => {
                for shell in shells_of(&entities, item) {
                    colors.shells.insert(shell, color);
                }
            }
        }
    }
    colors
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const STYLED: &str = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n\
#10=ADVANCED_FACE('',(#90),#91,.T.);\n\
#11=ADVANCED_FACE('a;b',(#92),#93,.T.);\n\
#16=CLOSED_SHELL('',(#10,#11));\n\
#15=MANIFOLD_SOLID_BREP('',#16);\n\
#20=COLOUR_RGB('',0.15,0.145,0.145);\n\
#21=FILL_AREA_STYLE_COLOUR('',#20);\n\
#22=FILL_AREA_STYLE('',(#21));\n\
#23=SURFACE_STYLE_FILL_AREA(#22);\n\
#24=SURFACE_SIDE_STYLE('',(#23));\n\
#25=SURFACE_STYLE_USAGE(.BOTH.,#24);\n\
#26=PRESENTATION_STYLE_ASSIGNMENT((#25,#40));\n\
#27=STYLED_ITEM('color',(#26),#15);\n\
#40=CURVE_STYLE('',#41,POSITIVE_LENGTH_MEASURE(0.1),#42);\n\
#42=COLOUR_RGB('',1.,1.,1.);\n\
#30=COLOUR_RGB('',0.824,0.82,0.781);\n\
#31=FILL_AREA_STYLE_COLOUR('',#30);\n\
#32=FILL_AREA_STYLE('',(#31));\n\
#33=SURFACE_STYLE_FILL_AREA(#32);\n\
#34=SURFACE_SIDE_STYLE('',(#33));\n\
#35=SURFACE_STYLE_USAGE(.BOTH.,#34);\n\
#36=PRESENTATION_STYLE_ASSIGNMENT((#35));\n\
#37=STYLED_ITEM('color',(#36),#11);\n\
#50=DRAUGHTING_PRE_DEFINED_COLOUR('red');\n\
#51=OVER_RIDING_STYLED_ITEM('overriding color',(#52),#10,#27);\n\
#52=PRESENTATION_STYLE_ASSIGNMENT((#53));\n\
#53=SURFACE_STYLE_USAGE(.BOTH.,#54);\n\
#54=SURFACE_SIDE_STYLE('',(#55));\n\
#55=SURFACE_STYLE_FILL_AREA(#56);\n\
#56=FILL_AREA_STYLE('',(#57));\n\
#57=FILL_AREA_STYLE_COLOUR('',#50);\n\
ENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn colours_of_faces_and_solids_are_read() {
        let colors = read_colors(STYLED);
        // The solid's colour goes to its shell; the edge colour is passed over.
        assert_eq!(colors.shells.get(&16), Some(&[38, 37, 37]));
        // A face with a colour of its own; ";" inside a name does no harm.
        assert_eq!(colors.faces.get(&11), Some(&[210, 209, 199]));
        // A predefined colour over-riding the solid's.
        assert_eq!(colors.faces.get(&10), Some(&[255, 0, 0]));
    }

    #[test]
    fn a_file_without_styles_has_no_colours() {
        let plain = "ISO-10303-21;\nDATA;\n#1=CARTESIAN_POINT('',(0.,0.,0.));\nENDSEC;\n";
        assert!(read_colors(plain).is_empty());
        assert!(read_colors("not step at all").is_empty());
    }
}
