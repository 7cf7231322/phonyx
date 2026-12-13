//! HypeSquadChanger, after Nightcord `src/nightcordplugins/hypeSquadChanger` (GPL-3.0-or-later): choose or leave your
//! HypeSquad house from your account panel's menu.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::net::Request;
use crate::plugins;
use gpui::Context;
use serde_json::{Value, json};

const ID: &str = "HypeSquadChanger";
const KEY: &str = "phonyx-hypesquad";
const HOUSES: [(Act, &str); 4] = [
    (Act::PluginHouseBravery, "HypeSquad : Bravery"),
    (Act::PluginHouseBrilliance, "HypeSquad : Brilliance"),
    (Act::PluginHouseBalance, "HypeSquad : Balance"),
    (Act::PluginHouseLeave, "Quitter la HypeSquad"),
];

impl Root {
    pub(in crate::ui) fn with_hypesquad_rows(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if matches!(target, Target::AccountPanel) && !plugins::bypassed() && plugins::on(ID) {
            for (act, label) in HOUSES {
                items.push(Entry::Row(Row::new(act, label)));
            }
        }
        items
    }

    /// Joins house 1, 2 or 3, or leaves with 0.
    pub(in crate::ui) fn set_hypesquad(&mut self, house: u8, _cx: &mut Context<Self>) {
        plugins::note(ID);
        let (method, body) = if house == 0 {
            (reqwest::Method::DELETE, None)
        } else {
            (reqwest::Method::POST, Some(json!({ "house_id": house })))
        };
        let _ = self.requests.send(Request::Rest {
            key: Some(KEY.to_owned()),
            method,
            route: "/hypesquad/online".to_owned(),
            body,
        });
    }

    /// Discord's answer. Returns whether `key` was this plugin's.
    pub(in crate::ui) fn hypesquad_fetched(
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
            "Maison HypeSquad mise à jour."
        } else {
            "Discord a refusé le changement de maison."
        };
        self.put_app_toast(note.to_owned(), ok, cx);
        true
    }
}
