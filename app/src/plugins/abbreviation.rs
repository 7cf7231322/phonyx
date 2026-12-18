//! Native rewrite of Nightcord's Abbreviation pre-send plugin.

pub(crate) fn replace(
    content: &str,
    entries: &[(String, String)],
    exact: bool,
    case_sensitive: bool,
) -> String {
    let matching = |candidate: &str, abbreviation: &str| {
        if case_sensitive {
            candidate == abbreviation
        } else {
            candidate.to_lowercase() == abbreviation.to_lowercase()
        }
    };
    if exact {
        return entries
            .iter()
            .find(|(abbreviation, _)| matching(content.trim(), abbreviation))
            .map_or_else(|| content.to_owned(), |(_, phrase)| phrase.clone());
    }
    let mut output = String::with_capacity(content.len());
    let mut word = String::new();
    for character in content.chars() {
        if character.is_whitespace() {
            append_word(&mut output, &word, entries, &matching);
            word.clear();
            output.push(character);
        } else {
            word.push(character);
        }
    }
    append_word(&mut output, &word, entries, &matching);
    output
}

fn append_word(
    output: &mut String,
    word: &str,
    entries: &[(String, String)],
    matching: &impl Fn(&str, &str) -> bool,
) {
    if let Some((_, phrase)) = entries
        .iter()
        .find(|(abbreviation, _)| matching(word, abbreviation))
    {
        output.push_str(phrase);
    } else {
        output.push_str(word);
    }
}

#[cfg(test)]
mod tests {
    use super::replace;

    #[test]
    fn expands_words_preserving_whitespace_and_case_setting() {
        let entries = vec![("mdr".to_owned(), "mort de rire".to_owned())];
        assert_eq!(
            replace("MDR  mdr!\nmdr", &entries, false, false),
            "mort de rire  mdr!\nmort de rire"
        );
        assert_eq!(replace("MDR", &entries, false, true), "MDR");
        assert_eq!(replace("  MDR  ", &entries, true, false), "mort de rire");
    }
}
