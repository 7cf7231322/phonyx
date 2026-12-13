//! The heading each plugin is listed under in Phonyx's plugin list, read from its tags.

/// Declared in the order the list shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Category {
    Messages,
    Voice,
    Look,
    Media,
    People,
    Notifications,
    Privacy,
    Fun,
    Tools,
}

impl Category {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Messages => "Messages",
            Self::Voice => "Vocal et appels",
            Self::Look => "Apparence",
            Self::Media => "Émojis et médias",
            Self::People => "Serveurs et amis",
            Self::Notifications => "Notifications",
            Self::Privacy => "Confidentialité",
            Self::Fun => "Fun",
            Self::Tools => "Outils",
        }
    }
}

/// The category of a plugin with these tag labels.
pub(crate) fn of(tags: &[&str]) -> Category {
    /// Looked for in this order: the first group one of the plugin's tags belongs to names it.
    const ORDER: &[(Category, &[&str])] = &[
        (Category::Fun, &["Fun"]),
        (Category::Privacy, &["Privacy"]),
        (Category::Voice, &["Voice"]),
        (Category::Notifications, &["Notifications"]),
        (Category::Media, &["Emotes", "Media"]),
        (Category::Look, &["Appearance", "Customisation"]),
        (Category::Messages, &["Chat", "Commands", "Reactions"]),
        (Category::People, &["Servers", "Roles", "Friends"]),
    ];
    ORDER
        .iter()
        .find(|(_, group)| group.iter().any(|tag| tags.contains(tag)))
        .map_or(Category::Tools, |(category, _)| *category)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_telling_tag_wins() {
        assert_eq!(of(&["Chat", "Utility"]), Category::Messages);
        assert_eq!(of(&["Utility", "Voice", "Chat"]), Category::Voice);
        assert_eq!(of(&["Appearance", "Commands"]), Category::Look);
        assert_eq!(of(&["Emotes", "Appearance", "Chat"]), Category::Media);
        assert_eq!(of(&["Fun", "Voice"]), Category::Fun);
        assert_eq!(of(&["Chat", "Privacy"]), Category::Privacy);
        assert_eq!(of(&["Servers", "Utility"]), Category::People);
    }

    #[test]
    fn anything_else_is_a_tool() {
        assert_eq!(of(&["Developers", "Utility"]), Category::Tools);
        assert_eq!(of(&[]), Category::Tools);
    }
}
