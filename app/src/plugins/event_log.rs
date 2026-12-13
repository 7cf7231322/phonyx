//! EventLogs, after Nightcord `src/nightcordplugins/eventLogs` (GPL-3.0-or-later): a journal of what happened around
//! you, kept on this PC.

use std::collections::VecDeque;

/// The most entries the window shows.
pub(crate) const KEPT: usize = 200;

#[derive(Default)]
pub(crate) struct Journal {
    /// Newest first: the time and what happened.
    entries: VecDeque<(String, String)>,
}

impl Journal {
    /// Adds an entry, unless it says exactly what the last one said.
    pub(crate) fn add(&mut self, time: &str, what: &str) -> Option<String> {
        let what = what.replace(['\r', '\n'], " ");
        if self.entries.front().is_some_and(|(_, last)| *last == what) {
            return None;
        }
        let line = format!("{time}  {what}");
        self.entries.push_front((time.to_owned(), what));
        self.entries.truncate(KEPT);
        Some(line)
    }

    pub(crate) fn newest_first(&self) -> impl Iterator<Item = String> + '_ {
        self.entries.iter().map(|(time, what)| format!("{time}  {what}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_first_and_skips_a_repeat() {
        let mut journal = Journal::default();
        assert_eq!(journal.add("10:00", "a"), Some("10:00  a".to_owned()));
        assert_eq!(journal.add("10:01", "a"), None);
        journal.add("10:02", "b");
        assert_eq!(journal.newest_first().collect::<Vec<_>>(), ["10:02  b", "10:00  a"]);
    }

    #[test]
    fn stays_bounded_and_on_one_line() {
        let mut journal = Journal::default();
        for i in 0..KEPT + 10 {
            journal.add("t", &format!("{i}"));
        }
        assert_eq!(journal.newest_first().count(), KEPT);
        assert_eq!(journal.add("t", "x\ny"), Some("t  x y".to_owned()));
    }
}
