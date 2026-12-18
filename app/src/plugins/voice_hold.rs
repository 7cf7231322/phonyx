//! AntiMoveDeco, after Nightcord `src/nightcordplugins/antiMoveDeco` (GPL-3.0-or-later): stays in the voice channel
//! you chose when someone moves or disconnects you, from a button in the user panel.

/// The most rejoins in one go, so two people cannot fight over it for ever.
const LIMIT: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Nothing,
    Rejoin,
    /// Stop holding.
    Release,
}

/// What a click on the plugin's button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Click {
    Release,
    Hold,
    /// Say there is no server voice channel to stay in.
    NotInVoice,
}

pub(crate) fn click(holding: bool, in_voice: bool) -> Click {
    match (holding, in_voice) {
        (true, _) => Click::Release,
        (false, false) => Click::NotInVoice,
        (false, true) => Click::Hold,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Hold {
    pub guild: u64,
    pub channel: u64,
    rejoins: u8,
    /// The connection that was in the held channel.
    session: Option<String>,
}

impl Hold {
    pub(crate) fn new(guild: u64, channel: u64) -> Self {
        Self {
            guild,
            channel,
            rejoins: 0,
            session: None,
        }
    }

    /// Your voice state now says `now`. `was_here` is whether this window was still in the held channel: leaving or
    /// moving by your own hand changes that before the server says so.
    pub(crate) fn observe(&mut self, was_here: bool, now: Option<u64>, session: &str) -> Next {
        if now == Some(self.channel) {
            self.session = Some(session.to_owned());
            return Next::Nothing;
        }
        if self.session.as_deref().is_some_and(|ours| ours != session) {
            return Next::Release;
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
    fn the_button_holds_in_any_server_voice_channel() {
        assert_eq!(click(false, true), Click::Hold);
        assert_eq!(click(false, false), Click::NotInVoice);
    }

    #[test]
    fn the_button_always_lets_go() {
        assert_eq!(click(true, true), Click::Release);
        assert_eq!(click(true, false), Click::Release);
    }

    #[test]
    fn comes_back_when_moved_or_disconnected() {
        let mut hold = Hold::new(1, 10);
        assert_eq!(hold.observe(true, Some(10), "pc"), Next::Nothing);
        assert_eq!(hold.observe(true, Some(11), "pc"), Next::Rejoin);
        assert_eq!(hold.observe(true, None, "pc"), Next::Rejoin);
    }

    #[test]
    fn lets_go_when_you_leave_yourself() {
        assert_eq!(Hold::new(1, 10).observe(false, None, "pc"), Next::Release);
        assert_eq!(
            Hold::new(1, 10).observe(false, Some(11), "pc"),
            Next::Release
        );
    }

    #[test]
    fn lets_go_when_another_device_takes_the_call() {
        let mut hold = Hold::new(1, 10);
        assert_eq!(hold.observe(true, Some(10), "pc"), Next::Nothing);
        assert_eq!(hold.observe(true, Some(11), "phone"), Next::Release);
    }

    #[test]
    fn gives_up_after_a_few_rounds() {
        let mut hold = Hold::new(1, 10);
        for _ in 0..LIMIT {
            assert_eq!(hold.observe(true, None, "pc"), Next::Rejoin);
        }
        assert_eq!(hold.observe(true, None, "pc"), Next::Release);
    }
}
