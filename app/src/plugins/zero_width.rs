//! ZeroWidthSanitizer, after Illegalcord `src/illegalcordplugins/ZeroWidthSanitizer` (GPL-3.0-or-later): removes
//! invisible characters, which can mark who copied a text, from what you send. Unlike the original it keeps the
//! joiners that emoji sequences and Arabic-script words need.

fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{206A}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

/// Whether the invisible `c` does a visible job between these two characters.
fn needed(c: char, before: Option<char>, after: Option<char>) -> bool {
    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    let arabic = |c| matches!(c, '\u{0600}'..='\u{06FF}');
    let pictograph = |c: char| !invisible(c) && (c >= '\u{2190}');
    match c {
        '\u{200C}' => arabic(before) && arabic(after),
        '\u{200D}' => pictograph(before) && pictograph(after),
        _ => false,
    }
}

/// `text` without its invisible characters.
pub(crate) fn sanitize(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| {
            !invisible(c)
                || needed(c, i.checked_sub(1).map(|j| chars[j]), chars.get(i + 1).copied())
        })
        .map(|(_, &c)| c)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_tracking_characters() {
        assert_eq!(sanitize("he\u{200B}ll\u{FEFF}o\u{2060} \u{00AD}you\u{202E}"), "hello you");
        assert_eq!(sanitize("a\u{200D}b\u{200C}c"), "abc");
    }

    #[test]
    fn keeps_emoji_sequences_whole() {
        let family = "👨\u{200D}👩\u{200D}👧 ok";
        assert_eq!(sanitize(family), family);
        let flag = "🏳\u{FE0F}\u{200D}🌈";
        assert_eq!(sanitize(flag), flag);
    }

    #[test]
    fn keeps_the_non_joiner_inside_arabic_script() {
        let word = "می\u{200C}روم";
        assert_eq!(sanitize(word), word);
    }
}
