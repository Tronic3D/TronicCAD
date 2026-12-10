//! The SVG-like paths of EasyEDA (`M x y L x y A rx ry rot large sweep x y Z`).

/// Corner points of a path in file units; arcs become short straight pieces.
/// `None` if the path cannot be read.
pub(crate) fn points(path: &str) -> Option<Vec<[f64; 2]>> {
    let mut tokens = Tokens::new(path);
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut command = None;
    while let Some(token) = tokens.peek() {
        if let Some(letter) = token.chars().next().filter(char::is_ascii_alphabetic) {
            command = Some(letter.to_ascii_uppercase());
            tokens.next();
            if command == Some('Z') {
                continue;
            }
        }
        match command? {
            'M' | 'L' => {
                let x = tokens.number()?;
                let y = tokens.number()?;
                out.push([x, y]);
            }
            'A' => {
                let radius = tokens.number()?;
                let _ry = tokens.number()?;
                let _rotation = tokens.number()?;
                let large = tokens.number()? != 0.0;
                let sweep = tokens.number()? != 0.0;
                let end = [tokens.number()?, tokens.number()?];
                let start = *out.last()?;
                out.extend(arc(start, end, radius, large, sweep).into_iter().skip(1));
            }
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Points along a circular arc from `start` to `end`, both included, by the
/// rules of SVG. A radius too small for the two ends is enlarged, as SVG does.
pub(crate) fn arc(
    start: [f64; 2],
    end: [f64; 2],
    radius: f64,
    large: bool,
    sweep: bool,
) -> Vec<[f64; 2]> {
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-9 || !radius.is_finite() || radius <= 0.0 {
        return vec![start, end];
    }
    let radius = radius.max(chord / 2.0);
    let middle = [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0];
    let offset = (radius * radius - chord * chord / 4.0).max(0.0).sqrt();
    // The centre lies on the perpendicular of the chord; the flags choose the side.
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let centre = [
        middle[0] - sign * offset * dy / chord,
        middle[1] + sign * offset * dx / chord,
    ];
    let a0 = (start[1] - centre[1]).atan2(start[0] - centre[0]);
    let a1 = (end[1] - centre[1]).atan2(end[0] - centre[0]);
    let mut delta = a1 - a0;
    let full = std::f64::consts::TAU;
    if sweep && delta < 0.0 {
        delta += full;
    } else if !sweep && delta > 0.0 {
        delta -= full;
    }
    // About ten degrees per piece.
    let steps = ((delta.abs() / full * 36.0).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(steps + 1);
    for step in 0..steps {
        let a = a0 + delta * step as f64 / steps as f64;
        out.push([centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]);
    }
    out.push(end);
    out
}

/// A full circle as a closed ring of points (the first is not repeated).
pub(crate) fn circle(centre: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    (0..36)
        .map(|step| {
            let a = std::f64::consts::TAU * f64::from(step) / 36.0;
            [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
        })
        .collect()
}

/// Space- and comma-separated tokens; a letter glued to a number is split off.
struct Tokens {
    items: Vec<String>,
    at: usize,
}

impl Tokens {
    fn new(path: &str) -> Self {
        let mut items = Vec::new();
        let mut current = String::new();
        for c in path.chars() {
            if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
                if !current.is_empty() {
                    items.push(std::mem::take(&mut current));
                }
                items.push(c.to_string());
            } else if c == ' ' || c == ',' || c == '\n' || c == '\t' {
                if !current.is_empty() {
                    items.push(std::mem::take(&mut current));
                }
            } else {
                current.push(c);
            }
        }
        if !current.is_empty() {
            items.push(current);
        }
        Self { items, at: 0 }
    }

    fn peek(&self) -> Option<&str> {
        self.items.get(self.at).map(String::as_str)
    }

    fn next(&mut self) {
        self.at += 1;
    }

    fn number(&mut self) -> Option<f64> {
        let value = self.peek()?.parse::<f64>().ok().filter(|v| v.is_finite())?;
        self.at += 1;
        Some(value)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_closed_shapes_are_read() {
        let p = points("M4055.118,3068.898L4055.118,3088.583L4077.559,3088.583Z").unwrap();
        assert_eq!(
            p,
            vec![
                [4055.118, 3068.898],
                [4055.118, 3088.583],
                [4077.559, 3088.583]
            ]
        );
        assert!(points("M 1 2 Q 3 4").is_none());
        assert!(points("").is_none());
    }

    #[test]
    fn a_quarter_arc_keeps_its_radius_and_ends() {
        // A rounded corner of a board outline, as EasyEDA writes it.
        let p = points("M 4000 2911.418 A 9.8425 9.8425 0 0 1 4009.843 2901.576").unwrap();
        assert_eq!(p.first(), Some(&[4000.0, 2911.418]));
        assert_eq!(p.last(), Some(&[4009.843, 2901.576]));
        let centre = [4009.843, 2911.418];
        for q in &p {
            let r = ((q[0] - centre[0]).powi(2) + (q[1] - centre[1]).powi(2)).sqrt();
            assert!((r - 9.8425).abs() < 0.01, "{q:?} at {r}");
        }
        // A quarter turn in pieces of about ten degrees.
        assert!((10..=12).contains(&p.len()), "{}", p.len());
    }
}
