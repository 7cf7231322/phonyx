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
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const ID: &str = "ExportDM";
const KEY: &str = "phonix-export:";
const PAGE: usize = 100;

/// An export under way. Each history page is rendered as it arrives and appended to a temporary spool file, so
/// memory only holds counters and one (offset, length) pair per page; the spool is removed when this is dropped,
/// whether the export finished, failed or was abandoned.
struct Export {
    channel: Id,
    spool: PathBuf,
    file: Option<File>,
    /// Where each page's text starts in the spool and how long it is, in the order the pages arrived (newest first).
    pages: Vec<(u64, u64)>,
    written: u64,
    count: usize,
}

impl Export {
    fn new(channel: Id, spool: PathBuf) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&spool)?;
        Ok(Self {
            channel,
            spool,
            file: Some(file),
            pages: Vec::new(),
            written: 0,
            count: 0,
        })
    }

    /// Appends one page (newest first, as the service answers) to the spool. False when it could not be written.
    fn push(&mut self, answer: &[Value]) -> bool {
        let text = transcript(answer);
        let Some(file) = self.file.as_mut() else {
            return false;
        };
        if file.write_all(text.as_bytes()).is_err() {
            return false;
        }
        let len = text.len() as u64;
        self.pages.push((self.written, len));
        self.written += len;
        self.count += answer.len();
        true
    }
}

impl Drop for Export {
    fn drop(&mut self) {
        // The handle goes first: Windows refuses to delete a file that is still open.
        drop(self.file.take());
        let _ = std::fs::remove_file(&self.spool);
    }
}

/// The conversation being exported, if any.
static RUNNING: Mutex<Option<Export>> = Mutex::new(None);

/// A name nobody else uses under the temporary directory.
fn spool_path(channel: Id) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!(
        "phonyx-export-{}-{nanos}-{channel}.spool",
        std::process::id()
    ))
}

/// Writes the whole transcript, oldest message first, to `<path>.part` and renames it to `path`. The pages are read
/// back from the spool last to first (each page is already oldest first), one page in memory at a time.
fn assemble(export: &Export, path: &Path) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let result = write_part(export, &part).and_then(|()| std::fs::rename(&part, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn write_part(export: &Export, part: &Path) -> std::io::Result<()> {
    let mut spool = File::open(&export.spool)?;
    let mut out = std::io::BufWriter::new(File::create(part)?);
    let mut buffer: Vec<u8> = Vec::new();
    for &(start, len) in export.pages.iter().rev() {
        spool.seek(SeekFrom::Start(start))?;
        buffer.clear();
        buffer.resize(len as usize, 0);
        spool.read_exact(&mut buffer)?;
        out.write_all(&buffer)?;
    }
    out.flush()?;
    Ok(())
}

/// The export's final step, for a worker thread: the free name in `folder`, the file, and the spool's removal when
/// `export` goes out of scope. Whether the file was written.
fn finish(export: Export, folder: &Path, name: &str) -> bool {
    let mut export = export;
    drop(export.file.take());
    let _ = std::fs::create_dir_all(folder);
    let path = free_path(folder, name);
    assemble(&export, &path).is_ok()
}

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
        let export = match Export::new(channel, spool_path(channel)) {
            Ok(export) => export,
            Err(_) => {
                drop(running);
                self.put_app_toast("L'export n'a pas pu être préparé.".to_owned(), false, cx);
                return;
            }
        };
        *running = Some(export);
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
        let Some(export) = running.as_mut() else {
            return true;
        };
        if export.channel != channel {
            return true;
        }
        let mut ok = body["ok"].as_bool() == Some(true) && body["body"].is_array();
        if ok && let Some(answer) = body["body"].as_array() {
            if export.push(answer) {
                if answer.len() == PAGE
                    && let Some(before) = answer.last().and_then(|last| last["id"].as_str())
                {
                    let _ = self.requests.send(page(channel, Some(before)));
                    return true;
                }
            } else {
                ok = false;
            }
        }
        let Some(export) = running.take() else {
            return true;
        };
        drop(running);
        let title = self
            .dm_user(channel)
            .and_then(|user| self.stores.users.get(&user))
            .map_or_else(|| format!("groupe-{channel}"), |user| user.username.clone());
        let Some(folder) = crate::storage::home_dir().map(|home| home.join("Downloads")) else {
            self.put_app_toast("Dossier Téléchargements introuvable.".to_owned(), false, cx);
            return true;
        };
        let count = export.count;
        let name = file_name(&title);
        // The file is assembled from the spool on a worker so a long conversation does not freeze the window.
        let work = cx
            .background_executor()
            .spawn(async move { finish(export, &folder, &name) });
        cx.spawn(async move |this, cx| {
            let written = work.await;
            let _ = this.update(cx, |this, cx| {
                let note = match (written, ok) {
                    (false, _) => "L'export n'a pas pu être écrit.".to_owned(),
                    (true, true) => format!("{count} messages exportés dans Téléchargements."),
                    (true, false) => {
                        format!("Export interrompu : seuls {count} messages ont été enregistrés.")
                    }
                };
                this.put_app_toast(note, written && ok, cx);
            });
        })
        .detach();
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

    #[test]
    fn the_spool_assembles_to_the_same_file_and_is_removed() {
        let message = |n: u32| json!({"timestamp": format!("t{n}"), "content": format!("m{n}"), "author": {"username": "u"}});
        // Two pages, each newest first, the second page older than the first.
        let first: Vec<Value> = vec![message(4), message(3)];
        let second: Vec<Value> = vec![message(2), message(1)];
        let all: Vec<Value> = first.iter().chain(second.iter()).cloned().collect();
        let folder = std::env::temp_dir().join(format!("phonyx-export-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let channel = "1".parse::<Id>().unwrap();
        let spool = folder.join("test.spool");
        let mut export = Export::new(channel, spool.clone()).unwrap();
        assert!(export.push(&first));
        assert!(export.push(&second));
        assert_eq!(export.count, 4);
        assert!(finish(export, &folder, "out.txt"));
        let out = folder.join("out.txt");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), transcript(&all));
        assert!(!folder.join("out.txt.part").exists());
        assert!(!spool.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
