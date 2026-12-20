//! A tiny template engine for the status.
//!
//! - `{name}` — variable value; unknown variables are left as-is (so typos show).
//! - `[ ... ]` — optional part: dropped if any variable inside is empty
//!   (an empty string or a counter equal to 0). Sections can be nested.
//! - `{name|form1|form2|form3}` — number with the right word form:
//!   two forms use English rules (1 map, 2 maps), three forms use
//!   Slavic rules (1 смерть, 3 смерті, 5 смертей).
//! - `{{`, `}}`, `[[`, `]]` — literal braces/brackets.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Var {
    pub text: String,
    /// `false` — the value counts as "empty" for optional sections.
    pub present: bool,
}

impl Var {
    pub fn text(s: impl Into<String>) -> Self {
        let text = s.into();
        let present = !text.trim().is_empty();
        Self { text, present }
    }
    pub fn opt(s: Option<impl Into<String>>) -> Self {
        s.map_or_else(|| Self::text(""), Self::text)
    }
    pub fn count(n: u32) -> Self {
        Self { text: n.to_string(), present: n > 0 }
    }
}

pub type Vars = HashMap<&'static str, Var>;

pub fn render(tpl: &str, vars: &Vars) -> String {
    let chars: Vec<char> = tpl.chars().collect();
    let (text, _, _) = render_seq(&chars, 0, vars, false);
    tidy(&text)
}

/// Renders to the end, or to `]` if `in_section`. Returns (text, position after, all variables present).
fn render_seq(c: &[char], mut i: usize, vars: &Vars, in_section: bool) -> (String, usize, bool) {
    let mut out = String::new();
    let mut all_present = true;
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        match ch {
            '{' | '}' | '[' | ']' if next == Some(ch) => {
                out.push(ch);
                i += 2;
            }
            '{' => {
                let Some(len) = c[i + 1..].iter().position(|&x| x == '}') else {
                    out.extend(&c[i..]);
                    break;
                };
                let name: String = c[i + 1..i + 1 + len].iter().collect();
                let mut parts = name.split('|');
                let key = parts.next().unwrap_or("").trim();
                let forms: Vec<&str> = parts.collect();
                match vars.get(key) {
                    Some(v) => {
                        out.push_str(&with_plural(&v.text, &forms));
                        all_present &= v.present;
                    }
                    None => {
                        out.push('{');
                        out.push_str(&name);
                        out.push('}');
                    }
                }
                i += len + 2;
            }
            '[' => {
                let (inner, after, present) = render_seq(c, i + 1, vars, true);
                if present {
                    out.push_str(&inner);
                }
                i = after;
            }
            ']' if in_section => return (out, i + 1, all_present),
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    (out, i, all_present)
}

fn with_plural(text: &str, forms: &[&str]) -> String {
    let Ok(n) = text.trim().parse::<u64>() else { return text.to_string() };
    let form = match forms {
        [] => return text.to_string(),
        [one, many] => if n == 1 { one } else { many },
        [one, few, many, ..] => {
            let (d, dd) = (n % 10, n % 100);
            if d == 1 && dd != 11 {
                one
            } else if (2..=4).contains(&d) && !(12..=14).contains(&dd) {
                few
            } else {
                many
            }
        }
        [only] => only,
    };
    format!("{text} {form}")
}

/// Collapses extra whitespace left behind by dropped sections.
fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        let mut v = Vars::new();
        v.insert("zone", Var::text("Domicile"));
        v.insert("deaths", Var::count(0));
        v.insert("maps", Var::count(3));
        v.insert("afk", Var::text(""));
        v
    }

    #[test]
    fn placeholders_and_sections() {
        let v = vars();
        assert_eq!(render("{zone}[ · ☠ {deaths}]", &v), "Domicile");
        assert_eq!(render("{zone}[ · {maps} мап]", &v), "Domicile · 3 мап");
        assert_eq!(render("[{afk} · ]{zone}", &v), "Domicile");
        assert_eq!(render("{deaths} смертей", &v), "0 смертей");
        assert_eq!(render("{nope}", &v), "{nope}");
        assert_eq!(render("{{zone}} [[x]]", &v), "{zone} [x]");
        assert_eq!(render("{zone}[ ({maps}[ ☠{deaths}])]", &v), "Domicile (3)");
        assert_eq!(render("{maps|мапа|мапи|мап}", &v), "3 мапи");
        assert_eq!(render("{deaths|смерть|смерті|смертей}", &v), "0 смертей");
        assert_eq!(render("{maps|map|maps}", &v), "3 maps");
    }
}
