//! VoiceDictation, after Nightcord `src/nightcordplugins/voiceDictation` (GPL-3.0-or-later): speaks into the
//! message box. The recording is sent to Groq's transcription service with the key you give it, and nowhere else.

use super::super::Root;
use super::super::tooltip::{Side, Tip};
use super::super::{color, icon};
use crate::net::{Request, ServiceBody, ServicePart};
use crate::plugins;
use dc_voice::voice_recorder::Recorder;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

const ID: &str = "VoiceDictation";
const KEY: &str = "phonix-dictation";
const URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
const MODEL: &str = "whisper-large-v3-turbo";
/// A dictation stops by itself after this long.
const LONGEST_MS: u64 = 120_000;

thread_local! {
    static RECORDING: RefCell<Option<Recorder>> = const { RefCell::new(None) };
    /// The channel open when the recording in progress, or the one being transcribed, was started.
    static SPOKEN_IN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// Transcriptions in flight, by response key: the channel each was spoken in and its temp file.
    static PENDING: RefCell<HashMap<String, (Option<u64>, std::path::PathBuf)>> =
        RefCell::new(HashMap::new());
}

static REQUESTS: AtomicU64 = AtomicU64::new(1);

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

fn setting(key: &str) -> String {
    plugins::with(|state| state.value(ID, key))
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// A temp file of its own for one recording, never shared between requests.
fn audio_file(id: u64) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("phonyx-dictation-{}-{id}.ogg", std::process::id()))
}

impl Root {
    fn toggle_dictation(&mut self, cx: &mut Context<Self>) {
        let Some(recorder) = RECORDING.with(|slot| slot.borrow_mut().take()) else {
            if super::groq_key::api_key().is_empty() {
                self.put_app_toast(
                    "Ajoute ta clé Groq dans Paramètres, Phonyx, VoiceDictation.".to_owned(),
                    false,
                    cx,
                );
                return;
            }
            match Recorder::start_microphone() {
                Ok(recorder) => {
                    RECORDING.with(|slot| *slot.borrow_mut() = Some(recorder));
                    SPOKEN_IN.set(self.channel);
                    self.watch_dictation(cx);
                }
                Err(error) => self.put_app_toast(error.to_owned(), false, cx),
            }
            cx.notify();
            return;
        };
        cx.notify();
        let recording = match recorder.stop() {
            Ok(recording) if !recording.too_short() => recording,
            Ok(_) => return,
            Err(error) => {
                self.put_app_toast(error.to_owned(), false, cx);
                return;
            }
        };
        let id = REQUESTS.fetch_add(1, Ordering::Relaxed);
        let spoken_in = SPOKEN_IN.take();
        let path = audio_file(id);
        if std::fs::write(&path, recording.file).is_err() {
            let _ = std::fs::remove_file(&path);
            self.put_app_toast("Dictée non enregistrée.".to_owned(), false, cx);
            return;
        }
        let key = format!("{KEY}-{id}");
        let mut parts = vec![("model".to_owned(), ServicePart::Text(MODEL.to_owned()))];
        let language = setting("language");
        if !language.is_empty() {
            parts.push(("language".to_owned(), ServicePart::Text(language)));
        }
        parts.push((
            "file".to_owned(),
            ServicePart::File {
                path: path.clone(),
                name: "dictation.ogg".to_owned(),
                mime: "audio/ogg".to_owned(),
            },
        ));
        crate::plugins::note(ID);
        PENDING.with(|map| map.borrow_mut().insert(key.clone(), (spoken_in, path.clone())));
        let sent = self.requests.send(Request::PluginService {
            key,
            method: reqwest::Method::POST,
            url: URL.to_owned(),
            bearer: Some(super::groq_key::api_key()),
            body: ServiceBody::Form(parts),
            exchange: false,
        });
        if sent.is_err() {
            PENDING.with(|map| map.borrow_mut().retain(|_, (_, file)| *file != path));
            let _ = std::fs::remove_file(&path);
        }
    }

    /// While the microphone is open: closes it when the plugin is turned off, and ends a long dictation. The
    /// button can be off screen (settings, a channel without a message box), so neither relies on it.
    fn watch_dictation(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                let watching = this.update(cx, |this, cx| {
                    let Some(elapsed) =
                        RECORDING.with(|slot| slot.borrow().as_ref().map(Recorder::elapsed_ms))
                    else {
                        return false;
                    };
                    if !on() {
                        RECORDING.with(|slot| slot.borrow_mut().take());
                        cx.notify();
                        return false;
                    }
                    if elapsed >= LONGEST_MS {
                        this.toggle_dictation(cx);
                        return false;
                    }
                    true
                });
                if !watching.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Groq's answer. Returns whether `key` was the dictation's.
    pub(in crate::ui) fn voice_dictation_fetched(
        &mut self,
        key: &str,
        body: &Value,
        cx: &mut Context<Self>,
    ) -> bool {
        if !key.starts_with(KEY) {
            return false;
        }
        // Only this request's own file and channel; an unknown key is a stale or foreign answer.
        let Some((spoken_in, file)) = PENDING.with(|map| map.borrow_mut().remove(key)) else {
            return true;
        };
        let _ = std::fs::remove_file(file);
        let text = body["body"]["text"].as_str().map(str::trim).unwrap_or("");
        if body["ok"].as_bool() != Some(true) || text.is_empty() {
            self.put_app_toast("La transcription a échoué.".to_owned(), false, cx);
            return true;
        }
        // Never into another conversation than the one it was spoken in, and never to the clipboard.
        if spoken_in.is_none() || spoken_in != self.channel {
            self.put_app_toast(
                "Tu as changé de salon : le texte dicté a été abandonné.".to_owned(),
                true,
                cx,
            );
            return true;
        }
        let current = self.composer.read(cx).text();
        let gap = if current.is_empty() || current.ends_with(' ') {
            ""
        } else {
            " "
        };
        let next = format!("{current}{gap}{text}");
        self.composer.update(cx, |composer, _| composer.set_text(&next));
        cx.notify();
        true
    }

    pub(in crate::ui) fn voice_dictation_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !on() {
            return None;
        }
        let recording = RECORDING.with(|slot| slot.borrow().is_some());
        let button = div()
            .id("voice-dictation-btn")
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(color("--background-mod-subtle")))
            .child(icon(
                "plugin_mic",
                18.,
                if recording {
                    "--text-brand"
                } else {
                    "--interactive-icon-default"
                },
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tip = None;
                this.toggle_dictation(cx);
            }));
        Some(
            self.with_tip(
                "voice-dictation-tip",
                Tip::text(
                    if recording {
                        "Arrêter la dictée"
                    } else {
                        "Dictée vocale"
                    },
                    Side::Top,
                ),
                button,
                cx,
            )
            .into_any_element(),
        )
    }
}
