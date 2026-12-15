//! EventLogs, after Nightcord `src/nightcordplugins/eventLogs` (GPL-3.0-or-later): a journal of what happened around
//! you, kept on this PC. This file holds the data of the journal (what an entry is, the filters, the per-server
//! switches and the one-line-per-entry file format); the gateway hooks and the window are in
//! `ui/plugin_hooks/events_journal.rs`.

use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

/// The most entries the journal holds in memory, whatever "Max Logs Limit" says (0 there means up to this).
pub(crate) const MEMORY_CAP: usize = 5000;
/// The most entries read back from the disk, and so the most that stay on it (`MAX_PERSISTENT_LOGS` of the original).
pub(crate) const PERSISTENT_CAP: usize = 2000;
/// Entries shown on one page of the window (`PAGE_SIZE`).
pub(crate) const PAGE_SIZE: usize = 40;
/// Two entries that say the same thing this close together (milliseconds) are one event delivered twice.
const REPEAT_MS: i64 = 2000;

/// What happened (the original's `LogType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    MessageDelete,
    MessageEdit,
    VoiceJoin,
    VoiceLeave,
    VoiceMove,
    VoiceMute,
    VoiceDeaf,
    VoiceStream,
    VoiceMuteMod,
    FriendAdd,
    FriendRemove,
    FriendRequest,
    FriendRequestCancel,
    Block,
    Unblock,
    GuildMemberAdd,
    GuildMemberRemove,
    GuildBan,
    GuildUnban,
    GuildTimeout,
    GuildKick,
    UserDisconnect,
    Ping,
}

impl Kind {
    pub(crate) const ALL: [Kind; 23] = [
        Kind::MessageDelete,
        Kind::MessageEdit,
        Kind::VoiceJoin,
        Kind::VoiceLeave,
        Kind::VoiceMove,
        Kind::VoiceMute,
        Kind::VoiceDeaf,
        Kind::VoiceStream,
        Kind::VoiceMuteMod,
        Kind::FriendAdd,
        Kind::FriendRemove,
        Kind::FriendRequest,
        Kind::FriendRequestCancel,
        Kind::Block,
        Kind::Unblock,
        Kind::GuildMemberAdd,
        Kind::GuildMemberRemove,
        Kind::GuildBan,
        Kind::GuildUnban,
        Kind::GuildTimeout,
        Kind::GuildKick,
        Kind::UserDisconnect,
        Kind::Ping,
    ];

    /// The original's type string, which is also what the file keeps.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Kind::MessageDelete => "message_delete",
            Kind::MessageEdit => "message_edit",
            Kind::VoiceJoin => "voice_join",
            Kind::VoiceLeave => "voice_leave",
            Kind::VoiceMove => "voice_move",
            Kind::VoiceMute => "voice_mute",
            Kind::VoiceDeaf => "voice_deaf",
            Kind::VoiceStream => "voice_stream",
            Kind::VoiceMuteMod => "voice_mute_mod",
            Kind::FriendAdd => "friend_add",
            Kind::FriendRemove => "friend_remove",
            Kind::FriendRequest => "friend_request",
            Kind::FriendRequestCancel => "friend_request_cancel",
            Kind::Block => "block",
            Kind::Unblock => "unblock",
            Kind::GuildMemberAdd => "guild_member_add",
            Kind::GuildMemberRemove => "guild_member_remove",
            Kind::GuildBan => "guild_ban",
            Kind::GuildUnban => "guild_unban",
            Kind::GuildTimeout => "guild_timeout",
            Kind::GuildKick => "guild_kick",
            Kind::UserDisconnect => "user_disconnect",
            Kind::Ping => "ping",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|kind| kind.key() == key)
    }

    /// The badge text (`CFG` of the original).
    pub(crate) fn label(self) -> &'static str {
        match self {
            Kind::MessageDelete => "Supprimé",
            Kind::MessageEdit => "Modifié",
            Kind::VoiceJoin => "Vocal +",
            Kind::VoiceLeave => "Vocal -",
            Kind::VoiceMove => "Déplacé",
            Kind::VoiceMute => "Micro",
            Kind::VoiceDeaf => "Casque",
            Kind::VoiceStream => "Stream",
            Kind::VoiceMuteMod => "Muet",
            Kind::FriendAdd => "Ami +",
            Kind::FriendRemove => "Ami -",
            Kind::FriendRequest => "Demande",
            Kind::FriendRequestCancel => "Annulée",
            Kind::Block => "Bloqué",
            Kind::Unblock => "Débloqué",
            Kind::GuildMemberAdd => "Arrivé",
            Kind::GuildMemberRemove => "Parti",
            Kind::GuildBan => "Banni",
            Kind::GuildUnban => "Débanni",
            Kind::GuildTimeout => "Timeout",
            Kind::GuildKick => "Expulsé",
            Kind::UserDisconnect => "Déconnecté",
            Kind::Ping => "Ping",
        }
    }

    /// The badge colour (`0xRRGGBB`).
    pub(crate) fn color(self) -> u32 {
        match self {
            Kind::MessageDelete
            | Kind::VoiceMuteMod
            | Kind::FriendRemove
            | Kind::Block
            | Kind::GuildMemberRemove
            | Kind::GuildBan
            | Kind::GuildKick => 0xed4245,
            Kind::MessageEdit | Kind::VoiceMute | Kind::VoiceDeaf | Kind::GuildTimeout => 0xfaa61a,
            Kind::VoiceJoin
            | Kind::FriendAdd
            | Kind::Unblock
            | Kind::GuildMemberAdd
            | Kind::GuildUnban => 0x3ba55c,
            Kind::VoiceMove | Kind::VoiceStream | Kind::FriendRequest => 0x5865f2,
            Kind::VoiceLeave | Kind::FriendRequestCancel | Kind::UserDisconnect => 0x747f8d,
            Kind::Ping => 0xeb459f,
        }
    }

    /// Kept on the disk when "keep logs on restart" is on (`PERSISTENT_TYPES`).
    pub(crate) fn persistent(self) -> bool {
        matches!(
            self,
            Kind::Ping
                | Kind::MessageDelete
                | Kind::MessageEdit
                | Kind::FriendAdd
                | Kind::FriendRemove
                | Kind::FriendRequest
                | Kind::FriendRequestCancel
                | Kind::Block
                | Kind::Unblock
        )
    }

    /// Counted on the header button until the window is opened (`NOTIF_TYPES`).
    pub(crate) fn notifies(self) -> bool {
        matches!(
            self,
            Kind::Ping
                | Kind::FriendAdd
                | Kind::FriendRemove
                | Kind::FriendRequest
                | Kind::FriendRequestCancel
                | Kind::Block
                | Kind::Unblock
        )
    }

    pub(crate) fn is_voice(self) -> bool {
        matches!(
            self,
            Kind::VoiceJoin
                | Kind::VoiceLeave
                | Kind::VoiceMove
                | Kind::VoiceMute
                | Kind::VoiceDeaf
                | Kind::VoiceStream
                | Kind::VoiceMuteMod
        )
    }

    /// `FRIENDS_SET`.
    pub(crate) fn is_friends(self) -> bool {
        matches!(
            self,
            Kind::FriendAdd
                | Kind::FriendRemove
                | Kind::FriendRequest
                | Kind::FriendRequestCancel
                | Kind::Block
                | Kind::Unblock
        )
    }

    /// `GUILD_SET`.
    pub(crate) fn is_guild(self) -> bool {
        matches!(
            self,
            Kind::GuildMemberAdd
                | Kind::GuildMemberRemove
                | Kind::GuildBan
                | Kind::GuildUnban
                | Kind::GuildTimeout
                | Kind::GuildKick
                | Kind::UserDisconnect
        )
    }
}

/// One thing that happened.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub kind: Kind,
    /// Unix milliseconds.
    pub at: i64,
    /// The time as the window shows it.
    pub time: String,
    /// The text of the event (what a deleted message said, what an edit became, what a person did).
    pub content: String,
    /// What an edit said before, or `"self"` / `"them"` for a friend removal.
    pub extra: String,
    /// The names of the files a message carried.
    pub files: String,
    pub author_id: u64,
    pub author: String,
    pub channel_id: u64,
    pub channel: String,
    pub guild_id: u64,
    pub guild: String,
    /// The message the entry is about (0 when it is about no message).
    pub message_id: u64,
    /// The event happened in the voice channel you were in (`isMyVoice`).
    pub mine: bool,
    /// Not seen in the window yet (not kept on the disk).
    pub unread: bool,
}

impl Entry {
    pub(crate) fn new(kind: Kind) -> Self {
        Self {
            kind,
            at: 0,
            time: String::new(),
            content: String::new(),
            extra: String::new(),
            files: String::new(),
            author_id: 0,
            author: String::new(),
            channel_id: 0,
            channel: String::new(),
            guild_id: 0,
            guild: String::new(),
            message_id: 0,
            mine: false,
            unread: false,
        }
    }

    /// The badge text: a friend who removed you reads differently from a friend you removed.
    pub(crate) fn label(&self) -> &'static str {
        if self.kind == Kind::FriendRemove && self.extra == "them" {
            "T'a retiré"
        } else {
            self.kind.label()
        }
    }

    /// The one-line form for the file and the clipboard (the `.txt` export of the original).
    pub(crate) fn dump(&self) -> String {
        let author = if self.author.is_empty() {
            "?"
        } else {
            self.author.as_str()
        };
        let id = if self.author_id != 0 {
            format!(" ({})", self.author_id)
        } else {
            String::new()
        };
        let channel = if self.channel.is_empty() {
            String::new()
        } else {
            format!(" #{}", self.channel)
        };
        let guild = if self.guild.is_empty() {
            String::new()
        } else {
            format!(" [{}]", self.guild)
        };
        let message = if self.message_id != 0 {
            format!(" [ID:{}]", self.message_id)
        } else {
            String::new()
        };
        let body = if self.kind == Kind::MessageEdit {
            format!("Avant : {} | Après : {}", self.extra, self.content)
        } else if self.files.is_empty() {
            self.content.clone()
        } else {
            format!("{} (fichiers : {})", self.content, self.files)
        };
        format!(
            "[{}] [{}] {author}{id}{channel}{guild}{message}: {body}",
            self.time,
            self.label()
        )
        .replace(['\r', '\n'], " ")
    }

    /// The line the disk keeps: one JSON object, on one line.
    pub(crate) fn to_line(&self) -> String {
        json!({
            "k": self.kind.key(),
            "at": self.at,
            "time": self.time,
            "content": self.content,
            "extra": self.extra,
            "files": self.files,
            "aid": self.author_id,
            "author": self.author,
            "cid": self.channel_id,
            "channel": self.channel,
            "gid": self.guild_id,
            "guild": self.guild,
            "mid": self.message_id,
        })
        .to_string()
    }

    /// The entry of a line of the file (`None` for a line that is not one, or of a kind that is not kept).
    pub(crate) fn from_line(line: &str) -> Option<Entry> {
        let value: Value = serde_json::from_str(line.trim()).ok()?;
        let kind = Kind::from_key(value["k"].as_str()?)?;
        if !kind.persistent() {
            return None;
        }
        let text = |key: &str| value[key].as_str().unwrap_or("").to_owned();
        let number = |key: &str| value[key].as_u64().unwrap_or(0);
        let mut entry = Entry::new(kind);
        entry.at = value["at"].as_i64().unwrap_or(0);
        entry.time = text("time");
        entry.content = text("content");
        entry.extra = text("extra");
        entry.files = text("files");
        entry.author_id = number("aid");
        entry.author = text("author");
        entry.channel_id = number("cid");
        entry.channel = text("channel");
        entry.guild_id = number("gid");
        entry.guild = text("guild");
        entry.message_id = number("mid");
        Some(entry)
    }
}

/// The entries in memory, newest first.
#[derive(Default)]
pub(crate) struct Journal {
    entries: VecDeque<Entry>,
}

impl Journal {
    /// Adds an entry at the front. `limit` is "Max Logs Limit" (0: as many as [`MEMORY_CAP`]). Returns false, and
    /// adds nothing, for an entry that repeats one that was just added.
    pub(crate) fn push(&mut self, mut entry: Entry, limit: usize) -> bool {
        let repeated = self.entries.iter().take(8).any(|known| {
            known.kind == entry.kind
                && known.author_id == entry.author_id
                && known.channel_id == entry.channel_id
                && known.guild_id == entry.guild_id
                && known.message_id == entry.message_id
                && known.content == entry.content
                && known.extra == entry.extra
                && (entry.at - known.at).abs() < REPEAT_MS
        });
        if repeated {
            return false;
        }
        entry.unread = entry.kind.notifies();
        self.entries.push_front(entry);
        let cap = if limit == 0 {
            MEMORY_CAP
        } else {
            limit.min(MEMORY_CAP)
        };
        self.entries.truncate(cap);
        true
    }

    /// Entries read back from the disk, oldest first, go behind what is already there.
    pub(crate) fn restore(&mut self, older_first: Vec<Entry>) {
        for entry in older_first {
            self.entries.push_back(entry);
        }
        // `older_first` came after the entries of this run in time order only when it was read at start: keep the
        // newest first anyway.
        self.entries
            .make_contiguous()
            .sort_by(|a, b| b.at.cmp(&a.at));
        self.entries.truncate(MEMORY_CAP);
    }

    pub(crate) fn entries(&self) -> &VecDeque<Entry> {
        &self.entries
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn unread(&self) -> usize {
        self.entries.iter().filter(|entry| entry.unread).count()
    }

    pub(crate) fn mark_read(&mut self) {
        for entry in &mut self.entries {
            entry.unread = false;
        }
    }
}

/// The tabs of the window (`FILTERS` of the original, and the `guild` filter it has no tab for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    All,
    Deleted,
    Edited,
    Voice,
    MyVoice,
    Friends,
    Server,
    Ping,
    Setting,
}

impl Tab {
    pub(crate) const ALL: [Tab; 9] = [
        Tab::All,
        Tab::Deleted,
        Tab::Edited,
        Tab::Voice,
        Tab::MyVoice,
        Tab::Friends,
        Tab::Server,
        Tab::Ping,
        Tab::Setting,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Tab::All => "Tout",
            Tab::Deleted => "Supprimés",
            Tab::Edited => "Modifiés",
            Tab::Voice => "Vocal",
            Tab::MyVoice => "Mon vocal",
            Tab::Friends => "Amis",
            Tab::Server => "Serveurs",
            Tab::Ping => "Pings",
            Tab::Setting => "Réglages",
        }
    }
}

/// Whether an entry shows under a tab, a server (0: every one) and a search text (already in lower case).
pub(crate) fn matches(entry: &Entry, tab: Tab, guild: u64, query: &str) -> bool {
    let in_tab = match tab {
        Tab::All | Tab::Setting => true,
        Tab::Deleted => entry.kind == Kind::MessageDelete,
        Tab::Edited => entry.kind == Kind::MessageEdit,
        Tab::Voice => entry.kind.is_voice(),
        Tab::MyVoice => entry.mine,
        Tab::Friends => entry.kind.is_friends(),
        Tab::Server => entry.kind.is_guild(),
        Tab::Ping => entry.kind == Kind::Ping,
    };
    if !in_tab || (guild != 0 && entry.guild_id != guild) {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    entry.content.to_lowercase().contains(query)
        || entry.extra.to_lowercase().contains(query)
        || entry.author.to_lowercase().contains(query)
        || entry.channel.to_lowercase().contains(query)
        || entry.guild.to_lowercase().contains(query)
        || entry.files.to_lowercase().contains(query)
        || (entry.message_id != 0 && entry.message_id.to_string().contains(query))
        || (entry.author_id != 0 && entry.author_id.to_string().contains(query))
}

/// What the journal logs of one server (`GuildLogConfig`): all three on until changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GuildCfg {
    pub enabled: bool,
    pub messages: bool,
    pub voice: bool,
}

impl Default for GuildCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            messages: true,
            voice: true,
        }
    }
}

/// The per-server switches, by server id.
#[derive(Default)]
pub(crate) struct Configs {
    by_guild: HashMap<u64, GuildCfg>,
}

impl Configs {
    pub(crate) fn get(&self, guild: u64) -> GuildCfg {
        self.by_guild.get(&guild).copied().unwrap_or_default()
    }

    pub(crate) fn set(&mut self, guild: u64, cfg: GuildCfg) {
        if cfg == GuildCfg::default() {
            self.by_guild.remove(&guild);
        } else {
            self.by_guild.insert(guild, cfg);
        }
    }

    /// Anything of this server is logged (`isGuildLoggingEnabled`); a place outside any server (0) always is.
    pub(crate) fn logs(&self, guild: u64) -> bool {
        guild == 0 || self.get(guild).enabled
    }

    /// `isGuildMessagesEnabled`.
    pub(crate) fn messages(&self, guild: u64) -> bool {
        guild == 0 || {
            let cfg = self.get(guild);
            cfg.enabled && cfg.messages
        }
    }

    /// `isGuildVoiceEnabled`.
    pub(crate) fn voice(&self, guild: u64) -> bool {
        guild == 0 || {
            let cfg = self.get(guild);
            cfg.enabled && cfg.voice
        }
    }

    pub(crate) fn to_value(&self) -> Value {
        let mut map = serde_json::Map::new();
        for (guild, cfg) in &self.by_guild {
            map.insert(
                guild.to_string(),
                json!({"enabled": cfg.enabled, "messages": cfg.messages, "voice": cfg.voice}),
            );
        }
        Value::Object(map)
    }

    pub(crate) fn from_value(value: &Value) -> Self {
        let mut configs = Configs::default();
        if let Some(map) = value.as_object() {
            for (key, cfg) in map {
                let Ok(guild) = key.parse::<u64>() else {
                    continue;
                };
                configs.set(
                    guild,
                    GuildCfg {
                        enabled: cfg["enabled"].as_bool().unwrap_or(true),
                        messages: cfg["messages"].as_bool().unwrap_or(true),
                        voice: cfg["voice"].as_bool().unwrap_or(true),
                    },
                );
            }
        }
        configs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: Kind, at: i64, content: &str) -> Entry {
        let mut entry = Entry::new(kind);
        entry.at = at;
        entry.content = content.to_owned();
        entry
    }

    #[test]
    fn keeps_the_newest_first_and_skips_a_repeat() {
        let mut journal = Journal::default();
        assert!(journal.push(entry(Kind::Ping, 10_000, "a"), 0));
        assert!(!journal.push(entry(Kind::Ping, 10_500, "a"), 0));
        assert!(journal.push(entry(Kind::Ping, 20_000, "a"), 0));
        assert!(journal.push(entry(Kind::MessageDelete, 20_100, "b"), 0));
        let contents: Vec<&str> = journal
            .entries()
            .iter()
            .map(|entry| entry.content.as_str())
            .collect();
        assert_eq!(contents, ["b", "a", "a"]);
    }

    #[test]
    fn stays_bounded_by_the_limit_and_the_buffer() {
        let mut journal = Journal::default();
        for i in 0..30 {
            journal.push(entry(Kind::MessageDelete, i * 10_000, &i.to_string()), 10);
        }
        assert_eq!(journal.len(), 10);
        let mut journal = Journal::default();
        for i in 0..(MEMORY_CAP as i64 + 20) {
            journal.push(entry(Kind::MessageDelete, i * 10_000, &i.to_string()), 0);
        }
        assert_eq!(journal.len(), MEMORY_CAP);
    }

    #[test]
    fn counts_and_clears_what_was_not_seen() {
        let mut journal = Journal::default();
        journal.push(entry(Kind::Ping, 1, "a"), 0);
        journal.push(entry(Kind::VoiceJoin, 100_000, "b"), 0);
        assert_eq!(journal.unread(), 1);
        journal.mark_read();
        assert_eq!(journal.unread(), 0);
        journal.clear();
        assert_eq!(journal.len(), 0);
    }

    #[test]
    fn a_line_of_the_file_reads_back() {
        let mut first = entry(Kind::MessageEdit, 5, "after \"quoted\"\nsecond line");
        first.extra = "before".to_owned();
        first.author_id = 42;
        first.author = "ann".to_owned();
        first.message_id = 7;
        let line = first.to_line();
        assert!(!line.contains('\n'));
        let back = Entry::from_line(&line).expect("a line");
        assert_eq!(back.content, first.content);
        assert_eq!(back.extra, "before");
        assert_eq!(back.author_id, 42);
        assert_eq!(back.message_id, 7);
        assert!(Entry::from_line("not json").is_none());
        // Voice entries are not kept on the disk, so a line of one is not read back.
        assert!(Entry::from_line(&entry(Kind::VoiceJoin, 1, "x").to_line()).is_none());
    }

    #[test]
    fn filters_follow_the_tabs() {
        let mut voice = entry(Kind::VoiceMute, 1, "Micro coupé");
        voice.mine = true;
        voice.guild_id = 9;
        assert!(matches(&voice, Tab::Voice, 0, ""));
        assert!(matches(&voice, Tab::MyVoice, 0, ""));
        assert!(!matches(&voice, Tab::Friends, 0, ""));
        assert!(!matches(&voice, Tab::Voice, 8, ""));
        assert!(matches(&voice, Tab::All, 9, "micro"));
        assert!(!matches(&voice, Tab::All, 9, "absent"));
        let mut removed = entry(Kind::FriendRemove, 1, "x");
        removed.extra = "them".to_owned();
        assert_eq!(removed.label(), "T'a retiré");
        removed.extra = "self".to_owned();
        assert_eq!(removed.label(), "Ami -");
    }

    #[test]
    fn server_switches_default_to_on_and_round_trip() {
        let mut configs = Configs::default();
        assert!(configs.messages(5) && configs.voice(5) && configs.logs(5));
        configs.set(
            5,
            GuildCfg {
                enabled: true,
                messages: false,
                voice: true,
            },
        );
        assert!(!configs.messages(5));
        assert!(configs.voice(5));
        assert!(configs.messages(0));
        let back = Configs::from_value(&configs.to_value());
        assert!(!back.messages(5));
        configs.set(5, GuildCfg::default());
        assert_eq!(configs.to_value(), json!({}));
    }

    #[test]
    fn every_kind_has_a_key_that_reads_back() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
        }
    }
}
