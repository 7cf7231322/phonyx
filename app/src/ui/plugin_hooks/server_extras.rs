//! BoostCounts and ClanSwitcher, after Illegalcord's plugins of those names (GPL-3.0-or-later): a server's boosts in
//! its menu, and wearing its tag from there.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::net::Request;
use crate::plugins;
use dc_state::Id;
use gpui::{ClipboardItem, Context};
use serde_json::{Value, json};

const BOOSTS: &str = "BoostCounts";
const CLAN: &str = "ClanSwitcher";
const KEY: &str = "phonyx-clan";

fn on(id: &str) -> bool {
    !plugins::bypassed() && plugins::on(id)
}

impl Root {
    fn boost_line(&self, guild: Id) -> Option<String> {
        let guild = self.stores.guild(guild)?;
        Some(format!(
            "Boosts : {} (niveau {})",
            guild.premium_subscription_count, guild.premium_tier
        ))
    }

    pub(in crate::ui) fn with_server_extra_rows(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        let Target::Guild(guild) = target else {
            return items;
        };
        if on(BOOSTS)
            && let Some(line) = self.boost_line(guild)
        {
            items.push(Entry::Row(Row::new(Act::PluginBoostCount, line)));
        }
        if on(CLAN) {
            items.push(Entry::Row(Row::new(
                Act::PluginWearTag,
                "Porter le tag de ce serveur",
            )));
        }
        items
    }

    pub(in crate::ui) fn copy_boost_count(&mut self, target: Target, cx: &mut Context<Self>) {
        if let Target::Guild(guild) = target
            && let Some(line) = self.boost_line(guild)
        {
            plugins::note(BOOSTS);
            cx.write_to_clipboard(ClipboardItem::new_string(line));
        }
    }

    pub(in crate::ui) fn wear_server_tag(&mut self, target: Target) {
        let Target::Guild(guild) = target else {
            return;
        };
        plugins::note(CLAN);
        let _ = self.requests.send(Request::Rest {
            key: Some(KEY.to_owned()),
            method: reqwest::Method::PUT,
            route: "/users/@me/clan".to_owned(),
            body: Some(json!({
                "identity_guild_id": guild.to_string(),
                "identity_enabled": true,
            })),
        });
    }

    /// Discord's answer. Returns whether `key` was this plugin's.
    pub(in crate::ui) fn clan_fetched(
        &mut self,
        key: &str,
        body: &Value,
        cx: &mut Context<Self>,
    ) -> bool {
        if key != KEY {
            return false;
        }
        let ok = body["ok"].as_bool() == Some(true);
        let note = if ok {
            "Tag du serveur activé."
        } else {
            "Discord a refusé ce tag (le serveur n'en a peut-être pas)."
        };
        self.put_app_toast(note.to_owned(), ok, cx);
        true
    }
}
