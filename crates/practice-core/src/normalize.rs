//! Name normalization shared by tags, attribute values and import cleanup.

/// Canonical form used for uniqueness and duplicate detection:
/// lowercase, curly quotes folded to straight, whitespace collapsed and trimmed.
pub fn normalize_name(s: &str) -> String {
    let folded: String = s
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' | '`' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            _ => c,
        })
        .collect();
    folded
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Looser key for spotting near-duplicates: also drops punctuation entirely,
/// so "Jack o'Diamonds" and "Jack o Diamonds" collide.
pub fn loose_key(s: &str) -> String {
    normalize_name(s)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_case_quotes_and_spaces() {
        assert_eq!(normalize_name("  CAGED "), "caged");
        assert_eq!(
            normalize_name("Jack o\u{2019}Diamonds"),
            normalize_name("Jack o'diamonds")
        );
        assert_eq!(normalize_name("Boogie  Woogie In c"), "boogie woogie in c");
    }

    #[test]
    fn loose_key_drops_punctuation() {
        assert_eq!(loose_key("Baby, Let Me"), loose_key("baby let me"));
    }
}
