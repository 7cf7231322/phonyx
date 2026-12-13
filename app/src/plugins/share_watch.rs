//! ScreenShareAlert, after Illegalcord's plugin of that name (GPL-3.0-or-later): says when someone in your voice
//! channel starts sharing their screen.

use std::collections::HashSet;

/// Who was already sharing.
#[derive(Default)]
pub(crate) struct Watch {
    sharing: HashSet<u64>,
}

impl Watch {
    /// A voice state of `user`. Whether it is a share that just started where you are.
    pub(crate) fn started(&mut self, user: u64, with_you: bool, streaming: bool) -> bool {
        if streaming && with_you {
            self.sharing.insert(user)
        } else {
            self.sharing.remove(&user);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_each_new_share_once() {
        let mut watch = Watch::default();
        assert!(watch.started(1, true, true));
        assert!(!watch.started(1, true, true));
        assert!(!watch.started(1, true, false));
        assert!(watch.started(1, true, true));
    }

    #[test]
    fn keeps_quiet_about_other_channels() {
        let mut watch = Watch::default();
        assert!(!watch.started(2, false, true));
        assert!(watch.started(2, true, true));
    }
}
