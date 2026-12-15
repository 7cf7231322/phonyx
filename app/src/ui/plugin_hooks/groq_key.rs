//! The Groq API key shared by AiSummarizer and VoiceDictation. It lives in the system credential store
//! (`dc-auth::credentials::Store`, Windows Credential Manager), never in `storage.json`, like FileUpload's secrets.
//! A key an older version saved as the plugins' plain `apiKey` setting moves there once and is blanked.

use super::super::{Root, color, editor_style};
use super::action_chip;
use crate::editor::Editor;
use crate::plugins;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use serde_json::Value;
use std::cell::RefCell;

const STORE: &str = "phonyx-plugins";
/// The credential entry name; `groqApiKey` is the secret's name, FileUpload's entries are `file-upload-<key>`.
const ENTRY: &str = "groq-apiKey";
/// The plugins whose plain `apiKey` setting an older version filled, the first one's key winning.
const LEGACY_IDS: [&str; 2] = ["AiSummarizer", "VoiceDictation"];

fn credential_store() -> dc_auth::credentials::Store {
    dc_auth::credentials::Store::new(match dc_auth::credentials::profile() {
        Some(profile) => format!("{STORE}-{profile}"),
        None => STORE.to_owned(),
    })
}

#[derive(Default)]
struct KeyState {
    loaded: bool,
    loading: bool,
    /// Set once the user saved or cleared a key here, so a slower load never overwrites it.
    edited: bool,
    key: String,
}

thread_local! {
    static STATE: RefCell<KeyState> = RefCell::new(KeyState::default());
    static FIELD: RefCell<Option<Entity<Editor>>> = const { RefCell::new(None) };
}

/// The non-empty plain `apiKey` settings of the two plugins.
fn legacy_keys() -> Vec<String> {
    let mut out = Vec::new();
    for id in LEGACY_IDS {
        let value = plugins::with(|state| state.value(id, "apiKey"))
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if !value.is_empty() {
            out.push(value);
        }
    }
    out
}

fn blank_legacy() {
    let empty = Value::String(String::new());
    plugins::update(|st| {
        for id in LEGACY_IDS {
            st.set_value(id, "apiKey", &empty);
        }
    });
}

/// Reads the stored key; moves `legacy` into the store when it holds none. Returns the key to use and whether the
/// plain settings may be blanked (the key is safely stored).
fn load_and_migrate(legacy: Vec<String>) -> (String, bool) {
    let store = credential_store();
    let loaded = store.load(ENTRY);
    let key = match &loaded {
        Ok(Some(tok)) => tok.expose().trim().to_owned(),
        _ => String::new(),
    };
    if legacy.is_empty() {
        return (key, false);
    }
    if loaded.is_err() {
        // The store could not be read: keep the plain setting and use it for now.
        return (legacy[0].clone(), false);
    }
    if !key.is_empty() {
        return (key, true);
    }
    let first = legacy[0].clone();
    let tok = dc_proto::secrets::Token::new(first.clone());
    if store.save(ENTRY, &tok).is_err() {
        tracing::warn!("the Groq key was not moved to the credential store");
        return (first, false);
    }
    (first, true)
}

/// The key both plugins send as their bearer; empty when none is saved. Loads (and migrates) on first use.
pub(in crate::ui) fn api_key() -> String {
    let loaded = STATE.with(|s| s.borrow().loaded);
    if !loaded && !cfg!(feature = "capture") {
        let (key, blank) = load_and_migrate(legacy_keys());
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if !st.edited {
                st.key = key;
            }
            st.loading = false;
            st.loaded = true;
        });
        if blank {
            blank_legacy();
        }
    }
    STATE.with(|s| s.borrow().key.clone())
}

/// Saves `value` (empty clears it) in memory and in the credential store.
fn save_key(value: String) {
    let value = value.trim().to_owned();
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.key = value.clone();
        st.edited = true;
        st.loaded = true;
        st.loading = false;
    });
    if !legacy_keys().is_empty() {
        blank_legacy();
    }
    if cfg!(feature = "capture") {
        return;
    }
    std::thread::spawn(move || {
        if value.is_empty() {
            let _ = credential_store().forget(ENTRY);
        } else {
            let tok = dc_proto::secrets::Token::new(value);
            if credential_store().save(ENTRY, &tok).is_err() {
                tracing::warn!("the Groq key was not stored");
            }
        }
    });
}

/// The entry field. It is masked and always starts empty: the saved key is never put into it.
fn field(cx: &mut Context<Root>) -> Entity<Editor> {
    FIELD.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                cx.new(|cx| {
                    let mut e = Editor::new(editor_style(), cx);
                    e.set_single_line(true);
                    e.set_masked(true);
                    e.set_placeholder("Paste a Groq API key".to_owned());
                    e
                })
            })
            .clone()
    })
}

impl Root {
    /// Loads the stored key (and migrates an old plain one) off the UI thread, once.
    fn groq_key_ensure(&self, cx: &mut Context<Self>) {
        let start = STATE.with(|s| {
            let mut st = s.borrow_mut();
            if st.loaded || st.loading {
                false
            } else {
                st.loading = true;
                true
            }
        });
        if !start {
            return;
        }
        if cfg!(feature = "capture") {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.loading = false;
                st.loaded = true;
            });
            return;
        }
        let legacy = legacy_keys();
        let task = cx
            .background_executor()
            .spawn(async move { load_and_migrate(legacy) });
        cx.spawn(async move |this, cx| {
            let (key, blank) = task.await;
            let _ = this.update(cx, |_, cx| {
                STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if !st.edited {
                        st.key = key;
                    }
                    st.loading = false;
                    st.loaded = true;
                });
                if blank {
                    blank_legacy();
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The shared Groq key's section on AiSummarizer's and VoiceDictation's cards: a masked field, Save and Clear,
    /// and only whether a key is saved.
    pub(in crate::ui) fn groq_key_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        self.groq_key_ensure(cx);
        let (loaded, saved) = STATE.with(|s| {
            let st = s.borrow();
            (st.loaded, !st.key.is_empty())
        });
        let status = if !loaded {
            "Checking the credential store..."
        } else if saved {
            "A key is saved in Windows Credential Manager."
        } else {
            "No key saved."
        };
        let ed = field(cx);
        let save_ed = ed.clone();
        let save = action_chip("groq-key-save", "Save", true, false).on_click(cx.listener(
            move |_, _, _, cx| {
                let text = save_ed.read(cx).text().to_owned();
                if text.trim().is_empty() {
                    return;
                }
                save_key(text);
                save_ed.update(cx, |e, _| e.set_text(""));
                cx.notify();
            },
        ));
        let clear_ed = ed.clone();
        let clear = action_chip("groq-key-clear", "Clear", false, !saved).on_click(cx.listener(
            move |_, _, _, cx| {
                save_key(String::new());
                clear_ed.update(cx, |e, _| e.set_text(""));
                cx.notify();
            },
        ));
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight(600.))
                    .text_color(color("--text-default"))
                    .child("Groq API Key (shared by AiSummarizer and VoiceDictation)"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(color("--text-muted"))
                    .child(format!(
                        "Your own key from console.groq.com. {status} It is never shown here."
                    )),
            )
            .child(
                div()
                    .h(px(32.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .bg(color("--input-background-default"))
                    .border_1()
                    .border_color(color("--border-subtle"))
                    .flex()
                    .items_center()
                    .child(ed),
            )
            .child(div().flex().gap(px(8.)).child(save).child(clear))
            .into_any_element()
    }
}
