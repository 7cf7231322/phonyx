//! QuickMessages, after Nightcord `src/nightcordplugins/quickMessages` (GPL-3.0-or-later): your own preset messages,
//! one click to put one in the message box.

use super::super::Root;
use super::super::tooltip::{Side, Tip};
use super::super::color;
use super::plugin_modal;
use crate::plugins;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use std::sync::atomic::{AtomicBool, Ordering};

const ID: &str = "QuickMessages";

static OPEN: AtomicBool = AtomicBool::new(false);

fn on() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

fn presets() -> Vec<String> {
    plugins::with(|state| state.value(ID, "messages"))
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["text"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Root {
    pub(in crate::ui) fn quick_messages_button(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !on() {
            return None;
        }
        let button = div()
            .id("quick-messages-btn")
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(color("--background-mod-subtle")))
            .text_size(px(16.))
            .child("⚡")
            .on_click(cx.listener(|this, _, _, cx| {
                this.tip = None;
                OPEN.store(true, Ordering::Relaxed);
                cx.notify();
            }));
        Some(
            self.with_tip(
                "quick-messages-tip",
                Tip::text("Messages rapides", Side::Top),
                button,
                cx,
            )
            .into_any_element(),
        )
    }

    pub(in crate::ui) fn quick_messages_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !OPEN.load(Ordering::Relaxed) || !on() {
            return None;
        }
        let close = |cx: &mut Context<Self>| {
            OPEN.store(false, Ordering::Relaxed);
            cx.notify();
        };
        let presets = presets();
        let mut list = div()
            .id("quick-messages-list")
            .px(px(20.))
            .pb(px(16.))
            .max_h(px(360.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(14.))
            .text_color(color("--text-default"));
        if presets.is_empty() {
            list = list.child("Ajoute tes messages dans les réglages du plugin QuickMessages.");
        }
        for (index, text) in presets.into_iter().enumerate() {
            let insert = text.clone();
            list = list.child(
                div()
                    .id(("quick-message", index))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(color("--background-mod-subtle")))
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        plugins::note(ID);
                        let current = this.composer.read(cx).text();
                        let next = format!("{current}{insert}");
                        this.composer.update(cx, |composer, _| composer.set_text(&next));
                        close(cx);
                    })),
            );
        }
        let card = plugin_modal::shell("phonyx-quick-messages", 420.)
            .child(plugin_modal::header(
                "Messages rapides",
                None,
                cx.listener(move |_, _, _, cx| close(cx)),
            ))
            .child(list);
        Some(
            plugin_modal::backdrop(
                "phonyx-quick-messages-backdrop",
                card,
                cx.listener(move |_, _, _, cx| close(cx)),
            )
            .into_any_element(),
        )
    }
}
