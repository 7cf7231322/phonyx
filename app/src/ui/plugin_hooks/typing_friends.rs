//! TypingFriends hook (`app/src/plugins/typing_notice.rs`).

use super::super::Root;
use crate::plugins;
use crate::plugins::typing_notice::Notices;
use dc_state::{Id, RELATIONSHIP_FRIEND};
use gpui::Context;
use serde_json::Value;
use std::sync::{LazyLock, Mutex};

const ID: &str = "TypingFriends";

static NOTICES: LazyLock<Mutex<Notices>> = LazyLock::new(Default::default);

impl Root {
    /// A `TYPING_START`.
    pub(in crate::ui) fn typing_friends_start(&mut self, data: &Value, cx: &mut Context<Self>) {
        if plugins::bypassed() || !plugins::on(ID) || !data["guild_id"].is_null() {
            return;
        }
        let id = |key: &str| data[key].as_str().and_then(|id| id.parse::<Id>().ok());
        let (Some(user), Some(channel)) = (id("user_id"), id("channel_id")) else {
            return;
        };
        if self.channel == Some(channel)
            || self.stores.relationships.get(&user) != Some(&RELATIONSHIP_FRIEND)
        {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let due = NOTICES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .due(user, now);
        if due {
            plugins::note(ID);
            let name = self
                .stores
                .users
                .get(&user)
                .map_or_else(|| "Un ami".to_owned(), |user| user.username.clone());
            self.put_app_toast(format!("{name} est en train de t'écrire."), true, cx);
        }
    }
}
