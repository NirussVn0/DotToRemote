//! Opt-in diagnostics; no raw tool names, arguments, output, path or secret.
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{OnceLock, mpsc},
};
const MAX: usize = 64;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    at: i64,
    known: bool,
    outcome: Outcome,
}
#[derive(Serialize, Deserialize)]
enum Outcome {
    Ok,
    Failed,
    Denied,
}

fn path(pid: u32) -> anyhow::Result<PathBuf> {
    Ok(crate::private_state::state_dir()?.join(format!("audit-{pid}.json")))
}

pub(crate) fn emit(name: &str, ok: bool, denied: bool) {
    if std::env::var_os("DOTRM_LOCAL_AUDIT").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return;
    }
    static TX: OnceLock<Option<mpsc::SyncSender<Event>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let path = path(std::process::id()).ok()?;
        let (tx, rx) = mpsc::sync_channel(MAX);
        std::thread::Builder::new()
            .name("dotrm-local-audit".into())
            .spawn(move || {
                let mut events = VecDeque::with_capacity(MAX);
                while let Ok(event) = rx.recv() {
                    for item in std::iter::once(event).chain(rx.try_iter().take(MAX - 1)) {
                        if events.len() == MAX {
                            events.pop_front();
                        }
                        events.push_back(item);
                    }
                    let Ok(bytes) = serde_json::to_vec(&events) else {
                        break;
                    };
                    if crate::setup::atomic_write_private(&path, &bytes, true).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(tx)
    });
    if let Some(tx) = tx {
        let _ = tx.try_send(Event {
            at: chrono::Utc::now().timestamp(),
            known: aw_tools::OperationId::from_model_name(name).is_some(),
            outcome: if denied {
                Outcome::Denied
            } else if ok {
                Outcome::Ok
            } else {
                Outcome::Failed
            },
        });
    }
}

pub(crate) fn lines() -> Vec<String> {
    fn read() -> Option<Vec<String>> {
        let pid: u32 = std::env::var("DOTRM_AUDIT_PID").ok()?.parse().ok()?;
        let bytes = crate::access_window::bounded_file(&path(pid).ok()?).ok()?;
        let events: Vec<Event> = serde_json::from_slice(&bytes).ok()?;
        Some(
            events
                .into_iter()
                .rev()
                .take(MAX)
                .map(|e| {
                    format!(
                        "{} UTC | {} | {}",
                        chrono::DateTime::from_timestamp(e.at, 0)
                            .map_or_else(|| "?".into(), |t| t.format("%H:%M:%S").to_string()),
                        if e.known { "MCP tool" } else { "Other call" },
                        match e.outcome {
                            Outcome::Ok => "ok",
                            Outcome::Failed => "failed",
                            Outcome::Denied => "denied",
                        },
                    )
                })
                .collect(),
        )
    }
    read().unwrap_or_else(|| {
        vec!["No local snapshot. Set DOTRM_AUDIT_PID to the opted-in runtime PID.".into()]
    })
}
