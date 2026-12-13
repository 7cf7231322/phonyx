//! AutoUnmute, after Nightcord `src/nightcordplugins/autoUnmute` (GPL-3.0-or-later): lifts a server mute or deafen
//! on your own account, only where you hold the permission that would let you do it by hand.

/// Your own voice state as the gateway sent it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelfVoice {
    pub in_guild_channel: bool,
    pub mute: bool,
    pub self_mute: bool,
    pub deaf: bool,
    pub self_deaf: bool,
}

/// What to lift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fix {
    pub unmute: bool,
    pub undeafen: bool,
}

pub(crate) fn decide(state: SelfVoice, can_mute: bool, can_deafen: bool) -> Fix {
    if !state.in_guild_channel {
        return Fix::default();
    }
    Fix {
        unmute: can_mute && state.mute && !state.self_mute,
        undeafen: can_deafen && state.deaf && !state.self_deaf,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MUTED: SelfVoice = SelfVoice {
        in_guild_channel: true,
        mute: true,
        self_mute: false,
        deaf: true,
        self_deaf: false,
    };

    #[test]
    fn lifts_a_server_mute_and_deafen_you_may_lift() {
        assert_eq!(decide(MUTED, true, true), Fix { unmute: true, undeafen: true });
    }

    #[test]
    fn does_nothing_without_the_permission() {
        assert_eq!(decide(MUTED, false, false), Fix::default());
        assert_eq!(decide(MUTED, true, false), Fix { unmute: true, undeafen: false });
    }

    #[test]
    fn leaves_your_own_mute_alone() {
        let own = SelfVoice { self_mute: true, self_deaf: true, ..MUTED };
        assert_eq!(decide(own, true, true), Fix::default());
    }

    #[test]
    fn does_nothing_outside_a_server_voice_channel() {
        let dm = SelfVoice { in_guild_channel: false, ..MUTED };
        assert_eq!(decide(dm, true, true), Fix::default());
    }
}
