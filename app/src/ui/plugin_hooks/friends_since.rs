//! FriendsSince (Vencord `src/plugins/friendsSince`, GPL-3.0-or-later): the date you became friends, in a friend's
//! menu. Choosing it copies the date.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::plugins;
use crate::plugins::friendship_ranks::format_since_date;
use gpui::{ClipboardItem, Context};

const ID: &str = "FriendsSince";

impl Root {
    fn friends_since_date(&self, target: Target) -> Option<String> {
        let user = match target {
            Target::User { user, .. } | Target::OverlayUser { user, .. } => user,
            Target::Dm(channel) => self.dm_user(channel)?,
            _ => return None,
        };
        format_since_date(self.stores.relationship_since.get(&user)?)
    }

    pub(in crate::ui) fn with_friends_since_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if plugins::bypassed() || !plugins::on(ID) {
            return items;
        }
        if let Some(date) = self.friends_since_date(target) {
            items.push(Entry::Row(Row::new(
                Act::PluginFriendsSince,
                format!("Amis depuis : {date}"),
            )));
        }
        items
    }

    pub(in crate::ui) fn copy_friends_since(&mut self, target: Target, cx: &mut Context<Self>) {
        if let Some(date) = self.friends_since_date(target) {
            plugins::note(ID);
            cx.write_to_clipboard(ClipboardItem::new_string(date));
        }
    }
}
