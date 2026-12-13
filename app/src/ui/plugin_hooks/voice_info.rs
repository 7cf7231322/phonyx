//! VoiceServerInfo, after Illegalcord's plugin of that name (GPL-3.0-or-later): the voice server of the call you are
//! in, in your account panel's menu. Choosing it copies its address.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::plugins;
use gpui::{ClipboardItem, Context};

const ID: &str = "VoiceServerInfo";

impl Root {
    fn voice_server_address(&self) -> Option<String> {
        self.call
            .as_ref()
            .and_then(|call| call.server_address())
            .map(str::to_owned)
    }

    pub(in crate::ui) fn with_voice_server_row(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        if matches!(target, Target::AccountPanel)
            && !plugins::bypassed()
            && plugins::on(ID)
            && let Some(address) = self.voice_server_address()
        {
            items.push(Entry::Row(Row::new(
                Act::PluginVoiceServer,
                format!("Serveur vocal : {address}"),
            )));
        }
        items
    }

    pub(in crate::ui) fn copy_voice_server(&mut self, cx: &mut Context<Self>) {
        if let Some(address) = self.voice_server_address() {
            plugins::note(ID);
            cx.write_to_clipboard(ClipboardItem::new_string(address));
        }
    }
}
