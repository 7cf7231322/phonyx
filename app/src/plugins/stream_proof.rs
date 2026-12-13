//! StreamProof, after Nightcord `src/nightcordplugins/streamProof` (GPL-3.0-or-later): while on, message text and
//! media are covered until clicked, so a screen share does not show them.

use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Proof {
    /// Switched on with the composer button.
    manual: bool,
    /// Switched on by a running stream (the `autoEnableWithStream` setting).
    streaming: bool,
    revealed: HashSet<u64>,
}

impl Proof {
    pub(crate) fn active(&self) -> bool {
        self.manual || self.streaming
    }

    /// The composer button: covers everything, or uncovers it whichever way it was switched on.
    pub(crate) fn toggle(&mut self) {
        if self.active() {
            self.manual = false;
            self.streaming = false;
            self.revealed.clear();
        } else {
            self.manual = true;
        }
    }

    pub(crate) fn set_streaming(&mut self, on: bool) {
        self.streaming = on;
        if !self.active() {
            self.revealed.clear();
        }
    }

    pub(crate) fn reveal(&mut self, message: u64) {
        if self.active() {
            self.revealed.insert(message);
        }
    }

    pub(crate) fn covers(&self, message: u64) -> bool {
        self.active() && !self.revealed.contains(&message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_every_message_while_on_until_it_is_clicked() {
        let mut proof = Proof::default();
        assert!(!proof.covers(1));
        proof.toggle();
        assert!(proof.covers(1) && proof.covers(2));
        proof.reveal(1);
        assert!(!proof.covers(1));
        assert!(proof.covers(2));
    }

    #[test]
    fn turning_it_off_forgets_what_was_revealed() {
        let mut proof = Proof::default();
        proof.toggle();
        proof.reveal(1);
        proof.toggle();
        assert!(!proof.covers(1) && !proof.covers(2));
        proof.toggle();
        assert!(proof.covers(1));
    }

    #[test]
    fn a_stream_switches_it_on_and_off() {
        let mut proof = Proof::default();
        proof.set_streaming(true);
        assert!(proof.active());
        proof.set_streaming(false);
        assert!(!proof.active());
    }

    #[test]
    fn the_button_turns_a_stream_cover_off() {
        let mut proof = Proof::default();
        proof.set_streaming(true);
        proof.toggle();
        assert!(!proof.active());
    }
}
