//! AntiMoveDeco hook (`app/src/plugins/voice_hold.rs`).

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::plugins;
use crate::plugins::voice_hold::{Hold, Next};
use dc_state::{Id, permissions};
use gpui::Context;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard};

const ID: &str = "AntiMoveDeco";

static HOLD: Mutex<Option<Hold>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<Hold>> {
    HOLD.lock().unwrap_or_else(|e| e.into_inner())
}

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

impl Root {
    fn may_move_here(&self, guild: Id, channel: Id) -> bool {
        let found = self
            .stores
            .guild(guild)
            .and_then(|known| known.channels.iter().find(|c| c.id == channel));
        found.is_some_and(|c| self.my_permission(guild, Some(c), permissions::MOVE_MEMBERS))
    }

    pub(in crate::ui) fn with_anti_move_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if !matches!(target, Target::AccountPanel) || !on() {
            return items;
        }
        let holding = held().is_some();
        let offered = self.call.as_ref().is_some_and(|call| {
            call.guild != 0 && self.may_move_here(call.guild, call.channel)
        });
        if holding || offered {
            items.push(Entry::Row(
                Row::new(Act::PluginAntiMove, "Rester dans ce salon vocal").check(holding),
            ));
        }
        items
    }

    pub(in crate::ui) fn toggle_anti_move(&mut self, cx: &mut Context<Self>) {
        let mut hold = held();
        if hold.take().is_none() {
            *hold = self
                .call
                .as_ref()
                .filter(|call| call.guild != 0)
                .map(|call| Hold::new(call.guild, call.channel));
            plugins::note(ID);
        }
        cx.notify();
    }

    /// Before a `VOICE_STATE_UPDATE` is applied: whether this window is still in the held channel.
    pub(in crate::ui) fn anti_move_was_here(&self) -> bool {
        held().as_ref().is_some_and(|hold| {
            self.call
                .as_ref()
                .is_some_and(|call| call.channel == hold.channel)
        })
    }

    pub(in crate::ui) fn anti_move_voice_state(
        &mut self,
        data: &Value,
        was_here: bool,
        cx: &mut Context<Self>,
    ) {
        if !on() {
            held().take();
            return;
        }
        let id = |key: &str| data[key].as_str().and_then(|id| id.parse::<Id>().ok());
        let Some(me) = self.stores.current_user.as_ref().map(|user| user.id) else {
            return;
        };
        if id("user_id") != Some(me) {
            return;
        }
        let mut slot = held();
        let Some(hold) = slot.as_mut() else {
            return;
        };
        if id("guild_id") != Some(hold.guild) {
            return;
        }
        let (guild, channel) = (hold.guild, hold.channel);
        let session = data["session_id"].as_str().unwrap_or("");
        match hold.observe(was_here, id("channel_id"), session) {
            Next::Nothing => {}
            Next::Release => *slot = None,
            Next::Rejoin => {
                drop(slot);
                if self.may_move_here(guild, channel) {
                    self.join_voice(guild, channel, cx);
                }
            }
        }
    }
}
