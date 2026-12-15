//! AntiNickname, after Nightcord `src/nightcordplugins/antiNickname` (GPL-3.0-or-later): puts back the server
//! nickname you had when it is changed. Turn it off to change your nickname yourself.

use std::collections::HashMap;

/// The most times one server's nickname is put back in a session, so it cannot turn into a tug of war.
const LIMIT: u8 = 5;

/// The nickname to keep in each server, and how often it was put back.
#[derive(Default)]
pub(crate) struct Keeper {
    kept: HashMap<u64, (Option<String>, u8)>,
}

impl Keeper {
    /// Forgets every kept nickname and every retry count.
    pub(crate) fn reset(&mut self) {
        self.kept.clear();
    }

    /// Forgets every server that `keep` turns down.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(u64) -> bool) {
        self.kept.retain(|guild, _| keep(*guild));
    }

    /// The nickname of `guild` went from `before` to `after`. `Some` asks for the nickname to put back, itself
    /// `None` for no nickname.
    pub(crate) fn changed(
        &mut self,
        guild: u64,
        before: Option<&str>,
        after: Option<&str>,
    ) -> Option<Option<String>> {
        // A member update about something else (roles, avatar) carries the same nickname.
        if before == after {
            return None;
        }
        let (kept, times) = self
            .kept
            .entry(guild)
            .or_insert_with(|| (before.map(str::to_owned), 0));
        if kept.as_deref() == after || *times >= LIMIT {
            return None;
        }
        *times += 1;
        Some(kept.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_back_the_nickname_you_had() {
        let mut keeper = Keeper::default();
        assert_eq!(keeper.changed(1, Some("Alex"), Some("Clown")), Some(Some("Alex".to_owned())));
        assert_eq!(keeper.changed(1, Some("Clown"), Some("Alex")), None);
        assert_eq!(keeper.changed(2, None, Some("Clown")), Some(None));
    }

    #[test]
    fn reset_drops_the_old_nickname() {
        let mut keeper = Keeper::default();
        assert_eq!(keeper.changed(1, Some("Alex"), Some("Clown")), Some(Some("Alex".to_owned())));
        keeper.reset();
        assert_eq!(keeper.changed(1, Some("Sam"), Some("Clown")), Some(Some("Sam".to_owned())));
    }

    #[test]
    fn ignores_updates_that_leave_it_alone() {
        let mut keeper = Keeper::default();
        assert_eq!(keeper.changed(1, Some("Alex"), Some("Alex")), None);
        assert_eq!(keeper.changed(1, None, None), None);
    }

    #[test]
    fn gives_up_after_a_few_rounds() {
        let mut keeper = Keeper::default();
        for _ in 0..LIMIT {
            assert!(keeper.changed(1, Some("Alex"), Some("Clown")).is_some());
        }
        assert_eq!(keeper.changed(1, Some("Alex"), Some("Clown")), None);
    }
}
