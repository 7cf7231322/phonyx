//! NoCaps, after Nightcord `src/nightcordplugins/noCaps` (GPL-3.0-or-later): a message typed mostly in capitals is
//! sent in lower case. Links, custom emoji, mentions and code are left as typed.

use std::borrow::Cow;

/// Common short forms that stay in capitals.
const ACRONYMS: &[&str] = &[
    "GG", "LOL", "AFK", "OMG", "LMAO", "WIP", "BRB", "IDK", "TBH", "IMO", "BTW", "FYI", "GGWP", "MVP", "RIP", "DM",
    "PM", "WTF", "EZ", "IRL", "FR", "MDR", "PTDR",
];
/// The share of capital letters from which a message counts as shouted, in percent.
const THRESHOLD: usize = 60;
const MIN_LETTERS: usize = 4;

/// `text` as it is sent.
/// Whether a word keeps its own case: a link, a custom emoji or mention, a common short form.
fn kept(word: &str) -> bool {
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
    word.contains("://") || word.contains('<') || ACRONYMS.contains(&bare)
}

pub(crate) fn calm(text: &str) -> Cow<'_, str> {
    // Only the words that could change say whether the message is shouted.
    let typed = || {
        text.split_whitespace()
            .filter(|word| !word.contains("://") && !word.contains('<'))
            .flat_map(str::chars)
    };
    let letters = typed().filter(|c| c.is_alphabetic()).count();
    let capitals = typed().filter(|c| c.is_uppercase()).count();
    if text.contains('`') || letters < MIN_LETTERS || capitals * 100 < letters * THRESHOLD {
        return Cow::Borrowed(text);
    }
    let lowered = text
        .split_inclusive(char::is_whitespace)
        .map(|word| {
            if kept(word) {
                word.to_owned()
            } else {
                word.to_lowercase()
            }
        })
        .collect();
    Cow::Owned(lowered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowers_a_shouted_message() {
        assert_eq!(calm("ARRÊTE DE CRIER"), "arrête de crier");
    }

    #[test]
    fn leaves_ordinary_and_tiny_messages() {
        assert_eq!(calm("Bonjour Alex"), "Bonjour Alex");
        assert_eq!(calm("OK!"), "OK!");
    }

    #[test]
    fn keeps_acronyms_links_emoji_and_code() {
        assert_eq!(calm("MDR TROP DRÔLE"), "MDR trop drôle");
        assert_eq!(
            calm("REGARDE https://x.example/AbC <:PogU:123> VITE"),
            "regarde https://x.example/AbC <:PogU:123> vite"
        );
        assert_eq!(calm("LANCE `LS -LA` MAINTENANT"), "LANCE `LS -LA` MAINTENANT");
    }
}
