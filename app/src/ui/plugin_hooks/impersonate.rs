//! Impersonate: inject a local message with a selected user's appearance.
//! The message never enters the network request queue.

use super::super::Root;
use super::super::slash::{Filled, string_value};
use super::preview_message::preview_value;
use dc_state::{Id, Message, User};
use gpui::Context;
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;
static NONCE: AtomicU32 = AtomicU32::new(0);

fn local_message(user: &User, channel: Id, content: &str) -> Option<Message> {
    let now = chrono::Utc::now();
    let millis = (now.timestamp_millis() as u64).saturating_sub(DISCORD_EPOCH_MS);
    let id = (millis << 22) | u64::from(NONCE.fetch_add(1, Ordering::Relaxed) & 0x3f_ffff);
    let author = json!({
        "id": user.id.to_string(),
        "username": user.username,
        "global_name": user.global_name,
        "avatar": user.avatar,
        "discriminator": user.discriminator,
        "flags": user.flags,
        "public_flags": user.public_flags,
        "bot": user.bot,
    });
    let mut value = preview_value(id, channel, &author, content, &[], now);
    value["flags"] = json!(0);
    Message::from_value(&value)
}

impl Root {
    pub(in crate::ui) fn impersonate_run(
        &mut self,
        filled: &[Filled],
        channel: Id,
        cx: &mut Context<Self>,
    ) {
        let channel = string_value(filled, "channel")
            .parse::<Id>()
            .unwrap_or(channel);
        let user_id = string_value(filled, "user").parse::<Id>().ok();
        let content = string_value(filled, "message");
        let Some(user) = user_id.and_then(|id| self.stores.users.get(&id)) else {
            self.clyde_says(channel, "Unknown user.", "Impersonate");
            return;
        };
        if content.trim().is_empty() {
            self.clyde_says(channel, "A message is required.", "Impersonate");
            return;
        }
        let Some(message) = local_message(user, channel, &content) else {
            self.clyde_says(
                channel,
                "Could not display the local message.",
                "Impersonate",
            );
            return;
        };
        let delay = filled
            .iter()
            .find(|step| step.opt.name == "delay")
            .and_then(|step| step.value.as_u64())
            .unwrap_or(0)
            .min(60);
        if delay == 0 {
            self.show_local_only(message);
            cx.notify();
        } else {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_secs(delay))
                    .await;
                let _ = this.update(cx, |root, cx| {
                    if !crate::plugins::bypassed() && crate::plugins::on("Impersonate") {
                        root.show_local_only(message);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_local_message_with_the_selected_author() {
        let user = User {
            id: 7,
            username: "alice".to_owned(),
            ..User::default()
        };
        let message = local_message(&user, 42, "bonjour").unwrap();
        assert_eq!(message.channel_id, 42);
        assert_eq!(message.author.id, 7);
        assert_eq!(message.content, "bonjour");
        assert_eq!(message.flags, 0);
    }
}
