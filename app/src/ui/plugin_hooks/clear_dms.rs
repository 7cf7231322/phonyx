//! ClearDMs: close individual DM channels after confirmation.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use super::plugin_modal;
use crate::plugins;
use dc_state::PrivateChannel;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use std::cell::Cell;

const ID: &str = "ClearDMs";

thread_local! {
    static OPEN: Cell<bool> = const { Cell::new(false) };
}

fn enabled() -> bool {
    !plugins::bypassed() && plugins::on(ID)
}

fn individual_dm_ids(channels: &[PrivateChannel]) -> Vec<u64> {
    channels
        .iter()
        .filter(|channel| channel.kind == 1)
        .map(|channel| channel.id)
        .collect()
}

pub(in crate::ui) fn close() -> bool {
    OPEN.with(|open| open.replace(false))
}

impl Root {
    pub(in crate::ui) fn with_clear_dms_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if enabled() && matches!(target, Target::Dm(_) | Target::OverlayDm(_)) {
            items.push(Entry::Row(Row::new(
                Act::PluginClearDms,
                "Fermer tous les DM",
            )));
        }
        items
    }

    pub(in crate::ui) fn open_clear_dms(&mut self, cx: &mut Context<Self>) {
        if enabled() {
            OPEN.with(|open| open.set(true));
            cx.notify();
        }
    }

    pub(in crate::ui) fn clear_dms_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !enabled() || !OPEN.with(Cell::get) {
            return None;
        }
        let count = individual_dm_ids(&self.stores.private_channels).len();
        let card = plugin_modal::shell("phonyx-clear-dms", 440.)
            .child(plugin_modal::header(
                "Fermer tous les DM",
                Some(format!("{count} conversation(s) individuelle(s)")),
                cx.listener(|_, _, _, cx| { close(); cx.notify(); }),
            ))
            .child(div().p(px(20.)).child("Les conversations disparaîtront de la liste. Les messages ne seront pas supprimés."))
            .child(plugin_modal::footer(vec![
                plugin_modal::secondary_button("clear-dms-cancel", "Annuler", cx.listener(|_, _, _, cx| { close(); cx.notify(); })),
                plugin_modal::primary_button("clear-dms-confirm", "Fermer", cx.listener(|this, _, _, cx| {
                    close();
                    let ids = individual_dm_ids(&this.stores.private_channels);
                    for id in ids.iter().copied() {
                        this.close_dm(id, cx);
                    }
                    this.put_app_toast(format!("Fermeture de {} DM lancée", ids.len()), true, cx);
                })),
            ]));
        Some(
            plugin_modal::backdrop(
                "phonyx-clear-dms-backdrop",
                card,
                cx.listener(|_, _, _, cx| {
                    close();
                    cx.notify();
                }),
            )
            .into_any_element(),
        )
    }
}
