//! ScamLinkDetector, after Illegalcord `src/illegalcordplugins/scamLinkDetector` (GPL-3.0-or-later): tells you when
//! a message links a site on the Discord-AntiScam list. It only warns.

use std::collections::HashSet;

/// The public list, one domain a line.
pub(crate) const LIST_URL: &str = "https://raw.githubusercontent.com/Discord-AntiScam/scam-links/main/list.txt";

/// The list's domains, lower case.
pub(crate) fn parse_list(text: &str) -> HashSet<String> {
    text.lines()
        .map(|line| line.trim().to_ascii_lowercase())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// The host a word of a message links to, if it links one.
fn host(word: &str) -> Option<String> {
    let rest = word.split_once("://").map_or(word, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?;
    let host = host.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase();
    host.contains('.').then_some(host)
}

/// The first linked domain of `content` that is on `list`, or under a domain on it.
pub(crate) fn first_listed(content: &str, list: &HashSet<String>) -> Option<String> {
    content
        .split(|c: char| c.is_whitespace() || "<>()[]|\"'`".contains(c))
        .filter_map(host)
        .find(|host| {
            let mut domain = host.as_str();
            loop {
                if list.contains(domain) {
                    return true;
                }
                match domain.split_once('.') {
                    Some((_, parent)) if parent.contains('.') => domain = parent,
                    _ => return false,
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> HashSet<String> {
        parse_list("# comment\nEvil.com\r\n\nsteam-gift.ru\n")
    }

    #[test]
    fn reads_one_domain_a_line() {
        assert_eq!(list().len(), 2);
        assert!(list().contains("evil.com"));
    }

    #[test]
    fn finds_a_listed_link_however_it_is_written() {
        let list = list();
        for content in [
            "go https://evil.com/nitro?x=1 now",
            "free: WWW.EVIL.COM.",
            "[discord.com](https://login.evil.com/a)",
            "<http://user@steam-gift.ru:8080#x>",
        ] {
            assert!(first_listed(content, &list).is_some(), "{content}");
        }
    }

    #[test]
    fn leaves_other_links_alone() {
        let list = list();
        for content in ["https://notevil.com", "https://evil.com.example.org", "evil dot com", "file.ru"] {
            assert_eq!(first_listed(content, &list), None, "{content}");
        }
    }
}
