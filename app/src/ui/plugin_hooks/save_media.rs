//! SaveVideos, after Nightcord `src/nightcordplugins/SaveVideos` (GPL-3.0-or-later): the files of a channel's
//! loaded messages saved into Downloads.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::net::Request;
use crate::plugins;
use crate::plugins::conversation_export::{download_name, is_media};
use crate::plugins::export_messages::free_path;
use gpui::Context;
use serde_json::Value;

const ID: &str = "SaveVideos";
const KEY: &str = "phonix-media:";
/// The most files waiting in the queue.
const LIMIT: usize = 20;
/// The most downloads running at once: each one is buffered whole, then base64-encoded.
const MAX_CONCURRENT: usize = 2;
/// A file above this many bytes is skipped.
const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;

struct Queue {
    pending: std::collections::VecDeque<(String, String)>,
    in_flight: usize,
}

static QUEUE: std::sync::Mutex<Queue> = std::sync::Mutex::new(Queue {
    pending: std::collections::VecDeque::new(),
    in_flight: 0,
});

fn lock_queue() -> std::sync::MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Root {
    pub(in crate::ui) fn with_save_media_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if matches!(target, Target::Channel(_) | Target::Dm(_))
            && !plugins::bypassed()
            && plugins::on(ID)
        {
            items.push(Entry::Row(Row::new(
                Act::PluginSaveMedia,
                "Télécharger les médias chargés",
            )));
        }
        items
    }

    pub(in crate::ui) fn save_media(&mut self, target: Target, cx: &mut Context<Self>) {
        let (Target::Channel(channel) | Target::Dm(channel)) = target else {
            return;
        };
        let mut files: Vec<(String, String)> = self
            .stores
            .messages
            .get(&channel)
            .into_iter()
            .flat_map(|messages| messages.iter())
            .flat_map(|message| message.attachments.iter())
            // Pictures, videos and sounds only: nothing that Windows could run.
            .filter(|file| is_media(&file.filename))
            .filter(|file| file.size <= MAX_FILE_BYTES)
            .map(|file| (file.filename.clone(), file.url.clone()))
            .collect();
        // Messages are oldest first: keep the newest files.
        files.drain(..files.len().saturating_sub(LIMIT));
        if files.is_empty() {
            self.put_app_toast(
                "Aucun média dans les messages chargés de ce salon.".to_owned(),
                false,
                cx,
            );
            return;
        }
        plugins::note(ID);
        let count = {
            let mut queue = lock_queue();
            let room = LIMIT.saturating_sub(queue.pending.len());
            let mut queued = 0;
            for file in files.into_iter().take(room) {
                queue.pending.push_back(file);
                queued += 1;
            }
            queued
        };
        self.pump_save_media();
        self.put_app_toast(
            format!("Téléchargement de {count} fichiers vers Téléchargements…"),
            true,
            cx,
        );
    }

    /// Starts queued downloads while fewer than `MAX_CONCURRENT` are running.
    fn pump_save_media(&mut self) {
        loop {
            let next = {
                let mut queue = lock_queue();
                if queue.in_flight >= MAX_CONCURRENT {
                    None
                } else {
                    let next = queue.pending.pop_front();
                    if next.is_some() {
                        queue.in_flight += 1;
                    }
                    next
                }
            };
            let Some((name, url)) = next else {
                break;
            };
            let _ = self.requests.send(Request::PluginFetchBytes {
                key: format!("{KEY}{name}"),
                url,
            });
        }
    }

    /// One file came back. Returns whether `key` was a download's.
    pub(in crate::ui) fn save_media_fetched(
        &mut self,
        key: &str,
        body: &Value,
        cx: &mut Context<Self>,
    ) -> bool {
        use base64::Engine as _;
        let Some(name) = key.strip_prefix(KEY) else {
            return false;
        };
        {
            let mut queue = lock_queue();
            queue.in_flight = queue.in_flight.saturating_sub(1);
        }
        let too_big = body["b64"]
            .as_str()
            .is_some_and(|data| (data.len() as u64 / 4 * 3) > MAX_FILE_BYTES);
        let bytes = if too_big {
            None
        } else {
            body["b64"]
                .as_str()
                .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok())
        };
        let folder = crate::storage::home_dir().map(|home| home.join("Downloads"));
        let saved = match (bytes, folder) {
            (Some(bytes), Some(folder)) => {
                let _ = std::fs::create_dir_all(&folder);
                let path = free_path(&folder, &download_name(name));
                std::fs::write(path, bytes).is_ok()
            }
            _ => false,
        };
        if !saved {
            self.put_app_toast(format!("Fichier non enregistré : {name}"), false, cx);
        }
        self.pump_save_media();
        true
    }
}

