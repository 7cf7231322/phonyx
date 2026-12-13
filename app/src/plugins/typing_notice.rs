//! TypingFriends, after Illegalcord's plugin of that name (GPL-3.0-or-later): says when a friend starts writing to
//! you in a private conversation you are not looking at.

use std::collections::HashMap;

/// Seconds before the same friend is announced again.
const QUIET: u64 = 60;

/// When each friend was last announced.
#[derive(Default)]
pub(crate) struct Notices {
    last: HashMap<u64, u64>,
}

impl Notices {
    /// Whether to announce `user` at `now` (seconds).
    pub(crate) fn due(&mut self, user: u64, now: u64) -> bool {
        if self.last.get(&user).is_some_and(|last| now < last + QUIET) {
            return false;
        }
        self.last.insert(user, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announces_once_a_minute_for_each_friend() {
        let mut notices = Notices::default();
        assert!(notices.due(1, 100));
        assert!(!notices.due(1, 110));
        assert!(notices.due(2, 110));
        assert!(notices.due(1, 160));
    }
}
