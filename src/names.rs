//! Item names put together the way the game does it in each language.
//!
//! A magic, rare, superior or low-quality item's name is made of pieces (affixes and the base
//! name). The game's strings give, per language, a format for them (`MagicFormat`, `RareFormat`,
//! `HiqualityFormat`, `LowqualityFormat` in ui.json) that sets the word order, e.g. French
//! `a0n1:%1 %0 %2` (base, prefix, suffix) or Chinese `%2%0%1` (no spaces). The leading
//! `a<i>n<j>` directives say that piece i agrees with the noun j: in languages with grammatical
//! gender an adjective comes in every form (`[ms]schlechter[fs]schlechte[ns]schlechtes[pl]schlechte`)
//! and a noun carries its gender (`[fs]хватка`); the form whose tag matches the noun's is used.

use crate::tables::clean;

/// The grammatical forms of a string: `(tag, text)` pairs; one form with an empty tag when it has none.
pub fn forms(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let (mut rest, mut tag) = (raw, String::new());
    loop {
        let next = find_tag(rest);
        let text = next.as_ref().map_or(rest, |(start, _, _)| &rest[..*start]);
        if !text.trim().is_empty() {
            out.push((tag, clean(text)));
        }
        let Some((_, end, t)) = next else { break };
        tag = t;
        rest = &rest[end..];
    }
    if out.is_empty() {
        out.push((String::new(), String::new()));
    }
    out
}

/// The next `[xx]` form tag (1–3 lower-case ASCII letters): its start, its end and the tag.
fn find_tag(s: &str) -> Option<(usize, usize, String)> {
    let mut from = 0;
    while let Some(i) = s[from..].find('[') {
        let start = from + i;
        if let Some(len) = s[start + 1..].find(']') {
            let inner = &s[start + 1..start + 1 + len];
            if (1..=3).contains(&inner.len()) && inner.bytes().all(|b| b.is_ascii_lowercase()) {
                return Some((start, start + len + 2, inner.to_string()));
            }
        }
        from = start + 1;
    }
    None
}

/// The form of `forms` that agrees with a noun of gender `tag`.
fn agree<'a>(forms: &'a [(String, String)], tag: &str) -> &'a str {
    let pick = |t: &str| forms.iter().find(|(f, _)| f == t).map(|(_, text)| text.as_str());
    // Plural nouns are tagged pl (or nl) in some languages, mp / fp in others.
    let alt: &[&str] = match tag {
        "pl" | "nl" => &["mp", "pl", "nl"],
        "mp" | "fp" => &["pl", "nl"],
        _ => &[],
    };
    pick(tag).or_else(|| alt.iter().find_map(|t| pick(t))).unwrap_or_else(|| forms.first().map_or("", |(_, text)| text.as_str()))
}

/// Puts the pieces (raw strings, `None` for a missing one) into a format string of the game.
pub fn compose(format: &str, pieces: &[Option<&str>]) -> String {
    let (directives, template) = match format.split_once(':') {
        Some((d, t)) if !d.is_empty() && d.bytes().all(|b| b.is_ascii_alphanumeric()) => (d, t),
        _ => ("", format),
    };
    let forms: Vec<Vec<(String, String)>> = pieces.iter().map(|p| p.map(forms).unwrap_or_default()).collect();
    // Piece -> the piece whose gender it takes.
    let mut agrees = vec![None; pieces.len()];
    let d = directives.as_bytes();
    for w in d.windows(4) {
        if let [b'a', a, b'n', n] = w {
            let (a, n) = ((a - b'0') as usize, (n - b'0') as usize);
            if a < agrees.len() && n < pieces.len() {
                agrees[a] = Some(n);
            }
        }
    }
    let gender = |n: usize| forms[n].first().map_or("", |(t, _)| t.as_str());
    let text = |i: usize| -> String {
        let t = match agrees[i] {
            Some(n) => agree(&forms[i], gender(n)),
            None => forms[i].first().map_or("", |(_, t)| t.as_str()),
        };
        // A piece ending in a dash makes a compound with the next one (German "Sturmwind -" + "Klinge").
        match t.strip_suffix('-') {
            Some(stem) => format!("{}-{GLUE}", stem.trim_end()),
            None => t.to_string(),
        }
    };
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if let Some(i) = chars.peek().and_then(|d| d.to_digit(10)) {
                chars.next();
                if (i as usize) < pieces.len() {
                    out.push_str(&text(i as usize));
                }
                continue;
            }
        }
        out.push(c);
    }
    // A missing piece leaves its spaces behind.
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out.replace(&format!("{GLUE} "), "").replace(GLUE, "")
}

/// Marks the end of a compound's first part until the spaces are settled.
const GLUE: char = '\u{1}';

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_forms() {
        assert_eq!(forms("plain"), vec![(String::new(), "plain".to_string())]);
        assert_eq!(forms("[fs]хватка"), vec![("fs".to_string(), "хватка".to_string())]);
        let f = forms("[ms]schlechter[fs]schlechte[ns]schlechtes[pl]schlechte");
        assert_eq!(f.len(), 4);
        assert_eq!(f[2], ("ns".to_string(), "schlechtes".to_string()));
    }

    #[test]
    fn english_keeps_its_order() {
        assert_eq!(compose("%0 %1 %2", &[Some("Sturdy"), Some("Ring"), Some("of the Fox")]), "Sturdy Ring of the Fox");
        assert_eq!(compose("%0 %1 %2", &[None, Some("Ring"), Some("of the Fox")]), "Ring of the Fox");
        assert_eq!(compose("%0 %1", &[Some("Doom"), Some("Grip")]), "Doom Grip");
    }

    #[test]
    fn adjectives_agree_with_the_noun() {
        let rare = compose("a0n1:%0 %1", &[Some("[ms]роковой[fs]роковая[ns]роковое[pl]роковые"), Some("[fs]хватка")]);
        assert_eq!(rare, "роковая хватка");
        let fr = compose("a0n1:%1 %0 %2", &[Some("[ms]endommagé[fs]endommagée[mp]endommagés[fp]endommagées"), Some("[fs]Armure"), None]);
        assert_eq!(fr, "Armure endommagée");
        // A plural noun takes the masculine plural where the language has no plain plural.
        let pl = compose("a0n1:%1 %0", &[Some("[ms]craquelé[mp]craquelés[fs]craquelée[fp]craquelées"), Some("[pl]Bottes")]);
        assert_eq!(pl, "Bottes craquelés");
    }

    #[test]
    fn compounds() {
        assert_eq!(compose("a0n1:%0 %1", &[Some("Sturmwind -"), Some("Klinge")]), "Sturmwind-Klinge");
        assert_eq!(compose("a0n1:%0 %1", &[Some("Pest -"), None]), "Pest-");
    }

    #[test]
    fn languages_without_spaces() {
        assert_eq!(compose("%2%0%1", &[Some("坚固的"), Some("戒指"), Some("狐狸之")]), "狐狸之坚固的戒指");
    }
}
