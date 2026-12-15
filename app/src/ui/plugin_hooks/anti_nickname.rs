//! AntiNickname hook (`app/src/plugins/nickname_keeper.rs`).

use super::super::Root;
use crate::net::Request;
use crate::plugins::nickname_keeper::Keeper;
use crate::plugins::{self};
use dc_state::{Id, permissions};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

const ID: &str = "AntiNickname";

static KEEPER: LazyLock<Mutex<Keeper>> = LazyLock::new(Default::default);

/// The account the keeper's nicknames belong to.
static ACCOUNT: Mutex<Option<Id>> = Mutex::new(None);

/// Forgets every kept nickname and retry count (the plugin was turned off, or the account changed).
pub(in crate::ui) fn reset_keeper() {
    KEEPER.lock().unwrap_or_else(|e| e.into_inner()).reset();
}

fn own_update(data: &Value, me: Id) -> Option<Id> {
    let user = data["user"]["id"].as_str().or_else(|| data["user_id"].as_str())?;
    if user.parse::<Id>().ok()? != me {
        return None;
    }
    data["guild_id"].as_str()?.parse().ok()
}

impl Root {
    /// Before a `GUILD_MEMBER_UPDATE` is applied: this account's nickname in that server as it was.
    pub(in crate::ui) fn nickname_before(&self, data: &Value) -> Option<Option<String>> {
        if plugins::bypassed() || !plugins::on(ID) {
            // Off: whatever was kept is stale by the time it is turned on again.
            reset_keeper();
            return None;
        }
        let me = self.stores.current_user.as_ref()?.id;
        {
            let mut account = ACCOUNT.lock().unwrap_or_else(|e| e.into_inner());
            if *account != Some(me) {
                *account = Some(me);
                reset_keeper();
            }
        }
        // Servers no longer in the list were left or removed.
        KEEPER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|kept| self.stores.guilds.iter().any(|guild| guild.id == kept));
        let guild = own_update(data, me)?;
        let member = self.stores.my_members_by_guild.get(&guild)?;
        Some(member["nick"].as_str().map(str::to_owned))
    }

    /// A `GUILD_DELETE`: that server's kept nickname goes at once (an outage, `unavailable`, keeps it).
    pub(in crate::ui) fn anti_nickname_guild_deleted(&self, data: &Value) {
        if data["unavailable"] == true {
            return;
        }
        let Some(guild) = data["id"].as_str().and_then(|id| id.parse::<Id>().ok()) else {
            return;
        };
        KEEPER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|kept| guild != kept);
    }

    /// Each frame (cheap: acts only when the plugins' state changed): the plugin turned off forgets what it kept.
    pub(in crate::ui) fn anti_nickname_frame(&self) {
        static SEEN: AtomicU64 = AtomicU64::new(u64::MAX);
        let revision = plugins::revision();
        if SEEN.swap(revision, Ordering::Relaxed) == revision {
            return;
        }
        if plugins::bypassed() || !plugins::on(ID) {
            reset_keeper();
        }
    }

    /// After it: puts the earlier nickname back, where this account may change its own.
    pub(in crate::ui) fn anti_nickname_update(&mut self, data: &Value, before: Option<String>) {
        let Some(me) = self.stores.current_user.as_ref().map(|user| user.id) else {
            return;
        };
        let Some(guild) = own_update(data, me) else {
            return;
        };
        if !self.my_permission(guild, None, permissions::CHANGE_NICKNAME) {
            return;
        }
        let after = data["nick"].as_str();
        let restore = KEEPER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .changed(guild, before.as_deref(), after);
        if let Some(nick) = restore {
            plugins::note(ID);
            let _ = self.requests.send(Request::Rest {
                key: None,
                method: reqwest::Method::PATCH,
                route: format!("/guilds/{guild}/members/@me"),
                body: Some(json!({ "nick": nick })),
            });
        }
    }
}
