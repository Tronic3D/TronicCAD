//! The text of a STEP file: numbered entities, strings, reals, and the
//! product, unit and colour records around the solids.

use crate::solids::Solid;

/// An entity number, written as `#n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Id(pub usize);

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A real as STEP wants it: always with a decimal point.
pub fn real(value: f64) -> String {
    let value = if value.abs() < 1e-12 { 0.0 } else { value };
    // Ten decimals keep vertices on their faces well inside the 1e-6 mm
    // tolerance, also for the slanted sides of rounded corners.
    let mut text = format!("{value:.10}");
    while text.ends_with('0') {
        text.pop();
    }
    text
}

/// A string literal. Quotes are doubled, backslashes escaped, and anything
/// outside printable ASCII is written as `\X2\…\X0\` (UTF-16, ISO 10303-21).
pub fn encode_string(text: &str) -> String {
    let mut out = String::from("'");
    let mut wide = String::new();
    let flush = |out: &mut String, wide: &mut String| {
        if !wide.is_empty() {
            out.push_str("\\X2\\");
            out.push_str(wide);
            out.push_str("\\X0\\");
            wide.clear();
        }
    };
    for c in text.chars() {
        if (' '..='~').contains(&c) {
            flush(&mut out, &mut wide);
            match c {
                '\'' => out.push_str("''"),
                '\\' => out.push_str("\\\\"),
                _ => out.push(c),
            }
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                wide.push_str(&format!("{unit:04X}"));
            }
        }
    }
    flush(&mut out, &mut wide);
    out.push('\'');
    out
}

pub struct Writer {
    lines: Vec<String>,
}

impl Writer {
    pub fn new() -> Self {
        Self { lines: Vec::new() }
    }

    /// Adds an entity and returns its number.
    pub fn add(&mut self, body: impl Into<String>) -> Id {
        self.lines.push(body.into());
        Id(self.lines.len())
    }

    pub fn point(&mut self, p: [f64; 3]) -> Id {
        self.add(format!(
            "CARTESIAN_POINT('',({},{},{}))",
            real(p[0]),
            real(p[1]),
            real(p[2])
        ))
    }

    pub fn direction(&mut self, d: [f64; 3]) -> Id {
        self.add(format!(
            "DIRECTION('',({},{},{}))",
            real(d[0]),
            real(d[1]),
            real(d[2])
        ))
    }

    /// A placement at `origin` with Z along `axis` and X along `reference`.
    pub fn placement(&mut self, origin: [f64; 3], axis: [f64; 3], reference: [f64; 3]) -> Id {
        let origin = self.point(origin);
        let axis = self.direction(axis);
        let reference = self.direction(reference);
        self.add(format!(
            "AXIS2_PLACEMENT_3D('',{origin},{axis},{reference})"
        ))
    }

    /// The whole file around the given solids.
    pub fn file(&mut self, name: &str, timestamp: &str, solids: &[Solid]) -> String {
        let context = self.add("APPLICATION_CONTEXT('automotive_design')");
        self.add(format!(
            "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,{context})"
        ));
        let product_context = self.add(format!("PRODUCT_CONTEXT('',{context},'mechanical')"));
        let label = encode_string(name);
        let product = self.add(format!("PRODUCT({label},{label},'',({product_context}))"));
        self.add(format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,({product}))"
        ));
        let formation = self.add(format!("PRODUCT_DEFINITION_FORMATION('','',{product})"));
        let definition_context = self.add(format!(
            "PRODUCT_DEFINITION_CONTEXT('part definition',{context},'design')"
        ));
        let definition = self.add(format!(
            "PRODUCT_DEFINITION('design','',{formation},{definition_context})"
        ));
        let shape = self.add(format!("PRODUCT_DEFINITION_SHAPE('','',{definition})"));

        let millimetre = self.add("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )");
        let radian = self.add("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )");
        let steradian = self.add("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )");
        let uncertainty = self.add(format!(
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),{millimetre},'distance_accuracy_value','confusion accuracy')"
        ));
        let geometry = self.add(format!(
            "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({uncertainty})) GLOBAL_UNIT_ASSIGNED_CONTEXT(({millimetre},{radian},{steradian})) REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY') )"
        ));

        let origin = self.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let mut items = vec![origin];
        let mut styled = Vec::new();
        for solid in solids {
            let id = solid.write(self);
            items.push(id);
            styled.push(self.color(id, solid.color()));
        }
        let list = |ids: &[Id]| ids.iter().map(Id::to_string).collect::<Vec<_>>().join(",");
        let representation = self.add(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION({label},({}),{geometry})",
            list(&items)
        ));
        self.add(format!(
            "SHAPE_DEFINITION_REPRESENTATION({shape},{representation})"
        ));
        self.add(format!(
            "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),{geometry})",
            list(&styled)
        ));

        let mut text = String::new();
        text.push_str("ISO-10303-21;\nHEADER;\n");
        text.push_str("FILE_DESCRIPTION(('TronicCAD board'),'2;1');\n");
        text.push_str(&format!(
            "FILE_NAME({label},{},(''),(''),'TronicCAD','TronicCAD','');\n",
            encode_string(timestamp)
        ));
        text.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n");
        text.push_str("ENDSEC;\nDATA;\n");
        for (index, line) in self.lines.iter().enumerate() {
            text.push_str(&format!("#{}={};\n", index + 1, line));
        }
        text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        text
    }

    fn color(&mut self, item: Id, color: [u8; 3]) -> Id {
        let [r, g, b] = color.map(|c| real(f64::from(c) / 255.0));
        let colour = self.add(format!("COLOUR_RGB('',{r},{g},{b})"));
        let fill_colour = self.add(format!("FILL_AREA_STYLE_COLOUR('',{colour})"));
        let fill = self.add(format!("FILL_AREA_STYLE('',({fill_colour}))"));
        let surface_fill = self.add(format!("SURFACE_STYLE_FILL_AREA({fill})"));
        let side = self.add(format!("SURFACE_SIDE_STYLE('',({surface_fill}))"));
        let usage = self.add(format!("SURFACE_STYLE_USAGE(.BOTH.,{side})"));
        let assignment = self.add(format!("PRESENTATION_STYLE_ASSIGNMENT(({usage}))"));
        self.add(format!("STYLED_ITEM('color',({assignment}),{item})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_keep_their_point() {
        assert_eq!(real(1.0), "1.");
        assert_eq!(real(-0.0), "0.");
        assert_eq!(real(1.6), "1.6");
        assert_eq!(real(-12.345678), "-12.345678");
        assert_eq!(real(0.1234567891), "0.1234567891");
        assert_eq!(real(1e-13), "0.");
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(encode_string("R1"), "'R1'");
        assert_eq!(encode_string("it's"), "'it''s'");
        assert_eq!(encode_string("a\\b"), "'a\\\\b'");
        assert_eq!(encode_string("Ü-Platine"), "'\\X2\\00DC\\X0\\-Platine'");
        assert_eq!(encode_string("µΩ"), "'\\X2\\00B503A9\\X0\\'");
    }
}
