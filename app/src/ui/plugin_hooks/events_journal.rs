//! EventLogs hook (`app/src/plugins/event_log.rs`): notes what happens around you (deleted and edited messages, pings,
//! friends, voice, server members) from the gateway events the app already receives, and shows it in a window
//! opened by a button of the chat header bar. Nothing is sent over the network.
//!
//! Privacy: message text goes through [`clean`] (redaction, 200 characters) before it is kept anywhere. The disk gets
//! nothing unless "keep logs on restart" is on (off by default), then only the kinds of `Kind::persistent`, at most
//! `PERSISTENT_CAP` of them are read back, and "Effacer l'historique" removes `events.txt` and `events.old.txt`.

use super::super::Root;
use super::super::color;
use super::super::context_menu::{Act, Entry as MenuEntry, Row, Target};
use super::super::tooltip::{Side, Tip};
use super::super::{editor_style, icon};
use super::plugin_modal;
use crate::editor::{Editor, EditorEvent};
use crate::plugins;
use crate::plugins::event_log::{
    self as events, Configs, Entry, GuildCfg, Journal, Kind, PAGE_SIZE, PERSISTENT_CAP, Tab,
};
use dc_state::Id;
use gpui::{
    AnyElement, ClipboardItem, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, div,
    prelude::*, px, rgb,
};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const ID: &str = "EventLogs";
/// Where the per-server switches are kept (`Nightcord_EventLogs_GuildConfig`).
const CONFIG_KEY: &str = "plugin-event-logs-servers";
/// The file on disk is started afresh past this size.
const MAX_FILE: u64 = 2 * 1024 * 1024;
/// The messages remembered so a deletion or an edit can say what was there (`MSG_CACHE_MAX`, `MSG_CACHE_PURGE`).
const CACHE_MAX: usize = 1000;
const CACHE_PURGE: usize = 200;
/// A removal of a friend is yours when you asked for it this recently.
const SELF_REMOVAL: Duration = Duration::from_secs(60);

/// What the journal knows of a message it saw.
#[derive(Clone)]
struct Cached {
    author_id: u64,
    author: String,
    bot: bool,
    content: String,
    files: String,
}

/// A person's voice state as last seen (`prevVS`).
#[derive(Clone, Copy)]
struct Snap {
    channel: u64,
    self_mute: bool,
    self_deaf: bool,
    mute: bool,
    self_stream: bool,
}

#[derive(Default)]
struct Hub {
    journal: Journal,
    configs: Configs,
    configs_loaded: bool,
    entries_loaded: bool,
    /// The account the entries belong to (0 until one is known).
    owner: u64,
    cache: HashMap<u64, Cached>,
    order: VecDeque<u64>,
    voice: HashMap<u64, Snap>,
    /// Friends you removed yourself, and when (`recentlyRemovedByMe`).
    removed: HashMap<u64, Instant>,
    /// The end of the timeout last logged for a (server, person), so the same one is logged once.
    timeouts: HashMap<(u64, u64), String>,
}

impl Hub {
    fn load_configs(&mut self) {
        if self.configs_loaded {
            return;
        }
        self.configs_loaded = true;
        if let Some(value) = crate::storage::get(CONFIG_KEY) {
            self.configs = Configs::from_value(&value);
        }
    }

    /// Reads the file once per run when it is kept; deletes what an earlier run left when it is not.
    fn load_entries(&mut self, keep: bool) {
        if self.entries_loaded {
            return;
        }
        self.entries_loaded = true;
        if keep {
            let older = read_files();
            self.journal.restore(older);
        } else {
            wipe_files();
        }
    }

    fn begin(&mut self, me: u64, keep: bool) {
        if me != 0 && self.owner != me {
            if self.owner != 0 {
                self.wipe_memory();
                self.voice.clear();
                self.timeouts.clear();
                self.removed.clear();
            }
            self.owner = me;
        }
        self.load_configs();
        self.load_entries(keep);
    }

    fn wipe_memory(&mut self) {
        self.journal.clear();
        self.cache.clear();
        self.order.clear();
    }

    fn remember(&mut self, message: u64, cached: Cached) {
        if self.cache.insert(message, cached).is_none() {
            self.order.push_back(message);
        }
        if self.cache.len() > CACHE_MAX {
            for _ in 0..CACHE_PURGE {
                match self.order.pop_front() {
                    Some(old) => {
                        self.cache.remove(&old);
                    }
                    None => break,
                }
            }
        }
    }

    fn cached(&self, message: u64) -> Option<Cached> {
        self.cache.get(&message).cloned()
    }

    fn forget(&mut self, message: u64) {
        self.cache.remove(&message);
    }

    fn save_configs(&self) {
        crate::storage::set(CONFIG_KEY, self.configs.to_value());
    }
}

static HUB: LazyLock<Mutex<Hub>> = LazyLock::new(Default::default);

fn lock() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|e| e.into_inner())
}

/// The plugin's settings, read once per event.
struct Prefs {
    keep: bool,
    ignore_bots: bool,
    limit: usize,
}

fn prefs() -> Option<Prefs> {
    if plugins::bypassed() {
        return None;
    }
    plugins::with(|state| {
        if !state.is_on(ID) {
            return None;
        }
        Some(Prefs {
            keep: state
                .value(ID, "keepLogsOnRestart")
                .as_bool()
                .unwrap_or(false),
            ignore_bots: state.value(ID, "ignoreBots").as_bool().unwrap_or(true),
            limit: state
                .value(ID, "maxLogsLimit")
                .as_f64()
                .unwrap_or(0.)
                .max(0.) as usize,
        })
    })
}

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

fn folder() -> Option<std::path::PathBuf> {
    crate::storage::data_dir().map(|dir| dir.join("logs"))
}

/// `events.txt` beside the logs (not a `.log`, which the log rotation removes): one JSON object per line.
fn write_line(line: &str) {
    let Some(folder) = folder() else {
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

/// What the files hold, oldest first, at most `PERSISTENT_CAP` entries (the file is cut to that when it held more).
fn read_files() -> Vec<Entry> {
    let Some(folder) = folder() else {
        return Vec::new();
    };
    let mut all: Vec<Entry> = Vec::new();
    for name in ["events.old.txt", "events.txt"] {
        if let Ok(text) = std::fs::read_to_string(folder.join(name)) {
            all.extend(text.lines().filter_map(Entry::from_line));
        }
    }
    if all.len() > PERSISTENT_CAP {
        let excess = all.len() - PERSISTENT_CAP;
        all.drain(..excess);
        let text: String = all
            .iter()
            .map(|entry| format!("{}\n", entry.to_line()))
            .collect();
        let _ = std::fs::write(folder.join("events.txt"), text);
        let _ = std::fs::remove_file(folder.join("events.old.txt"));
    }
    all
}

/// Removes both files.
fn wipe_files() {
    if let Some(folder) = folder() {
        let _ = std::fs::remove_file(folder.join("events.txt"));
        let _ = std::fs::remove_file(folder.join("events.old.txt"));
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

/// Stamps the entry with the time and adds it (and, when kept, writes it to the file).
fn record(hub: &mut Hub, prefs: &Prefs, mut entry: Entry) {
    let now = chrono::Local::now();
    entry.at = now.timestamp_millis();
    entry.time = now.format("%d/%m %H:%M:%S").to_string();
    let line = (prefs.keep && entry.kind.persistent()).then(|| entry.to_line());
    if hub.journal.push(entry, prefs.limit) {
        plugins::note(ID);
        if let Some(line) = line {
            write_line(&line);
        }
    }
}

fn voice_entry(hub: &mut Hub, prefs: &Prefs, base: &Entry, kind: Kind, content: String) {
    let mut entry = base.clone();
    entry.kind = kind;
    entry.content = content;
    record(hub, prefs, entry);
}

fn id(value: &Value) -> Option<Id> {
    value.as_str()?.parse().ok()
}

fn attachment_names(data: &Value) -> String {
    data["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| file["filename"].as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// A friend you removed yourself (`markSelfRemoved`): the removal that follows says you did it.
pub(in crate::ui) fn mark_self_removed(user: Id) {
    if !on() {
        return;
    }
    let mut hub = lock();
    hub.removed.insert(user, Instant::now());
    hub.removed.retain(|_, at| at.elapsed() < SELF_REMOVAL * 2);
}

fn named(channel: &str) -> &str {
    if channel.is_empty() { "?" } else { channel }
}

impl Root {
    fn journal_user(&self, user: Id) -> String {
        self.stores
            .users
            .get(&user)
            .map_or_else(|| format!("{user}"), |known| known.display_name().to_owned())
    }

    /// The person of an entry: the name the event carries, else the one the stores know.
    fn journal_author(&self, entry: &mut Entry, user: Id, object: &Value) {
        entry.author_id = user;
        let given = object["global_name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or_else(|| object["username"].as_str());
        entry.author = match given {
            Some(name) => name.to_owned(),
            None if user != 0 => self.journal_user(user),
            None => "?".to_owned(),
        };
    }

    /// The channel and server of an entry (`chInfo`); `hint` is the server the event names.
    fn journal_place(&self, entry: &mut Entry, channel: Id, hint: Option<Id>) {
        entry.channel_id = channel;
        let found = self.stores.guilds.iter().find_map(|guild| {
            guild
                .channels
                .iter()
                .find(|known| known.id == channel)
                .map(|known| (guild.id, guild.name.clone(), known.name.clone()))
        });
        match found {
            Some((guild, guild_name, name)) => {
                entry.guild_id = guild;
                entry.guild = guild_name;
                entry.channel = name;
            }
            None => {
                if let Some(guild) = hint.filter(|guild| *guild != 0) {
                    entry.guild_id = guild;
                    entry.guild = self
                        .stores
                        .guild(guild)
                        .map(|known| known.name.clone())
                        .unwrap_or_default();
                }
            }
        }
    }

    /// A message still held by the stores (so a deletion or an edit can say what it was).
    fn journal_stored(&self, channel: Id, message: Id) -> Option<Cached> {
        self.stores
            .messages
            .get(&channel)?
            .iter()
            .find(|known| known.id == message)
            .map(|known| Cached {
                author_id: known.author.id,
                author: known.author.display_name().to_owned(),
                bot: known.author.bot || known.webhook_id.is_some(),
                content: known.content.clone(),
                files: known
                    .attachments
                    .iter()
                    .map(|file| file.filename.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            })
    }

    /// Every gateway event, before it is applied (so what it removes is still there to read).
    pub(in crate::ui) fn event_log_observe(&mut self, name: &str, data: &Value) {
        if !matches!(
            name,
            "MESSAGE_CREATE"
                | "MESSAGE_UPDATE"
                | "MESSAGE_DELETE"
                | "VOICE_STATE_UPDATE"
                | "RELATIONSHIP_ADD"
                | "RELATIONSHIP_REMOVE"
                | "GUILD_MEMBER_ADD"
                | "GUILD_MEMBER_REMOVE"
                | "GUILD_MEMBER_UPDATE"
                | "GUILD_BAN_ADD"
                | "GUILD_BAN_REMOVE"
                | "GUILD_DELETE"
        ) {
            return;
        }
        let Some(prefs) = prefs() else {
            return;
        };
        let me = self
            .stores
            .current_user
            .as_ref()
            .map(|user| user.id)
            .unwrap_or(0);
        let mut guard = lock();
        let hub = &mut *guard;
        hub.begin(me, prefs.keep);
        match name {
            "MESSAGE_CREATE" => self.journal_message_create(hub, &prefs, data, me),
            "MESSAGE_UPDATE" => self.journal_message_update(hub, &prefs, data),
            "MESSAGE_DELETE" => self.journal_message_delete(hub, &prefs, data),
            "VOICE_STATE_UPDATE" => self.journal_voice(hub, &prefs, data, me),
            "RELATIONSHIP_ADD" | "RELATIONSHIP_REMOVE" => {
                self.journal_relationship(hub, &prefs, name, data)
            }
            "GUILD_MEMBER_ADD" => self.journal_guild_event(
                hub,
                &prefs,
                Kind::GuildMemberAdd,
                "A rejoint le serveur",
                data,
            ),
            "GUILD_MEMBER_REMOVE" => self.journal_guild_event(
                hub,
                &prefs,
                Kind::GuildMemberRemove,
                "A quitté le serveur (ou en a été expulsé)",
                data,
            ),
            "GUILD_BAN_ADD" => {
                self.journal_guild_event(hub, &prefs, Kind::GuildBan, "Banni du serveur", data)
            }
            "GUILD_BAN_REMOVE" => self.journal_guild_event(
                hub,
                &prefs,
                Kind::GuildUnban,
                "Débanni du serveur",
                data,
            ),
            "GUILD_MEMBER_UPDATE" => self.journal_timeout(hub, &prefs, data),
            "GUILD_DELETE" => self.journal_guild_left(hub, &prefs, data, me),
            _ => {}
        }
    }

    fn journal_message_create(&self, hub: &mut Hub, prefs: &Prefs, data: &Value, me: Id) {
        let (Some(channel), Some(message)) = (id(&data["channel_id"]), id(&data["id"])) else {
            return;
        };
        let mut entry = Entry::new(Kind::Ping);
        self.journal_place(&mut entry, channel, id(&data["guild_id"]));
        if !hub.configs.messages(entry.guild_id) {
            return;
        }
        let author_id = id(&data["author"]["id"]).unwrap_or(0);
        self.journal_author(&mut entry, author_id, &data["author"]);
        let content = clean(data["content"].as_str().unwrap_or(""));
        let bot = data["author"]["bot"].as_bool() == Some(true) || !data["webhook_id"].is_null();
        hub.remember(
            message,
            Cached {
                author_id,
                author: entry.author.clone(),
                bot,
                content: content.clone(),
                files: clean(&attachment_names(data)),
            },
        );
        let mentioned = me != 0
            && data["mentions"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|user| id(&user["id"]) == Some(me));
        if mentioned {
            entry.content = content;
            entry.message_id = message;
            record(hub, prefs, entry);
        }
    }

    fn journal_message_update(&self, hub: &mut Hub, prefs: &Prefs, data: &Value) {
        let (Some(channel), Some(message)) = (id(&data["channel_id"]), id(&data["id"])) else {
            return;
        };
        // An update of something else than the text (an embed that loaded) carries no content.
        let Some(after_raw) = data["content"].as_str() else {
            return;
        };
        let mut entry = Entry::new(Kind::MessageEdit);
        self.journal_place(&mut entry, channel, id(&data["guild_id"]));
        if !hub.configs.messages(entry.guild_id) {
            return;
        }
        let after = clean(after_raw);
        let object = &data["author"];
        let stored = self
            .journal_stored(channel, message)
            .or_else(|| hub.cached(message));
        let Some(prior) = stored else {
            // Not seen before: remember it as it reads now.
            if let Some(author_id) = id(&object["id"]) {
                let author = object["global_name"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .or_else(|| object["username"].as_str())
                    .unwrap_or("?")
                    .to_owned();
                hub.remember(
                    message,
                    Cached {
                        author_id,
                        author,
                        bot: object["bot"].as_bool() == Some(true)
                            || !data["webhook_id"].is_null(),
                        content: after,
                        files: clean(&attachment_names(data)),
                    },
                );
            }
            return;
        };
        hub.remember(
            message,
            Cached {
                content: after.clone(),
                ..prior.clone()
            },
        );
        let before = clean(&prior.content);
        if before == after || before.is_empty() || after.is_empty() {
            return;
        }
        let bot =
            prior.bot || object["bot"].as_bool() == Some(true) || !data["webhook_id"].is_null();
        if prefs.ignore_bots && bot {
            return;
        }
        let author_id = id(&object["id"]).unwrap_or(prior.author_id);
        if object["username"].is_string() {
            self.journal_author(&mut entry, author_id, object);
        } else {
            entry.author_id = author_id;
            entry.author = prior.author.clone();
        }
        let files = clean(&attachment_names(data));
        entry.files = if files.is_empty() { prior.files } else { files };
        entry.content = after;
        entry.extra = before;
        entry.message_id = message;
        record(hub, prefs, entry);
    }

    fn journal_message_delete(&self, hub: &mut Hub, prefs: &Prefs, data: &Value) {
        let (Some(channel), Some(message)) = (id(&data["channel_id"]), id(&data["id"])) else {
            return;
        };
        let mut entry = Entry::new(Kind::MessageDelete);
        self.journal_place(&mut entry, channel, id(&data["guild_id"]));
        let stored = self
            .journal_stored(channel, message)
            .or_else(|| hub.cached(message));
        hub.forget(message);
        if !hub.configs.messages(entry.guild_id) {
            return;
        }
        let Some(prior) = stored else {
            return;
        };
        if prefs.ignore_bots && prior.bot {
            return;
        }
        let content = clean(&prior.content);
        let files = clean(&prior.files);
        // Nothing to say about a message that had no text and no file (embeds only).
        if content.is_empty() && files.is_empty() {
            return;
        }
        entry.author_id = prior.author_id;
        entry.author = prior.author;
        entry.content = content;
        entry.files = files;
        entry.message_id = message;
        record(hub, prefs, entry);
    }

    fn journal_voice(&self, hub: &mut Hub, prefs: &Prefs, data: &Value, me: Id) {
        let Some(user) = id(&data["user_id"]) else {
            return;
        };
        let guild_id = id(&data["guild_id"]).unwrap_or(0);
        let now_channel = id(&data["channel_id"]);
        let snap = Snap {
            channel: now_channel.unwrap_or(0),
            self_mute: data["self_mute"].as_bool().unwrap_or(false),
            self_deaf: data["self_deaf"].as_bool().unwrap_or(false),
            mute: data["mute"].as_bool().unwrap_or(false),
            self_stream: data["self_stream"].as_bool().unwrap_or(false),
        };
        let prev = hub.voice.get(&user).copied();
        let was = self
            .voice_channel_of(guild_id, user)
            .or_else(|| prev.map(|p| p.channel).filter(|channel| *channel != 0));
        if now_channel.is_some() {
            hub.voice.insert(user, snap);
        } else {
            hub.voice.remove(&user);
        }
        let Some(channel) = now_channel.or(was) else {
            return;
        };
        let mut base = Entry::new(Kind::VoiceJoin);
        self.journal_place(&mut base, channel, Some(guild_id));
        if !hub.configs.voice(base.guild_id) {
            return;
        }
        let my_channel = self.call.as_ref().map(|call| call.channel);
        base.mine = user == me
            || (my_channel.is_some() && (now_channel == my_channel || was == my_channel));
        self.journal_author(&mut base, user, &data["member"]["user"]);
        match (was, now_channel) {
            (None, Some(_)) => voice_entry(
                hub,
                prefs,
                &base,
                Kind::VoiceJoin,
                "A rejoint le salon".to_owned(),
            ),
            (Some(_), None) => {
                let stopped = !snap.self_stream && prev.is_some_and(|p| p.self_stream);
                let text = if stopped {
                    "Stream arrêté"
                } else {
                    "A quitté le salon"
                };
                voice_entry(hub, prefs, &base, Kind::VoiceLeave, text.to_owned());
            }
            (Some(old), Some(new)) if old != new => {
                let mut from = Entry::new(Kind::VoiceMove);
                self.journal_place(&mut from, old, Some(guild_id));
                let text = format!("{} → {}", named(&from.channel), named(&base.channel));
                voice_entry(hub, prefs, &base, Kind::VoiceMove, text);
            }
            _ => {}
        }
        if now_channel.is_some()
            && let Some(p) = prev
        {
            if snap.self_mute != p.self_mute {
                let text = if snap.self_mute {
                    "Micro coupé"
                } else {
                    "Micro réactivé"
                };
                voice_entry(hub, prefs, &base, Kind::VoiceMute, text.to_owned());
            }
            if snap.self_deaf != p.self_deaf {
                let text = if snap.self_deaf {
                    "Casque coupé"
                } else {
                    "Casque réactivé"
                };
                voice_entry(hub, prefs, &base, Kind::VoiceDeaf, text.to_owned());
            }
            if snap.mute != p.mute {
                let text = if snap.mute {
                    "Rendu muet par le staff"
                } else {
                    "Muet levé par le staff"
                };
                voice_entry(hub, prefs, &base, Kind::VoiceMuteMod, text.to_owned());
            }
            if snap.self_stream != p.self_stream {
                let text = if snap.self_stream {
                    "Stream démarré"
                } else {
                    "Stream arrêté"
                };
                voice_entry(hub, prefs, &base, Kind::VoiceStream, text.to_owned());
            }
        }
    }

    fn journal_relationship(&self, hub: &mut Hub, prefs: &Prefs, name: &str, data: &Value) {
        let Some(user) = id(&data["id"]).or_else(|| id(&data["user"]["id"])) else {
            return;
        };
        let relation = data["type"].as_u64().unwrap_or(0);
        let mut entry = Entry::new(Kind::FriendAdd);
        self.journal_author(&mut entry, user, &data["user"]);
        if name == "RELATIONSHIP_ADD" {
            let (kind, text) = match relation {
                1 => (Kind::FriendAdd, "Ami ajouté"),
                2 => (Kind::Block, "Utilisateur bloqué"),
                3 => (Kind::FriendRequest, "Demande d'ami reçue"),
                4 => (Kind::FriendRequest, "Demande d'ami envoyée"),
                _ => return,
            };
            entry.kind = kind;
            entry.content = text.to_owned();
        } else {
            match relation {
                3 | 4 => {
                    entry.kind = Kind::FriendRequestCancel;
                    entry.content = "Demande d'ami annulée".to_owned();
                }
                2 => {
                    entry.kind = Kind::Unblock;
                    entry.content = "Utilisateur débloqué".to_owned();
                }
                _ => {
                    // A removal you asked for yourself is not one that someone did to you.
                    let mine = hub
                        .removed
                        .get(&user)
                        .is_some_and(|at| at.elapsed() < SELF_REMOVAL);
                    hub.removed.remove(&user);
                    entry.kind = Kind::FriendRemove;
                    if mine {
                        entry.extra = "self".to_owned();
                        entry.content = "Retiré par toi".to_owned();
                    } else {
                        entry.extra = "them".to_owned();
                        entry.content = "T'a retiré de ses amis".to_owned();
                    }
                }
            }
        }
        record(hub, prefs, entry);
    }

    fn journal_guild_event(
        &self,
        hub: &mut Hub,
        prefs: &Prefs,
        kind: Kind,
        text: &str,
        data: &Value,
    ) {
        let (Some(guild), Some(user)) = (id(&data["guild_id"]), id(&data["user"]["id"])) else {
            return;
        };
        if !hub.configs.logs(guild) {
            return;
        }
        let mut entry = Entry::new(kind);
        self.journal_author(&mut entry, user, &data["user"]);
        entry.guild_id = guild;
        entry.guild = self
            .stores
            .guild(guild)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        entry.content = text.to_owned();
        record(hub, prefs, entry);
    }

    /// `GUILD_MEMBER_UPDATE` carrying a timeout that has not ended, once per timeout.
    fn journal_timeout(&self, hub: &mut Hub, prefs: &Prefs, data: &Value) {
        let (Some(guild), Some(user)) = (id(&data["guild_id"]), id(&data["user"]["id"])) else {
            return;
        };
        let key = (guild, user);
        let Some(until) = data["communication_disabled_until"].as_str() else {
            hub.timeouts.remove(&key);
            return;
        };
        let ends = chrono::DateTime::parse_from_rfc3339(until)
            .ok()
            .map(|time| time.with_timezone(&chrono::Utc));
        if ends.is_some_and(|time| time <= chrono::Utc::now()) {
            hub.timeouts.remove(&key);
            return;
        }
        if !hub.configs.logs(guild) || hub.timeouts.get(&key).map(String::as_str) == Some(until) {
            return;
        }
        hub.timeouts.insert(key, until.to_owned());
        let text = match ends {
            Some(time) => format!(
                "Exclu temporairement jusqu'au {}",
                time.with_timezone(&chrono::Local).format("%d/%m %H:%M")
            ),
            None => "Exclu temporairement (timeout)".to_owned(),
        };
        let mut entry = Entry::new(Kind::GuildTimeout);
        self.journal_author(&mut entry, user, &data["user"]);
        entry.guild_id = guild;
        entry.guild = self
            .stores
            .guild(guild)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        entry.content = text;
        record(hub, prefs, entry);
    }

    /// You are no longer on a server (you left it, or were removed from it).
    fn journal_guild_left(&self, hub: &mut Hub, prefs: &Prefs, data: &Value, me: Id) {
        if data["unavailable"].as_bool() == Some(true) {
            return;
        }
        let Some(guild) = id(&data["id"]) else {
            return;
        };
        let Some(known) = self.stores.guild(guild) else {
            return;
        };
        if !hub.configs.logs(guild) {
            return;
        }
        let mut entry = Entry::new(Kind::GuildMemberRemove);
        self.journal_author(&mut entry, me, &Value::Null);
        entry.guild_id = guild;
        entry.guild = known.name.clone();
        entry.content = "Tu n'es plus sur ce serveur".to_owned();
        record(hub, prefs, entry);
    }

    /// The account session ends (`LOGOUT`).
    pub(in crate::ui) fn event_log_session_end(&self) {
        let Some(prefs) = prefs() else {
            return;
        };
        let me = self
            .stores
            .current_user
            .as_ref()
            .map(|user| user.id)
            .unwrap_or(0);
        let mut guard = lock();
        let hub = &mut *guard;
        hub.begin(me, prefs.keep);
        let mut entry = Entry::new(Kind::UserDisconnect);
        entry.author = "Système".to_owned();
        entry.content = "Déconnexion du compte".to_owned();
        record(hub, &prefs, entry);
    }

    pub(in crate::ui) fn with_event_log_row(
        &self,
        mut items: Vec<MenuEntry>,
        target: Target,
    ) -> Vec<MenuEntry> {
        if matches!(target, Target::AccountPanel) && on() {
            items.push(MenuEntry::Row(Row::new(
                Act::PluginEventLog,
                "Journal des événements",
            )));
        }
        items
    }

    pub(in crate::ui) fn open_event_log(&mut self, cx: &mut Context<Self>) {
        UI.with(|ui| {
            let mut ui = ui.borrow_mut();
            ui.open = true;
            ui.page = 0;
            ui.confirm_clear = false;
        });
        lock().journal.mark_read();
        cx.notify();
    }

    /// Goes to the message (or only the channel) of an entry and closes the window, as a double click does in the
    /// original.
    fn event_log_goto(&mut self, channel: Id, guild: Id, message: Id, cx: &mut Context<Self>) {
        UI.with(|ui| ui.borrow_mut().open = false);
        let hint = (guild != 0).then_some(guild);
        if message != 0 {
            self.jump_to_message_in(hint, channel, message, true, None);
        } else {
            match self.guild_of_channel(channel).or(hint) {
                Some(found) => self.select(found, Some(channel)),
                None => self.select_home(Some(channel)),
            }
        }
        cx.notify();
    }

    /// The button of the chat header bar (`headerBarButton` of the original): opens the window, with the count of
    /// what has not been seen.
    pub(in crate::ui) fn event_log_toolbar_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !on() {
            return None;
        }
        let open = UI.with(|ui| ui.borrow().open);
        let unread = lock().journal.unread();
        let mut button = div()
            .id("event-log-btn")
            .size(px(32.))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .when(open, |s| s.bg(color("--background-mod-subtle")))
            .hover(|s| s.bg(color("--background-mod-subtle")))
            .child(icon(
                "list_bullets",
                20.,
                if open {
                    "--text-strong"
                } else {
                    "--interactive-icon-default"
                },
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tip = None;
                this.open_event_log(cx);
            }));
        if unread > 0 {
            button = button.child(
                div()
                    .absolute()
                    .top(px(0.))
                    .right(px(0.))
                    .min_w(px(14.))
                    .h(px(14.))
                    .px(px(3.))
                    .rounded_full()
                    .bg(rgb(0xed4245))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(9.))
                    .font_weight(FontWeight(700.))
                    .text_color(rgb(0xffffff))
                    .child(unread.min(99).to_string()),
            );
        }
        Some(
            self.with_tip(
                "event-log",
                Tip::text("Journal des événements", Side::Bottom),
                button,
                cx,
            )
            .into_any_element(),
        )
    }
}

/// The window's own state.
struct Ui {
    open: bool,
    tab: Tab,
    /// The server the list is narrowed to (0: all of them).
    guild: u64,
    page: usize,
    confirm_clear: bool,
    search: Option<Entity<Editor>>,
    servers: Option<Entity<Editor>>,
    subs: Vec<Subscription>,
}

impl Ui {
    fn new() -> Self {
        Self {
            open: false,
            tab: Tab::All,
            guild: 0,
            page: 0,
            confirm_clear: false,
            search: None,
            servers: None,
            subs: Vec::new(),
        }
    }
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::new());
}

/// Closes the window (Escape): true when it was open.
pub(in crate::ui) fn close() -> bool {
    UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        if ui.open {
            ui.open = false;
            true
        } else {
            false
        }
    })
}

fn close_ui(cx: &mut Context<Root>) {
    UI.with(|ui| ui.borrow_mut().open = false);
    cx.notify();
}

/// The search field of the list, or of the servers (made on first use).
fn editor(cx: &mut Context<Root>, servers: bool) -> Entity<Editor> {
    let existing = UI.with(|ui| {
        let ui = ui.borrow();
        if servers {
            ui.servers.clone()
        } else {
            ui.search.clone()
        }
    });
    if let Some(found) = existing {
        return found;
    }
    let placeholder = if servers {
        "Chercher un serveur..."
    } else {
        "Filtrer..."
    };
    let ed = cx.new(|cx| {
        let mut e = Editor::new(editor_style(), cx);
        e.set_single_line(true);
        e.set_placeholder(placeholder.to_owned());
        e
    });
    let sub = cx.subscribe(&ed, |_, _, event: &EditorEvent, cx| {
        if matches!(event, EditorEvent::Edited | EditorEvent::Submit(_)) {
            UI.with(|ui| ui.borrow_mut().page = 0);
            cx.notify();
        }
    });
    UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        ui.subs.push(sub);
        if servers {
            ui.servers = Some(ed.clone());
        } else {
            ui.search = Some(ed.clone());
        }
    });
    ed
}

/// A small button of the window.
fn chip(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    height: f32,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    div()
        .id(id)
        .h(px(height))
        .px(px(10.))
        .rounded(px(6.))
        .cursor_pointer()
        .flex()
        .flex_none()
        .items_center()
        .text_size(px(12.))
        .font_weight(FontWeight(if active { 600. } else { 500. }))
        .text_color(color(if active {
            "--text-strong"
        } else {
            "--text-muted"
        }))
        .bg(color(if active {
            "--background-mod-strong"
        } else {
            "--background-mod-subtle"
        }))
        .hover(|s| s.bg(color("--interactive-background-hover")))
        .child(label.into())
}

/// Where an entry happened, as a line.
fn place_text(entry: &Entry) -> String {
    let mut place = String::new();
    if entry.channel_id != 0 {
        if !entry.channel.is_empty() {
            place.push_str(&format!("#{}", entry.channel));
        } else if entry.guild_id == 0 {
            place.push_str("Message privé");
        } else {
            place.push_str("salon inconnu");
        }
    }
    if !entry.guild.is_empty() {
        if !place.is_empty() {
            place.push_str(" · ");
        }
        place.push_str(&entry.guild);
    }
    place
}

/// What one render of the list needs, read in one go.
struct View {
    total_all: usize,
    total: usize,
    pages: usize,
    page: usize,
    shown: Vec<Entry>,
    guilds: Vec<(u64, String)>,
}

fn build_view(journal: &Journal, tab: Tab, guild: u64, query: &str, page: usize) -> View {
    let mut names: BTreeMap<u64, String> = BTreeMap::new();
    for entry in journal.entries() {
        if entry.guild_id != 0 && !entry.guild.is_empty() {
            names
                .entry(entry.guild_id)
                .or_insert_with(|| entry.guild.clone());
        }
    }
    let mut guilds: Vec<(u64, String)> = names.into_iter().collect();
    guilds.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    let matching: Vec<&Entry> = journal
        .entries()
        .iter()
        .filter(|entry| events::matches(entry, tab, guild, query))
        .collect();
    let total = matching.len();
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let page = page.min(pages - 1);
    let shown: Vec<Entry> = matching
        .into_iter()
        .skip(page * PAGE_SIZE)
        .take(PAGE_SIZE)
        .cloned()
        .collect();
    View {
        total_all: journal.len(),
        total,
        pages,
        page,
        shown,
        guilds,
    }
}

/// Changes what the journal logs of a server and keeps it.
fn update_server(guild: u64, change: impl FnOnce(&mut GuildCfg)) {
    let mut hub = lock();
    hub.load_configs();
    let mut cfg = hub.configs.get(guild);
    change(&mut cfg);
    hub.configs.set(guild, cfg);
    hub.save_configs();
}

/// Changes what the journal logs of every server in `guilds` and keeps it.
fn update_servers(guilds: &[u64], change: impl Fn(&mut GuildCfg)) {
    let mut hub = lock();
    hub.load_configs();
    for guild in guilds {
        let mut cfg = hub.configs.get(*guild);
        change(&mut cfg);
        hub.configs.set(*guild, cfg);
    }
    hub.save_configs();
}

/// Empties the journal in memory and on the disk.
fn clear_history() {
    lock().wipe_memory();
    wipe_files();
}

fn set_switch(key: &'static str, value: bool) {
    plugins::update(|state| {
        let _ = state.set_value(ID, key, &Value::Bool(value));
    });
}

impl Root {
    pub(in crate::ui) fn event_log_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (tab, guild, page, confirm) = UI.with(|ui| {
            let ui = ui.borrow();
            (ui.tab, ui.guild, ui.page, ui.confirm_clear)
        });
        if !UI.with(|ui| ui.borrow().open) {
            return None;
        }
        let prefs = prefs()?;
        let search_ed = editor(cx, false);
        let servers_ed = editor(cx, true);
        let query = search_ed.read(cx).text().trim().to_lowercase();
        let server_query = servers_ed.read(cx).text().trim().to_lowercase();

        let (view, servers) = {
            let mut hub = lock();
            hub.load_configs();
            hub.load_entries(prefs.keep);
            // What is on screen is seen.
            hub.journal.mark_read();
            let view = build_view(&hub.journal, tab, guild, &query, page);
            let mut servers: Vec<(u64, String, GuildCfg)> = Vec::new();
            if tab == Tab::Setting {
                for known in self.stores.guilds.iter() {
                    servers.push((known.id, known.name.clone(), hub.configs.get(known.id)));
                }
                servers.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
            }
            (view, servers)
        };
        let page = view.page;

        // The tabs.
        let mut tabs = div()
            .px(px(20.))
            .pb(px(10.))
            .flex()
            .flex_wrap()
            .gap(px(6.));
        for (index, each) in Tab::ALL.iter().copied().enumerate() {
            tabs = tabs.child(
                chip(format!("evl-tab-{index}"), each.label(), tab == each, 28.).on_click(
                    cx.listener(move |_, _, _, cx| {
                        UI.with(|ui| {
                            let mut ui = ui.borrow_mut();
                            ui.tab = each;
                            ui.page = 0;
                            ui.confirm_clear = false;
                        });
                        cx.notify();
                    }),
                ),
            );
        }

        let field = |ed: Entity<Editor>| {
            div()
                .flex_1()
                .min_w(px(0.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(6.))
                .bg(color("--input-background-default"))
                .border_1()
                .border_color(color("--input-border-default"))
                .child(ed)
        };

        let body: AnyElement = if tab == Tab::Setting {
            let all_ids: Vec<u64> = servers.iter().map(|(guild, _, _)| *guild).collect();
            let enabled = servers.iter().filter(|(_, _, cfg)| cfg.enabled).count();
            let total_servers = servers.len();
            let keep = prefs.keep;
            let ignore = prefs.ignore_bots;
            let mut list = div()
                .id("phonyx-journal-servers")
                .px(px(20.))
                .pb(px(12.))
                .max_h(px(300.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.));
            let shown_servers: Vec<&(u64, String, GuildCfg)> = servers
                .iter()
                .filter(|(_, name, _)| {
                    server_query.is_empty() || name.to_lowercase().contains(&server_query)
                })
                .collect();
            if shown_servers.is_empty() {
                list = list.child(
                    div()
                        .py(px(12.))
                        .text_size(px(13.))
                        .text_color(color("--text-muted"))
                        .child("Aucun serveur trouvé"),
                );
            }
            for (guild_id, name, cfg) in shown_servers {
                let guild_id = *guild_id;
                let cfg = *cfg;
                let status = if !cfg.enabled {
                    "Désactivé"
                } else if cfg.messages && cfg.voice {
                    "Messages · Vocal"
                } else if cfg.messages {
                    "Messages"
                } else if cfg.voice {
                    "Vocal"
                } else {
                    "Aucune action active"
                };
                list = list.child(
                    div()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(color("--background-base-lower"))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight(600.))
                                        .text_color(color(if cfg.enabled {
                                            "--text-strong"
                                        } else {
                                            "--text-muted"
                                        }))
                                        .truncate()
                                        .child(name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color("--text-muted"))
                                        .child(status),
                                ),
                        )
                        .child(
                            chip(
                                format!("evl-srv-{guild_id}-voice"),
                                "Vocal",
                                cfg.enabled && cfg.voice,
                                26.,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    update_server(guild_id, |cfg| cfg.voice = !cfg.voice);
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            chip(
                                format!("evl-srv-{guild_id}-messages"),
                                "Messages",
                                cfg.enabled && cfg.messages,
                                26.,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    update_server(guild_id, |cfg| cfg.messages = !cfg.messages);
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            chip(
                                format!("evl-srv-{guild_id}-on"),
                                if cfg.enabled { "Activé" } else { "Désactivé" },
                                cfg.enabled,
                                26.,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    update_server(guild_id, |cfg| cfg.enabled = !cfg.enabled);
                                    cx.notify();
                                },
                            )),
                        ),
                );
            }
            let ids_voice = all_ids.clone();
            let ids_messages = all_ids.clone();
            let ids_on = all_ids.clone();
            let ids_off = all_ids;
            let voice_target = servers
                .iter()
                .any(|(_, _, cfg)| cfg.enabled && !cfg.voice);
            let messages_target = servers
                .iter()
                .any(|(_, _, cfg)| cfg.enabled && !cfg.messages);
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .px(px(20.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            chip(
                                "evl-keep",
                                if keep {
                                    "Garder au redémarrage : oui"
                                } else {
                                    "Garder au redémarrage : non"
                                },
                                keep,
                                28.,
                            )
                            .on_click(cx.listener(move |_, _, _, cx| {
                                set_switch("keepLogsOnRestart", !keep);
                                // Turned off: what an earlier run left on the disk goes now.
                                if keep {
                                    wipe_files();
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            chip(
                                "evl-bots",
                                if ignore {
                                    "Ignorer les bots : oui"
                                } else {
                                    "Ignorer les bots : non"
                                },
                                ignore,
                                28.,
                            )
                            .on_click(cx.listener(move |_, _, _, cx| {
                                set_switch("ignoreBots", !ignore);
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .px(px(20.))
                        .text_size(px(12.))
                        .text_color(color("--text-muted"))
                        .child(
                            "Le nombre maximal d'entrées se règle dans Réglages > Plugins > EventLogs. Rien n'est envoyé sur le réseau.",
                        ),
                )
                .child(
                    div()
                        .px(px(20.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(field(servers_ed))
                        .child(chip("evl-all-on", "Tout activer", false, 28.).on_click(
                            cx.listener(move |_, _, _, cx| {
                                update_servers(&ids_on, |cfg| *cfg = GuildCfg::default());
                                cx.notify();
                            }),
                        ))
                        .child(chip("evl-all-off", "Tout désactiver", false, 28.).on_click(
                            cx.listener(move |_, _, _, cx| {
                                update_servers(&ids_off, |cfg| {
                                    *cfg = GuildCfg {
                                        enabled: false,
                                        messages: false,
                                        voice: false,
                                    }
                                });
                                cx.notify();
                            }),
                        ))
                        .child(chip("evl-all-voice", "Vocal (tous)", false, 28.).on_click(
                            cx.listener(move |_, _, _, cx| {
                                update_servers(&ids_voice, |cfg| cfg.voice = voice_target);
                                cx.notify();
                            }),
                        ))
                        .child(
                            chip("evl-all-messages", "Messages (tous)", false, 28.).on_click(
                                cx.listener(move |_, _, _, cx| {
                                    update_servers(&ids_messages, |cfg| {
                                        cfg.messages = messages_target
                                    });
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(20.))
                        .text_size(px(12.))
                        .text_color(color("--text-muted"))
                        .child(format!("{enabled} / {total_servers} serveurs activés")),
                )
                .child(list)
                .into_any_element()
        } else {
            // The server the list is narrowed to, cycled by a click.
            let mut cycle: Vec<u64> = vec![0];
            cycle.extend(view.guilds.iter().map(|(id, _)| *id));
            let position = cycle.iter().position(|id| *id == guild).unwrap_or(0);
            let next_guild = cycle[(position + 1) % cycle.len()];
            let server_label = view
                .guilds
                .iter()
                .find(|(id, _)| *id == guild)
                .map(|(_, name)| format!("Serveur : {name}"))
                .unwrap_or_else(|| "Tous les serveurs".to_owned());

            let mut list = div()
                .id("phonyx-journal-list")
                .px(px(20.))
                .pb(px(12.))
                .max_h(px(400.))
                .overflow_y_scroll()
                .flex()
                .flex_col();
            if view.shown.is_empty() {
                list = list.child(
                    div()
                        .py(px(16.))
                        .text_size(px(13.))
                        .text_color(color("--text-muted"))
                        .child("Aucun événement"),
                );
            }
            for (index, entry) in view.shown.iter().enumerate() {
                let channel = entry.channel_id;
                let guild_of = entry.guild_id;
                let message = entry.message_id;
                let author = entry.author_id;
                let mut text = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .text_size(px(13.))
                    .text_color(color("--text-default"));
                match entry.kind {
                    Kind::MessageDelete => {
                        text = text.child(format!("Message : {}", entry.content));
                    }
                    Kind::MessageEdit => {
                        let before = if entry.extra.is_empty() {
                            "?"
                        } else {
                            entry.extra.as_str()
                        };
                        text = text
                            .child(
                                div()
                                    .text_color(color("--text-muted"))
                                    .child(format!("Avant : {before}")),
                            )
                            .child(format!("Après : {}", entry.content));
                    }
                    _ => {
                        if !entry.content.is_empty() {
                            text = text.child(entry.content.clone());
                        }
                    }
                }
                if !entry.files.is_empty() {
                    text = text.child(
                        div()
                            .text_color(color("--text-muted"))
                            .child(format!("Fichiers : {}", entry.files)),
                    );
                }
                let top = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .px(px(6.))
                            .h(px(18.))
                            .rounded(px(4.))
                            .flex()
                            .flex_none()
                            .items_center()
                            .bg(rgb(entry.kind.color()))
                            .text_size(px(11.))
                            .font_weight(FontWeight(700.))
                            .text_color(rgb(0xffffff))
                            .child(entry.label()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(160.))
                            .text_size(px(13.))
                            .font_weight(FontWeight(600.))
                            .text_color(color("--text-strong"))
                            .truncate()
                            .child(entry.author.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(12.))
                            .text_color(color("--text-muted"))
                            .truncate()
                            .child(place_text(entry)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(color("--text-muted"))
                            .child(entry.time.clone()),
                    );
                let mut buttons = div().flex().flex_col().flex_none().gap(px(4.));
                if channel != 0 {
                    buttons = buttons.child(
                        chip(
                            format!("evl-go-{index}"),
                            if message != 0 { "Aller au message" } else { "Aller au salon" },
                            false,
                            24.,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.event_log_goto(channel, guild_of, message, cx);
                        })),
                    );
                }
                if author != 0 {
                    buttons = buttons.child(
                        chip(format!("evl-id-{index}"), "Copier l'ID", false, 24.).on_click(
                            cx.listener(move |_, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    author.to_string(),
                                ));
                            }),
                        ),
                    );
                }
                list = list.child(
                    div()
                        .py(px(8.))
                        .border_b_1()
                        .border_color(color("--border-subtle"))
                        .flex()
                        .items_start()
                        .gap(px(10.))
                        .child(
                            div()
                                .w(px(28.))
                                .flex_none()
                                .child(self.active_now_avatar(author, 28., false, false, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(top)
                                .child(text),
                        )
                        .child(buttons),
                );
            }

            let last = view.pages - 1;
            let pager = div()
                .px(px(20.))
                .pb(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .child(chip("evl-page-first", "«", false, 26.).on_click(cx.listener(
                    |_, _, _, cx| {
                        UI.with(|ui| ui.borrow_mut().page = 0);
                        cx.notify();
                    },
                )))
                .child(chip("evl-page-prev", "‹", false, 26.).on_click(cx.listener(
                    move |_, _, _, cx| {
                        UI.with(|ui| ui.borrow_mut().page = page.saturating_sub(1));
                        cx.notify();
                    },
                )))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(color("--text-muted"))
                        .child(format!("{} / {}", page + 1, view.pages)),
                )
                .child(chip("evl-page-next", "›", false, 26.).on_click(cx.listener(
                    move |_, _, _, cx| {
                        UI.with(|ui| ui.borrow_mut().page = (page + 1).min(last));
                        cx.notify();
                    },
                )))
                .child(chip("evl-page-last", "»", false, 26.).on_click(cx.listener(
                    move |_, _, _, cx| {
                        UI.with(|ui| ui.borrow_mut().page = last);
                        cx.notify();
                    },
                )));

            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(20.))
                        .pb(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(chip("evl-server", server_label, guild != 0, 28.).on_click(
                            cx.listener(move |_, _, _, cx| {
                                UI.with(|ui| {
                                    let mut ui = ui.borrow_mut();
                                    ui.guild = next_guild;
                                    ui.page = 0;
                                });
                                cx.notify();
                            }),
                        ))
                        .child(field(search_ed)),
                )
                .child(list)
                .when(view.pages > 1, |column| column.child(pager))
                .into_any_element()
        };

        let copy_query = query.clone();
        let clear_label = if confirm {
            "Confirmer l'effacement"
        } else {
            "Effacer l'historique"
        };
        let card = plugin_modal::shell("phonyx-journal", 780.)
            .child(plugin_modal::header(
                "Journal des événements",
                Some(format!(
                    "{} entrées en mémoire, {} affichées. Gardé sur ce PC, jamais envoyé.",
                    view.total_all, view.total
                )),
                cx.listener(move |_, _, _, cx| close_ui(cx)),
            ))
            .child(tabs)
            .child(body)
            .child(plugin_modal::footer(vec![
                plugin_modal::secondary_button(
                    "phonyx-journal-copy",
                    "Copier",
                    cx.listener(move |_, _, _, cx| {
                        let text = {
                            let hub = lock();
                            hub.journal
                                .entries()
                                .iter()
                                .filter(|entry| events::matches(entry, tab, guild, &copy_query))
                                .map(Entry::dump)
                                .collect::<Vec<_>>()
                                .join("\n")
                        };
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }),
                ),
                plugin_modal::secondary_button(
                    "phonyx-journal-clear",
                    clear_label,
                    cx.listener(move |_, _, _, cx| {
                        if confirm {
                            clear_history();
                        }
                        UI.with(|ui| {
                            let mut ui = ui.borrow_mut();
                            ui.confirm_clear = !confirm;
                            ui.page = 0;
                        });
                        cx.notify();
                    }),
                ),
                plugin_modal::primary_button(
                    "phonyx-journal-close",
                    "Fermer",
                    cx.listener(move |_, _, _, cx| close_ui(cx)),
                ),
            ]));
        Some(
            plugin_modal::backdrop(
                "phonyx-journal-backdrop",
                card,
                cx.listener(move |_, _, _, cx| close_ui(cx)),
            )
            .into_any_element(),
        )
    }
}
