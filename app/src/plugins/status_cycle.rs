//! StatusCycler, after Nightcord `src/nightcordplugins/statusCycler` (GPL-3.0-or-later): your custom status goes
//! through your own phrases in turn.

/// The phrase for the `step`th change, skipping empty rows.
pub(crate) fn pick(phrases: &[String], step: usize) -> Option<&str> {
    let filled: Vec<&str> = phrases.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    filled.get(step % filled.len().max(1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_round_the_phrases_and_skips_empty_rows() {
        let phrases = ["un".to_owned(), "  ".to_owned(), "deux".to_owned()];
        assert_eq!(pick(&phrases, 0), Some("un"));
        assert_eq!(pick(&phrases, 1), Some("deux"));
        assert_eq!(pick(&phrases, 2), Some("un"));
        assert_eq!(pick(&[], 0), None);
    }
}
