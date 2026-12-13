//! AutoUnmute hook (`app/src/plugins/auto_unmute.rs`).

use super::super::Root;
use super::super::member_actions::member_patch;
use crate::plugins::auto_unmute::{Fix, SelfVoice, decide};
use dc_state::{Id, permissions};
use serde_json::{Value, json};
use std::sync::Mutex;

const ID: &str = "AutoUnmute";
/// The most lifts asked for in one run of the app.
const LIMIT: u8 = 5;
static LIFTS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The last lift asked for, so a repeated voice state does not ask again.
static ASKED: Mutex<Option<(Id, Fix)>> = Mutex::new(None);

fn id_of(value: &Value) -> Option<Id> {
    value.as_str()?.parse().ok()
}

impl Root {
    /// After a `VOICE_STATE_UPDATE`: lifts a server mute or deafen on this account.
    pub(in crate::ui) fn auto_unmute_voice_state(&mut self, data: &Value) {
        if crate::plugins::bypassed() || !crate::plugins::on(ID) {
            return;
        }
        let Some(me) = self.stores.current_user.as_ref().map(|user| user.id) else {
            return;
        };
        if id_of(&data["user_id"]) != Some(me) {
            return;
        }
        let Some(guild) = id_of(&data["guild_id"]) else {
            return;
        };
        let channel = id_of(&data["channel_id"]).and_then(|id| {
            self.stores
                .guild(guild)?
                .channels
                .iter()
                .find(|channel| channel.id == id)
        });
        let flag = |key: &str| data[key].as_bool() == Some(true);
        let state = SelfVoice {
            in_guild_channel: channel.is_some(),
            mute: flag("mute"),
            self_mute: flag("self_mute"),
            deaf: flag("deaf"),
            self_deaf: flag("self_deaf"),
        };
        let may = |bit| channel.is_some_and(|c| self.my_permission(guild, Some(c), bit));
        let fix = decide(
            state,
            may(permissions::MUTE_MEMBERS),
            may(permissions::DEAFEN_MEMBERS),
        );
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if fix == Fix::default() {
            *asked = None;
            return;
        }
        if *asked == Some((guild, fix)) {
            return;
        }
        *asked = Some((guild, fix));
        if LIFTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= LIMIT {
            LIFTS.store(LIMIT, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        crate::plugins::note(ID);
        if fix.unmute {
            let _ = self.requests.send(member_patch(guild, me, "mute", json!(false)));
        }
        if fix.undeafen {
            let _ = self.requests.send(member_patch(guild, me, "deaf", json!(false)));
        }
    }
}
