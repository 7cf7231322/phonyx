//! CopyProfileId, after Nightcord `src/nightcordplugins/copyProfileId` (GPL-3.0-or-later): "Copy User ID" in a
//! person's menu.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use dc_state::Id;
use gpui::{ClipboardItem, Context};

const ID: &str = "CopyProfileId";

impl Root {
    fn copy_user_id_target(&self, target: Target) -> Option<Id> {
        match target {
            Target::User { user, .. } | Target::OverlayUser { user, .. } => Some(user),
            Target::Dm(channel) => self.dm_user(channel),
            _ => None,
        }
    }

    pub(in crate::ui) fn with_copy_user_id_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if !crate::plugins::bypassed()
            && crate::plugins::on(ID)
            && self.copy_user_id_target(target).is_some()
        {
            items.push(Entry::Row(Row::new(Act::PluginCopyUserId, "Copy User ID")));
        }
        items
    }

    pub(in crate::ui) fn copy_user_id(&mut self, target: Target, cx: &mut Context<Self>) {
        let Some(user) = self.copy_user_id_target(target) else {
            return;
        };
        crate::plugins::note(ID);
        cx.write_to_clipboard(ClipboardItem::new_string(user.to_string()));
    }
}
