//! SelfDestruct, after Nightcord `src/nightcordplugins/selfDestruct` (GPL-3.0-or-later): while armed, a message
//! you send from here is deleted after a delay. Closing the app before then keeps the message.

use super::super::Root;
use super::super::tooltip::{Body, Side, Tip};
use super::super::{color, icon};
use crate::net::Request;
use crate::plugins;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const ID: &str = "SelfDestruct";
const KEY: &str = "phonyx-destruct";

static ARMED: AtomicBool = AtomicBool::new(false);

/// Sends made while armed, `nonce -> delay in seconds`, fixed when the message was submitted. Whoever learns the
/// real message id first (gateway echo or REST answer) takes the entry, so a message is scheduled at most once.
fn captured() -> &'static Mutex<HashMap<String, u64>> {
    static CAPTURED: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    CAPTURED.get_or_init(|| Mutex::new(HashMap::new()))
}

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

fn delay() -> u64 {
    plugins::with(|state| state.value(ID, "delaySeconds"))
        .as_f64()
        .unwrap_or(30.0)
        .clamp(5.0, 3600.0) as u64
}

impl Root {
    /// A message is being submitted: remembers whether it was sent armed, and with which delay.
    pub(in crate::ui) fn self_destruct_capture(&mut self, nonce: &str) {
        if !on() || !ARMED.load(Ordering::Relaxed) {
            return;
        }
        let wait = delay();
        if let Ok(mut map) = captured().lock() {
            map.entry(nonce.to_owned()).or_insert(wait);
        }
    }

    /// The send of `nonce` ended without a message: its captured state is dropped.
    pub(in crate::ui) fn self_destruct_forget(&mut self, nonce: &str) {
        if let Ok(mut map) = captured().lock() {
            map.remove(nonce);
        }
    }

    /// The echo of a message this window sent.
    pub(in crate::ui) fn self_destruct_sent(&mut self, data: &Value, cx: &mut Context<Self>) {
        let (Some(nonce), Some(channel), Some(message)) = (
            data["nonce"].as_str(),
            data["channel_id"].as_str(),
            data["id"].as_str(),
        ) else {
            return;
        };
        self.self_destruct_schedule(nonce, channel, message, cx);
    }

    /// Deletes the message after the delay captured at its submission, once: the entry is taken.
    pub(in crate::ui) fn self_destruct_schedule(
        &mut self,
        nonce: &str,
        channel: &str,
        message: &str,
        cx: &mut Context<Self>,
    ) {
        let taken = match captured().lock() {
            Ok(mut map) => map.remove(nonce),
            Err(_) => None,
        };
        let Some(seconds) = taken else {
            return;
        };
        if !on() {
            return;
        }
        let route = format!("/channels/{channel}/messages/{message}");
        let wait = Duration::from_secs(seconds);
        plugins::note(ID);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, _| {
                let _ = this.requests.send(Request::Rest {
                    key: Some(KEY.to_owned()),
                    method: reqwest::Method::DELETE,
                    route,
                    body: None,
                });
            });
        })
        .detach();
    }

    /// Discord's answer to a deletion. Returns whether `key` was this plugin's.
    pub(in crate::ui) fn self_destruct_fetched(
        &mut self,
        key: &str,
        body: &Value,
        cx: &mut Context<Self>,
    ) -> bool {
        if key != KEY {
            return false;
        }
        if body["ok"].as_bool() != Some(true) {
            self.put_app_toast(
                "Autodestruction : un message n'a pas pu être supprimé.".to_owned(),
                false,
                cx,
            );
        }
        true
    }

    pub(in crate::ui) fn self_destruct_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !on() {
            return None;
        }
        let armed = ARMED.load(Ordering::Relaxed);
        let tip = if armed {
            format!("Autodestruction après {} s : activée", delay())
        } else {
            "Autodestruction : désactivée".to_owned()
        };
        let button = div()
            .id("self-destruct-btn")
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(color("--background-mod-subtle")))
            .child(icon(
                "plugin_timer",
                18.,
                if armed {
                    "--text-brand"
                } else {
                    "--interactive-icon-default"
                },
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tip = None;
                ARMED.fetch_xor(true, Ordering::Relaxed);
                cx.notify();
            }));
        Some(
            self.with_tip("self-destruct-tip", Tip::body(Body::Text(tip.into()), Side::Top), button, cx)
                .into_any_element(),
        )
    }
}
