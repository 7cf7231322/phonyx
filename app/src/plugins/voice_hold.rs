//! AntiMoveDeco, after Nightcord `src/nightcordplugins/antiMoveDeco` (GPL-3.0-or-later): stays in the voice channel
//! you chose when someone moves or disconnects you. Unlike the original, only where you may move members yourself:
//! it is no way round a server's moderators.

/// The most rejoins in one go, so two people cannot fight over it for ever.
const LIMIT: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Nothing,
    Rejoin,
    /// Stop holding.
    Release,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hold {
    pub guild: u64,
    pub channel: u64,
    rejoins: u8,
}

impl Hold {
    pub(crate) fn new(guild: u64, channel: u64) -> Self {
        Self { guild, channel, rejoins: 0 }
    }

    /// Your voice state now says `now`. `was_here` is whether this window was still in the held channel: leaving or
    /// moving by your own hand changes that before the server says so.
    pub(crate) fn observe(&mut self, was_here: bool, now: Option<u64>) -> Next {
        if now == Some(self.channel) {
            return Next::Nothing;
        }
        if !was_here || self.rejoins >= LIMIT {
            return Next::Release;
        }
        self.rejoins += 1;
        Next::Rejoin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_when_moved_or_disconnected() {
        let mut hold = Hold::new(1, 10);
        assert_eq!(hold.observe(true, Some(10)), Next::Nothing);
        assert_eq!(hold.observe(true, Some(11)), Next::Rejoin);
        assert_eq!(hold.observe(true, None), Next::Rejoin);
    }

    #[test]
    fn lets_go_when_you_leave_yourself() {
        assert_eq!(Hold::new(1, 10).observe(false, None), Next::Release);
        assert_eq!(Hold::new(1, 10).observe(false, Some(11)), Next::Release);
    }

    #[test]
    fn gives_up_after_a_few_rounds() {
        let mut hold = Hold::new(1, 10);
        for _ in 0..LIMIT {
            assert_eq!(hold.observe(true, None), Next::Rejoin);
        }
        assert_eq!(hold.observe(true, None), Next::Release);
    }
}
