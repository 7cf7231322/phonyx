//! ChannelWallpaper and LiveWallpaper, after Nightcord `src/nightcordplugins/channelWallpaper` and `liveWallpaper`
//! (GPL-3.0-or-later): a picture of your own behind the messages of one channel, or of all of them.

use super::super::Root;
use super::super::context_menu::{Act, Entry, Row, Target};
use crate::{plugins, storage};
use dc_state::Id;
use gpui::{
    AnyElement, Context, IntoElement, ObjectFit, PathPromptOptions, Styled, StyledImage, img,
};
use serde_json::{Map, Value};
use std::path::PathBuf;

const ID: &str = "ChannelWallpaper";
const ALL: &str = "LiveWallpaper";
const STORE: &str = "phonix.wallpapers";
/// The entry of the picture shown where a channel has none of its own.
const EVERYWHERE: &str = "all";

fn on(id: &str) -> bool {
    !plugins::bypassed() && plugins::on(id)
}

fn saved() -> Map<String, Value> {
    storage::get(STORE)
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn save(entry: &str, path: Option<String>) {
    let mut map = saved();
    match path {
        Some(path) => map.insert(entry.to_owned(), Value::from(path)),
        None => map.remove(entry),
    };
    storage::set(STORE, Value::Object(map));
}

fn menu_channel(target: Target) -> Option<Id> {
    match target {
        Target::Channel(channel) | Target::Dm(channel) => Some(channel),
        _ => None,
    }
}

impl Root {
    pub(in crate::ui) fn with_wallpaper_rows(
        &self,
        mut items: Vec<Entry>,
        target: Target,
    ) -> Vec<Entry> {
        let Some(channel) = menu_channel(target) else {
            return items;
        };
        let map = saved();
        if on(ID) {
            items.push(Entry::Row(Row::new(
                Act::PluginSetWallpaper,
                "Choisir un fond d'écran",
            )));
            if map.contains_key(&channel.to_string()) {
                items.push(Entry::Row(Row::new(
                    Act::PluginRemoveWallpaper,
                    "Retirer le fond d'écran",
                )));
            }
        }
        if on(ALL) {
            items.push(Entry::Row(Row::new(
                Act::PluginSetGlobalWallpaper,
                "Fond d'écran pour tous les salons",
            )));
            if map.contains_key(EVERYWHERE) {
                items.push(Entry::Row(Row::new(
                    Act::PluginRemoveGlobalWallpaper,
                    "Retirer le fond général",
                )));
            }
        }
        items
    }

    fn pick_picture(&mut self, entry: String, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let image = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                ["png", "jpg", "jpeg", "webp", "gif"]
                    .iter()
                    .any(|known| e.eq_ignore_ascii_case(known))
            });
            let _ = this.update(cx, |this, cx| {
                if image {
                    plugins::note(ID);
                    save(&entry, Some(path.to_string_lossy().into_owned()));
                } else {
                    this.put_app_toast("Choisis une image.".to_owned(), false, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn pick_wallpaper(&mut self, target: Target, cx: &mut Context<Self>) {
        if let Some(channel) = menu_channel(target) {
            self.pick_picture(channel.to_string(), cx);
        }
    }

    pub(in crate::ui) fn pick_global_wallpaper(&mut self, cx: &mut Context<Self>) {
        self.pick_picture(EVERYWHERE.to_owned(), cx);
    }

    pub(in crate::ui) fn remove_wallpaper(&mut self, target: Target, cx: &mut Context<Self>) {
        if let Some(channel) = menu_channel(target) {
            save(&channel.to_string(), None);
            cx.notify();
        }
    }

    pub(in crate::ui) fn remove_global_wallpaper(&mut self, cx: &mut Context<Self>) {
        save(EVERYWHERE, None);
        cx.notify();
    }

    /// The open channel's picture, to lay behind its messages.
    pub(in crate::ui) fn channel_wallpaper_layer(&self) -> Option<AnyElement> {
        if !on(ID) && !on(ALL) {
            return None;
        }
        let channel = self.channel?;
        // Drawn every frame: read the stored map in place rather than copying it again.
        let stored = storage::get(STORE)?;
        let map = stored.as_object()?;
        let own = on(ID).then(|| map.get(&channel.to_string())).flatten();
        let path = own.or_else(|| on(ALL).then(|| map.get(EVERYWHERE)).flatten())?;
        let path = PathBuf::from(path.as_str()?);
        let opacity = plugins::with(|state| state.value(ID, "opacity"))
            .as_f64()
            .unwrap_or(0.35) as f32;
        Some(
            img(path)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                .opacity(opacity)
                .into_any_element(),
        )
    }
}
