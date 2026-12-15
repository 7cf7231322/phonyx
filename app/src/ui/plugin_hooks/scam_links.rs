//! ScamLinkDetector hook (`app/src/plugins/scam_links.rs`): warns about a listed link in an arriving message.

use super::super::Root;
use crate::net::{Request, ServiceBody};
use crate::plugins::scam_links::{LIST_URL, first_listed, parse_list};
use gpui::Context;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const ID: &str = "ScamLinkDetector";
const KEY: &str = "phonix-scam-list";

static LIST: Mutex<Option<Arc<HashSet<String>>>> = Mutex::new(None);
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Messages that arrived before the list did: author id, author name and text. The oldest go first past [`MAX_PENDING`].
static PENDING: Mutex<VecDeque<(String, String, String)>> = Mutex::new(VecDeque::new());
const MAX_PENDING: usize = 50;

fn list() -> Option<Arc<HashSet<String>>> {
    LIST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

impl Root {
    /// A `MESSAGE_CREATE`. The list is fetched on the first one and checked from then on.
    pub(in crate::ui) fn scam_links_message(&mut self, data: &Value, cx: &mut Context<Self>) {
        if crate::plugins::bypassed() || !crate::plugins::on(ID) {
            return;
        }
        let me = self.stores.current_user.as_ref().map(|user| user.id.to_string());
        let Some(list) = list() else {
            if data["author"]["id"].as_str() != me.as_deref() {
                let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
                while pending.len() >= MAX_PENDING {
                    pending.pop_front();
                }
                pending.push_back((
                    data["author"]["id"].as_str().unwrap_or("").to_owned(),
                    data["author"]["username"].as_str().unwrap_or("?").to_owned(),
                    data["content"].as_str().unwrap_or("").to_owned(),
                ));
            }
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
        // Normally empty: the fetch answer scans what was held. Anything left (plugin toggled mid-load) goes first.
        self.scam_links_scan_pending(&list, cx);
        if data["author"]["id"].as_str() == me.as_deref() {
            return;
        }
        let content = data["content"].as_str().unwrap_or("");
        let author = data["author"]["username"].as_str().unwrap_or("?");
        self.scam_links_scan(author, content, &list, cx);
    }

    fn scam_links_scan(
        &mut self,
        author: &str,
        content: &str,
        list: &HashSet<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(domain) = first_listed(content, list) {
            crate::plugins::note(ID);
            self.put_app_toast(
                format!("Attention : {author} a envoyé un lien signalé comme arnaque ({domain})."),
                false,
                cx,
            );
        }
    }

    pub(in crate::ui) fn scam_links_fetched(
        &mut self,
        key: &str,
        body: &Value,
        cx: &mut Context<Self>,
    ) -> bool {
        if key != KEY {
            return false;
        }
        match body["body"].as_str() {
            Some(text) if body["ok"].as_bool() == Some(true) => {
                let list = Arc::new(parse_list(text));
                *LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(list.clone());
                // The list is here: scan what arrived while it loaded, now rather than at the next message.
                self.scam_links_scan_pending(&list, cx);
            }
            _ => REQUESTED.store(false, Ordering::Relaxed),
        }
        true
    }

    /// Scans the messages held back while the list was loading, oldest first.
    fn scam_links_scan_pending(&mut self, list: &HashSet<String>, cx: &mut Context<Self>) {
        let me = self.stores.current_user.as_ref().map(|user| user.id.to_string());
        let held: Vec<(String, String, String)> = PENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        if crate::plugins::bypassed() || !crate::plugins::on(ID) {
            return;
        }
        for (author_id, author, content) in held {
            if Some(author_id.as_str()) != me.as_deref() {
                self.scam_links_scan(&author, &content, list, cx);
            }
        }
    }
}
