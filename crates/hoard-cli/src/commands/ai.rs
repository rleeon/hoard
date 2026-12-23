//! `hoard ai`: the on-device models, and what the saves model asks of the user.
//!
//! The service holds the models and the state, so every subcommand is one request
//! to it; this only prints.

use anyhow::{bail, Result};
use clap::Subcommand;
use hoard_core::ipc::{Payload, Request};
use serde_json::Value;

use crate::commands::link;
use crate::output;

#[derive(Subcommand)]
pub enum AiCommand {
    /// Which models run here, their builds and the mode of the saves model
    Status,
    /// Tracked folders the saves model reads as no save, and the folders it
    /// tracked itself
    Alerts,
    /// Keep a folder the AI tracked: it becomes yours and the AI never takes it back
    Keep { path: String },
    /// Hide the alert on a folder for good, leaving it tracked
    Dismiss { path: String },
}

pub async fn run(command: Option<AiCommand>) -> Result<()> {
    let mut client = link::ensure("ai").await?;
    match command.unwrap_or(AiCommand::Status) {
        AiCommand::Status => match link::ask(&mut client, Request::AiStatus).await? {
            Payload::AiStatus { status } => output::emit(&status, print_status),
            other => bail!("unexpected answer about the ai: {other:?}"),
        },
        AiCommand::Alerts => match link::ask(&mut client, Request::AiAlerts).await? {
            Payload::AiAlerts { view } => output::emit(&view, print_alerts),
            other => bail!("unexpected answer about the ai: {other:?}"),
        },
        AiCommand::Keep { path } => {
            ack(&mut client, Request::AiKeep { path: path.clone() }).await?;
            output::emit(&serde_json::json!({ "kept": path }), |_| {
                println!("Kept: the AI will not take this folder back.")
            })
        }
        AiCommand::Dismiss { path } => {
            ack(&mut client, Request::AiDismissAlert { path: path.clone() }).await?;
            output::emit(&serde_json::json!({ "dismissed": path }), |_| {
                println!("Alert hidden.")
            })
        }
    }
}

async fn ack(client: &mut hoardd::client::Client, request: Request) -> Result<()> {
    match link::ask(client, request).await? {
        Payload::Ack => Ok(()),
        other => bail!("unexpected answer about the ai: {other:?}"),
    }
}

fn print_status(s: &Value) {
    let field = |k: &str| s.get(k).map(|v| v.to_string()).unwrap_or_default();
    println!(
        "saves model:    {} (build {})",
        field("saves_mode").trim_matches('"'),
        field("saves_build")
    );
    println!(
        "process model:  build {}{}",
        field("process_build"),
        on_off(s, "process_enabled")
    );
    println!(
        "compress model: build {}{}",
        field("compress_build"),
        on_off(s, "compress_enabled")
    );
    println!("channel check:  every {} min", field("every_minutes"));
}

fn on_off(s: &Value, key: &str) -> &'static str {
    match s.get(key).and_then(Value::as_bool) {
        Some(false) => " (off)",
        _ => "",
    }
}

fn print_alerts(v: &Value) {
    let alerts = v
        .get("alerts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if alerts.is_empty() {
        println!("No alerts.");
    }
    for a in &alerts {
        let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
        println!("{}  {}  ({})", s("game_slug"), s("path"), s("kind"));
        if let Some(better) = a.get("suggested_path").and_then(Value::as_str) {
            println!("    the AI would track: {better}");
        }
    }
    let mine = v
        .get("ai_tracked")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if mine > 0 {
        println!("{mine} folder(s) tracked by the AI; `hoard ai keep <path>` makes one yours.");
    }
}
