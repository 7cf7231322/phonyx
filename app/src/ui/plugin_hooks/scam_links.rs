//! ScamLinkDetector hook (`app/src/plugins/scam_links.rs`): warns about a listed link in an arriving message.

use super::super::Root;
use crate::net::{Request, ServiceBody};
use crate::plugins::scam_links::{LIST_URL, first_listed, parse_list};
use gpui::Context;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const ID: &str = "ScamLinkDetector";
const KEY: &str = "phonix-scam-list";

static LIST: Mutex<Option<Arc<HashSet<String>>>> = Mutex::new(None);
static REQUESTED: AtomicBool = AtomicBool::new(false);

fn list() -> Option<Arc<HashSet<String>>> {
    LIST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

impl Root {
    /// A `MESSAGE_CREATE`. The list is fetched on the first one and checked from then on.
    pub(in crate::ui) fn scam_links_message(&mut self, data: &Value, cx: &mut Context<Self>) {
        if crate::plugins::bypassed() || !crate::plugins::on(ID) {
            return;
        }
        let Some(list) = list() else {
            if !REQUESTED.swap(true, Ordering::Relaxed) {
                let _ = self.requests.send(Request::PluginService {
                    key: KEY.to_owned(),
                    method: reqwest::Method::GET,
                    url: LIST_URL.to_owned(),
                    bearer: None,
                    body: ServiceBody::None,
                    exchange: false,
                });
            }
            return;
        };
        let me = self.stores.current_user.as_ref().map(|user| user.id.to_string());
        if data["author"]["id"].as_str() == me.as_deref() {
            return;
        }
        let content = data["content"].as_str().unwrap_or("");
        if let Some(domain) = first_listed(content, &list) {
            crate::plugins::note(ID);
            let author = data["author"]["username"].as_str().unwrap_or("?");
            self.put_app_toast(
                format!("Attention : {author} a envoyé un lien signalé comme arnaque ({domain})."),
                false,
                cx,
            );
        }
    }

    pub(in crate::ui) fn scam_links_fetched(&mut self, key: &str, body: &Value) -> bool {
        if key != KEY {
            return false;
        }
        match body["body"].as_str() {
            Some(text) if body["ok"].as_bool() == Some(true) => {
                *LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(parse_list(text)));
            }
            _ => REQUESTED.store(false, Ordering::Relaxed),
        }
        true
    }
}
