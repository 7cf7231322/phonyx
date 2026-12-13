//! ScreenShareAlert hook (`app/src/plugins/share_watch.rs`).

use super::super::Root;
use crate::plugins;
use crate::plugins::share_watch::Watch;
use dc_state::Id;
use gpui::Context;
use serde_json::Value;
use std::sync::{LazyLock, Mutex};

const ID: &str = "ScreenShareAlert";

static WATCH: LazyLock<Mutex<Watch>> = LazyLock::new(Default::default);

impl Root {
    /// After a `VOICE_STATE_UPDATE`.
    pub(in crate::ui) fn share_alert_voice_state(&mut self, data: &Value, cx: &mut Context<Self>) {
        if plugins::bypassed() || !plugins::on(ID) {
            return;
        }
        let Some(user) = data["user_id"].as_str().and_then(|id| id.parse::<Id>().ok()) else {
            return;
        };
        if self.stores.current_user.as_ref().map(|me| me.id) == Some(user) {
            return;
        }
        let channel = data["channel_id"].as_str().and_then(|id| id.parse::<Id>().ok());
        let with_you = channel.is_some() && channel == self.call.as_ref().map(|call| call.channel);
        let streaming = data["self_stream"].as_bool() == Some(true);
        let started = WATCH
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .started(user, with_you, streaming);
        if started {
            plugins::note(ID);
            let name = self
                .stores
                .users
                .get(&user)
                .map_or_else(|| "Quelqu'un".to_owned(), |user| user.username.clone());
            self.put_app_toast(format!("{name} partage son écran."), true, cx);
        }
    }
}
