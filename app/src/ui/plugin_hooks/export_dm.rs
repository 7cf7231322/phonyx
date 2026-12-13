//! ExportDM, after Nightcord `src/nightcordplugins/exportDM` (GPL-3.0-or-later): a whole private conversation
//! saved as text in Downloads, paged back with the same request the client uses for history.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::net::Request;
use crate::plugins::conversation_export::file_name;
use crate::plugins::export_messages::free_path;
use dc_state::Id;
use gpui::Context;
use serde_json::Value;
use std::sync::Mutex;

const ID: &str = "ExportDM";
const KEY: &str = "phonix-export:";
const PAGE: usize = 100;

/// The conversation being exported and its messages so far, newest first.
static RUNNING: Mutex<Option<(Id, Vec<Value>)>> = Mutex::new(None);

fn page(channel: Id, before: Option<&str>) -> Request {
    let before = before.map_or_else(String::new, |id| format!("&before={id}"));
    Request::Rest {
        key: Some(format!("{KEY}{channel}")),
        method: reqwest::Method::GET,
        route: format!("/channels/{channel}/messages?limit={PAGE}{before}"),
        body: None,
    }
}

/// The text file of `messages`, given newest first as the service answers, written oldest first.
fn transcript(messages: &[Value]) -> String {
    let mut text = String::new();
    for message in messages.iter().rev() {
        let author = message["author"]["global_name"]
            .as_str()
            .or_else(|| message["author"]["username"].as_str())
            .unwrap_or("?");
        let time = message["timestamp"].as_str().unwrap_or("");
        let content = message["content"].as_str().unwrap_or("");
        text.push_str(&format!("[{time}] {author}: {content}\n"));
        for attachment in message["attachments"].as_array().into_iter().flatten() {
            if let Some(url) = attachment["url"].as_str() {
                text.push_str(&format!("    {url}\n"));
            }
        }
    }
    text
}

impl Root {
    pub(in crate::ui) fn with_export_dm_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if matches!(target, Target::Dm(_)) && !crate::plugins::bypassed() && crate::plugins::on(ID)
        {
            items.push(Entry::Row(Row::new(
                Act::PluginExportDm,
                "Exporter la conversation",
            )));
        }
        items
    }

    pub(in crate::ui) fn export_dm(&mut self, channel: Id, cx: &mut Context<Self>) {
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if running.is_some() {
            drop(running);
            self.put_app_toast("Un export est déjà en cours.".to_owned(), false, cx);
            return;
        }
        *running = Some((channel, Vec::new()));
        drop(running);
        crate::plugins::note(ID);
        let _ = self.requests.send(page(channel, None));
        self.put_app_toast("Export de la conversation en cours…".to_owned(), true, cx);
    }

    /// A history page came back. Returns whether `key` was an export's.
    pub(in crate::ui) fn export_dm_fetched(
        &mut self,
        key: &str,
        body: &Value,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(channel) = key.strip_prefix(KEY).and_then(|id| id.parse::<Id>().ok()) else {
            return false;
        };
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let Some((current, messages)) = running.as_mut() else {
            return true;
        };
        if *current != channel {
            return true;
        }
        let ok = body["ok"].as_bool() == Some(true) && body["body"].is_array();
        if ok && let Some(answer) = body["body"].as_array() {
            messages.extend(answer.iter().cloned());
            if answer.len() == PAGE
                && let Some(before) = answer.last().and_then(|last| last["id"].as_str())
            {
                let _ = self.requests.send(page(channel, Some(before)));
                return true;
            }
        }
        let messages = running.take().map(|(_, messages)| messages).unwrap_or_default();
        drop(running);
        let title = self
            .dm_user(channel)
            .and_then(|user| self.stores.users.get(&user))
            .map_or_else(|| format!("groupe-{channel}"), |user| user.username.clone());
        let Some(folder) = crate::storage::home_dir().map(|home| home.join("Downloads")) else {
            self.put_app_toast("Dossier Téléchargements introuvable.".to_owned(), false, cx);
            return true;
        };
        let _ = std::fs::create_dir_all(&folder);
        let path = free_path(&folder, &file_name(&title));
        let written = std::fs::write(&path, transcript(&messages)).is_ok();
        let count = messages.len();
        let note = match (written, ok) {
            (false, _) => "L'export n'a pas pu être écrit.".to_owned(),
            (true, true) => format!("{count} messages exportés dans Téléchargements."),
            (true, false) => {
                format!("Export interrompu : seuls {count} messages ont été enregistrés.")
            }
        };
        self.put_app_toast(note, written && ok, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_the_oldest_message_first_with_its_files() {
        let newest_first = [
            json!({"timestamp": "t2", "content": "second", "author": {"username": "b"}}),
            json!({"timestamp": "t1", "content": "first", "author": {"global_name": "A", "username": "a"},
                   "attachments": [{"url": "https://cdn.example/f.png"}]}),
        ];
        assert_eq!(
            transcript(&newest_first),
            "[t1] A: first\n    https://cdn.example/f.png\n[t2] b: second\n"
        );
    }
}
