//! StreamProof hook (`app/src/plugins/stream_proof.rs`).

use super::super::Root;
use super::super::tooltip::{Side, Tip};
use super::super::{color, icon};
use crate::plugins;
use crate::plugins::stream_proof::Proof;
use dc_state::Id;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use serde_json::Value;
use std::sync::{LazyLock, Mutex, MutexGuard};

const ID: &str = "StreamProof";

static PROOF: LazyLock<Mutex<Proof>> = LazyLock::new(Default::default);

fn proof() -> MutexGuard<'static, Proof> {
    PROOF.lock().unwrap_or_else(|e| e.into_inner())
}

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

/// A Go Live stream of this account started or stopped.
pub(super) fn on_stream(active: bool) {
    let auto = active
        && on()
        && plugins::with(|state| state.value(ID, "autoEnableWithStream") == Value::Bool(true));
    proof().set_streaming(auto);
}

impl Root {
    /// Whether StreamProof is hiding `message` right now. Anything else that would show its text, such as a hover
    /// tooltip, has to stay quiet while this is true.
    pub(in crate::ui) fn stream_proof_covers(&self, message: Id) -> bool {
        on() && proof().covers(message)
    }

    /// `content`, or the cover that stands in for it until it is clicked.
    pub(in crate::ui) fn stream_proof_cover(
        &self,
        message: Id,
        content: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !on() || !proof().covers(message) {
            return content;
        }
        div()
            .id(("stream-proof", message))
            .my(px(2.))
            .px(px(8.))
            .py(px(4.))
            .w(px(260.))
            .rounded(px(6.))
            .cursor_pointer()
            .bg(color("--background-mod-subtle"))
            .text_size(px(13.))
            .text_color(color("--text-muted"))
            .child("Masqué : cliquer pour afficher")
            .on_click(cx.listener(move |_, _, _, cx| {
                proof().reveal(message);
                cx.notify();
            }))
            .into_any_element()
    }

    pub(in crate::ui) fn stream_proof_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !on() {
            return None;
        }
        let active = proof().active();
        let button = div()
            .id("stream-proof-btn")
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(color("--background-mod-subtle")))
            .child(icon(
                if active { "eye_slash" } else { "login_eye" },
                18.,
                if active {
                    "--text-brand"
                } else {
                    "--interactive-icon-default"
                },
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tip = None;
                proof().toggle();
                cx.notify();
            }));
        Some(
            self.with_tip(
                "stream-proof-tip",
                Tip::text("StreamProof", Side::Top),
                button,
                cx,
            )
            .into_any_element(),
        )
    }
}
