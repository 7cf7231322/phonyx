//! StatusCycler hook (`app/src/plugins/status_cycle.rs`).

use super::super::Root;
use crate::net::Request;
use crate::plugins;
use crate::plugins::status_cycle::pick;
use gpui::Context;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const ID: &str = "StatusCycler";
const TICK: u64 = 5;

static STARTED: AtomicBool = AtomicBool::new(false);

impl Root {
    /// Starts the clock once, at `READY`; it does nothing while the plugin is off.
    pub(in crate::ui) fn status_cycler_start(&mut self, cx: &mut Context<Self>) {
        if STARTED.swap(true, Ordering::Relaxed) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let (mut waited, mut step) = (0u64, 0usize);
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(TICK))
                    .await;
                waited += TICK;
                if plugins::bypassed() || !plugins::on(ID) {
                    continue;
                }
                let every = plugins::with(|state| state.value(ID, "intervalSeconds"))
                    .as_f64()
                    .unwrap_or(300.0)
                    .max(60.0) as u64;
                if waited < every {
                    continue;
                }
                waited = 0;
                let phrases: Vec<String> = plugins::with(|state| state.value(ID, "phrases"))
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|row| row["text"].as_str().map(str::to_owned))
                    .collect();
                let Some(text) = pick(&phrases, step).map(str::to_owned) else {
                    continue;
                };
                step += 1;
                let sent = this.update(cx, |this, _| {
                    plugins::note(ID);
                    let body: Value = json!({ "custom_status": { "text": text } });
                    let _ = this.requests.send(Request::Rest {
                        key: None,
                        method: reqwest::Method::PATCH,
                        route: "/users/@me/settings".to_owned(),
                        body: Some(body),
                    });
                });
                if sent.is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}
