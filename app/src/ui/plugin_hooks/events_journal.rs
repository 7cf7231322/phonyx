//! EventLogs hook (`app/src/plugins/event_log.rs`): notes what happens around you and shows it.

use super::super::Root;
use super::super::color;
use super::super::context_menu::{Act, Entry, Row, Target};
use super::plugin_modal;
use crate::plugins;
use crate::plugins::event_log::Journal;
use dc_state::Id;
use gpui::{
    AnyElement, ClipboardItem, Context, IntoElement, ParentElement, Styled, div, prelude::*, px,
};
use serde_json::Value;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

const ID: &str = "EventLogs";
/// The file on disk is started afresh past this size.
const MAX_FILE: u64 = 2 * 1024 * 1024;

static JOURNAL: LazyLock<Mutex<Journal>> = LazyLock::new(Default::default);
static OPEN: AtomicBool = AtomicBool::new(false);

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

/// `events.txt` beside the logs (not a `.log`, which the log rotation removes).
fn write_line(line: &str) {
    let Some(folder) = crate::storage::data_dir().map(|dir| dir.join("logs")) else {
        return;
    };
    let _ = std::fs::create_dir_all(&folder);
    let path = folder.join("events.txt");
    if std::fs::metadata(&path).is_ok_and(|file| file.len() > MAX_FILE) {
        let _ = std::fs::rename(&path, folder.join("events.old.txt"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// Most characters of a message the journal keeps.
const MAX_TEXT: usize = 200;

/// Message text as the journal may store it: addresses cut by the log redactor, `password`/`token` style pairs,
/// token-shaped strings and long hex/base64 runs hidden, then cut to [`MAX_TEXT`] characters.
fn clean(text: &str) -> String {
    static PAIR: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)\b(password|passwd|pwd|token|secret|api[_-]?key|authorization)\b\s*[:=]\s*\S+",
        )
        .expect("the rule compiles")
    });
    static LONG: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"[A-Za-z0-9+/_=-]{32,}|(?i:\bmfa\.[A-Za-z0-9_-]{20,})|[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{20,}",
        )
        .expect("the rule compiles")
    });
    let urls = dc_http::redact::text(text);
    let pairs = PAIR.replace_all(urls.as_ref(), "$1=[redacted]");
    let safe = LONG.replace_all(pairs.as_ref(), "[redacted]");
    let mut out: String = safe.chars().take(MAX_TEXT).collect();
    if safe.chars().count() > MAX_TEXT {
        out.push('…');
    }
    out
}

fn note(what: String) {
    let time = chrono::Local::now().format("%d/%m %H:%M:%S").to_string();
    let line = JOURNAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add(&time, &what);
    if let Some(line) = line {
        plugins::note(ID);
        write_line(&line);
    }
}

fn id(value: &Value) -> Option<Id> {
    value.as_str()?.parse().ok()
}

impl Root {
    fn journal_channel(&self, channel: Id) -> String {
        self.stores
            .guilds
            .iter()
            .flat_map(|guild| guild.channels.iter())
            .find(|known| known.id == channel)
            .map_or_else(|| "un message privé".to_owned(), |known| format!("#{}", known.name))
    }

    fn journal_user(&self, user: Id) -> String {
        self.stores
            .users
            .get(&user)
            .map_or_else(|| format!("{user}"), |known| known.username.clone())
    }

    /// The author and text of a message still held, for what a deletion or an edit took away.
    fn journal_message(&self, channel: Id, message: Id) -> Option<(String, String)> {
        self.stores
            .messages
            .get(&channel)?
            .iter()
            .find(|known| known.id == message)
            .map(|known| (known.author.username.clone(), known.content.clone()))
    }

    /// Every gateway event, before it is applied (so what it removes is still there to read).
    pub(in crate::ui) fn event_log_observe(&mut self, name: &str, data: &Value) {
        if !on() {
            return;
        }
        let me = self.stores.current_user.as_ref().map(|user| user.id);
        match name {
            "MESSAGE_DELETE" | "MESSAGE_UPDATE" => {
                let (Some(channel), Some(message)) = (id(&data["channel_id"]), id(&data["id"]))
                else {
                    return;
                };
                let Some((author, before)) = self.journal_message(channel, message) else {
                    return;
                };
                let place = self.journal_channel(channel);
                if name == "MESSAGE_DELETE" {
                    note(format!(
                        "Message de {author} supprimé dans {place} : {}",
                        clean(&before)
                    ));
                } else if let Some(after) = data["content"].as_str()
                    && after != before
                {
                    note(format!(
                        "Message de {author} modifié dans {place} : « {} » devient « {} »",
                        clean(&before),
                        clean(after)
                    ));
                }
            }
            "MESSAGE_CREATE" => {
                let mentioned = data["mentions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|user| me.is_some() && id(&user["id"]) == me);
                if mentioned && let Some(channel) = id(&data["channel_id"]) {
                    let author = data["author"]["username"].as_str().unwrap_or("?");
                    let content = data["content"].as_str().unwrap_or("");
                    note(format!(
                        "{author} t'a mentionné dans {} : {}",
                        self.journal_channel(channel),
                        clean(content)
                    ));
                }
            }
            "VOICE_STATE_UPDATE" => {
                let (Some(user), Some(guild), Some(mine)) = (
                    id(&data["user_id"]),
                    id(&data["guild_id"]),
                    self.call.as_ref().map(|call| call.channel),
                ) else {
                    return;
                };
                if Some(user) == me {
                    return;
                }
                let was = self.voice_channel_of(guild, user);
                let now = id(&data["channel_id"]);
                if was != Some(mine) && now == Some(mine) {
                    note(format!("{} a rejoint ton salon vocal", self.journal_user(user)));
                } else if was == Some(mine) && now != Some(mine) {
                    note(format!("{} a quitté ton salon vocal", self.journal_user(user)));
                }
            }
            "RELATIONSHIP_REMOVE" => {
                if data["type"].as_u64() == Some(1)
                    && let Some(user) = id(&data["id"])
                {
                    note(format!("{} n'est plus dans tes amis", self.journal_user(user)));
                }
            }
            "RELATIONSHIP_ADD" => {
                if data["type"].as_u64() == Some(1)
                    && let Some(user) = id(&data["id"])
                {
                    note(format!("{} est maintenant ton ami", self.journal_user(user)));
                }
            }
            "GUILD_DELETE" => {
                if data["unavailable"].as_bool() != Some(true)
                    && let Some(guild) = id(&data["id"])
                    && let Some(known) = self.stores.guild(guild)
                {
                    note(format!("Tu n'es plus sur le serveur {}", known.name));
                }
            }
            _ => {}
        }
    }

    pub(in crate::ui) fn with_event_log_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if matches!(target, Target::AccountPanel) && on() {
            items.push(Entry::Row(Row::new(
                Act::PluginEventLog,
                "Journal des événements",
            )));
        }
        items
    }

    pub(in crate::ui) fn open_event_log(&mut self, cx: &mut Context<Self>) {
        OPEN.store(true, Ordering::Relaxed);
        cx.notify();
    }

    pub(in crate::ui) fn event_log_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !OPEN.load(Ordering::Relaxed) || !on() {
            return None;
        }
        let close = |cx: &mut Context<Self>| {
            OPEN.store(false, Ordering::Relaxed);
            cx.notify();
        };
        let lines: Vec<String> = JOURNAL
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .newest_first()
            .collect();
        let all = lines.join("\n");
        let mut list = div()
            .id("phonyx-journal-list")
            .px(px(20.))
            .pb(px(16.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(px(13.))
            .text_color(color("--text-default"));
        if lines.is_empty() {
            list = list.child("Rien à signaler depuis le démarrage.");
        }
        for line in lines {
            list = list.child(div().child(line));
        }
        let card = plugin_modal::shell("phonyx-journal", 620.)
            .child(plugin_modal::header(
                "Journal des événements",
                None,
                cx.listener(move |_, _, _, cx| close(cx)),
            ))
            .child(list)
            .child(plugin_modal::footer(vec![
                plugin_modal::secondary_button(
                    "phonyx-journal-copy",
                    "Copier",
                    cx.listener(move |_, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(all.clone()));
                    }),
                ),
                plugin_modal::primary_button(
                    "phonyx-journal-close",
                    "Fermer",
                    cx.listener(move |_, _, _, cx| close(cx)),
                ),
            ]));
        Some(
            plugin_modal::backdrop(
                "phonyx-journal-backdrop",
                card,
                cx.listener(move |_, _, _, cx| close(cx)),
            )
            .into_any_element(),
        )
    }
}
