//! KiCad's S-expressions: lists of atoms and quoted strings.
//!
//! The reader is strict about structure and limited in depth and size, since
//! it reads files from elsewhere.

use thiserror::Error;

/// Deeper nesting than any KiCad file uses.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Sexpr {
    /// A bare word or number, or a quoted string with its escapes resolved.
    Atom(String),
    List(Vec<Sexpr>),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseError {
    #[error("unexpected end of file")]
    UnexpectedEnd,
    #[error("unexpected ')' at byte {0}")]
    UnexpectedClose(usize),
    #[error("nesting too deep at byte {0}")]
    TooDeep(usize),
    #[error("text after the expression at byte {0}")]
    TrailingText(usize),
}

impl Sexpr {
    /// The first atom of a list: its keyword, such as `symbol` or `pad`.
    pub fn head(&self) -> Option<&str> {
        match self {
            Sexpr::List(items) => match items.first() {
                Some(Sexpr::Atom(name)) => Some(name),
                _ => None,
            },
            Sexpr::Atom(_) => None,
        }
    }

    pub fn atom(&self) -> Option<&str> {
        match self {
            Sexpr::Atom(value) => Some(value),
            Sexpr::List(_) => None,
        }
    }

    /// Everything after the keyword.
    pub fn args(&self) -> &[Sexpr] {
        match self {
            Sexpr::List(items) if !items.is_empty() => &items[1..],
            _ => &[],
        }
    }

    /// The n-th argument as text.
    pub fn arg(&self, index: usize) -> Option<&str> {
        self.args().get(index).and_then(Sexpr::atom)
    }

    /// The n-th argument as a number.
    pub fn number(&self, index: usize) -> Option<f64> {
        self.arg(index).and_then(|text| text.parse().ok())
    }

    /// Child lists with this keyword.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Sexpr> + 'a {
        self.args()
            .iter()
            .filter(move |item| item.head() == Some(name))
    }

    pub fn child(&self, name: &str) -> Option<&Sexpr> {
        self.args().iter().find(|item| item.head() == Some(name))
    }

    /// Whether a bare flag such as `hide` is among the arguments, or the child
    /// `(name yes)` is set.
    pub fn flag(&self, name: &str) -> bool {
        self.args().iter().any(|item| item.atom() == Some(name))
            || self
                .child(name)
                .is_some_and(|child| child.arg(0) != Some("no"))
    }
}

/// Reads one expression, such as a whole `.kicad_sym` file.
pub fn parse(text: &str) -> Result<Sexpr, ParseError> {
    let bytes = text.as_bytes();
    let mut position = 0;
    let value = read(bytes, &mut position, 0)?;
    skip_space(bytes, &mut position);
    if position < bytes.len() {
        return Err(ParseError::TrailingText(position));
    }
    Ok(value)
}

fn skip_space(bytes: &[u8], position: &mut usize) {
    while *position < bytes.len() && bytes[*position].is_ascii_whitespace() {
        *position += 1;
    }
}

fn read(bytes: &[u8], position: &mut usize, depth: usize) -> Result<Sexpr, ParseError> {
    skip_space(bytes, position);
    let Some(&byte) = bytes.get(*position) else {
        return Err(ParseError::UnexpectedEnd);
    };
    match byte {
        b'(' => {
            if depth >= MAX_DEPTH {
                return Err(ParseError::TooDeep(*position));
            }
            *position += 1;
            let mut items = Vec::new();
            loop {
                skip_space(bytes, position);
                match bytes.get(*position) {
                    None => return Err(ParseError::UnexpectedEnd),
                    Some(b')') => {
                        *position += 1;
                        return Ok(Sexpr::List(items));
                    }
                    Some(_) => items.push(read(bytes, position, depth + 1)?),
                }
            }
        }
        b')' => Err(ParseError::UnexpectedClose(*position)),
        b'"' => {
            *position += 1;
            let mut value = Vec::new();
            loop {
                match bytes.get(*position) {
                    None => return Err(ParseError::UnexpectedEnd),
                    Some(b'"') => {
                        *position += 1;
                        break;
                    }
                    Some(b'\\') => {
                        let escaped = bytes.get(*position + 1).ok_or(ParseError::UnexpectedEnd)?;
                        value.push(match escaped {
                            b'n' => b'\n',
                            b't' => b'\t',
                            other => *other,
                        });
                        *position += 2;
                    }
                    Some(other) => {
                        value.push(*other);
                        *position += 1;
                    }
                }
            }
            Ok(Sexpr::Atom(String::from_utf8_lossy(&value).into_owned()))
        }
        _ => {
            let start = *position;
            while *position < bytes.len()
                && !bytes[*position].is_ascii_whitespace()
                && !matches!(bytes[*position], b'(' | b')' | b'"')
            {
                *position += 1;
            }
            Ok(Sexpr::Atom(
                String::from_utf8_lossy(&bytes[start..*position]).into_owned(),
            ))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_lists_atoms_and_quoted_strings() {
        let value = parse(
            r#"(pad "1" smd roundrect (at -0.9 0) (layers "F.Cu" "F.Mask") (name "a \"b\"\\c"))"#,
        )
        .unwrap();
        assert_eq!(value.head(), Some("pad"));
        assert_eq!(value.arg(0), Some("1"));
        assert_eq!(value.child("at").unwrap().number(0), Some(-0.9));
        assert_eq!(value.child("name").unwrap().arg(0), Some(r#"a "b"\c"#));
        assert_eq!(value.children("layers").count(), 1);
    }

    #[test]
    fn flags_are_bare_words_or_yes() {
        let old = parse("(pin (hide) hide)").unwrap();
        assert!(old.flag("hide"));
        assert!(parse("(pin (hide yes))").unwrap().flag("hide"));
        assert!(!parse("(pin (hide no))").unwrap().flag("hide"));
    }

    #[test]
    fn broken_input_is_an_error_not_a_panic() {
        assert_eq!(parse("(a (b)"), Err(ParseError::UnexpectedEnd));
        assert_eq!(parse(")"), Err(ParseError::UnexpectedClose(0)));
        assert_eq!(parse("(a) (b)"), Err(ParseError::TrailingText(4)));
        assert_eq!(parse("(a \"x"), Err(ParseError::UnexpectedEnd));
        let deep = format!("{}{}", "(".repeat(100), ")".repeat(100));
        assert!(matches!(parse(&deep), Err(ParseError::TooDeep(_))));
        assert_eq!(parse(""), Err(ParseError::UnexpectedEnd));
    }
}
