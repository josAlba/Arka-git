//! Doble in-memory del puerto `AuditTrail`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::DateTime;

use crate::audit::application::ports::AuditTrail;
use crate::audit::domain::{AuditEntry, AuditFilter, CommandAuditEvent};

#[derive(Default)]
pub struct FakeAuditTrail {
    entries: Mutex<Vec<AuditEntry>>,
    recorded: Mutex<Vec<CommandAuditEvent>>,
    clears: AtomicUsize,
}

impl FakeAuditTrail {
    pub fn with_entries(entries: Vec<AuditEntry>) -> Self {
        Self {
            entries: Mutex::new(entries),
            recorded: Mutex::new(Vec::new()),
            clears: AtomicUsize::new(0),
        }
    }

    pub fn recorded(&self) -> Vec<CommandAuditEvent> {
        self.recorded.lock().unwrap().clone()
    }

    pub fn clear_count(&self) -> usize {
        self.clears.load(Ordering::SeqCst)
    }
}

impl AuditTrail for FakeAuditTrail {
    fn record(&self, event: CommandAuditEvent) {
        self.recorded.lock().unwrap().push(event.clone());
        let mut entries = self.entries.lock().unwrap();
        let id = entries.last().map_or(1, |e| e.id + 1);
        entries.push(AuditEntry {
            id,
            at: DateTime::UNIX_EPOCH,
            origin: event.origin,
            command: event.command,
            args: event.args,
            cwd: event.cwd,
            code: event.code,
            duration: event.duration,
            summary: event
                .stdout
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .into(),
            output: event.stdout,
            output_truncated: false,
        });
    }

    fn list(&self, filter: &AuditFilter) -> Vec<AuditEntry> {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .rev()
            .filter(|entry| filter.matches(entry))
            .cloned()
            .collect()
    }

    fn clear(&self) {
        self.clears.fetch_add(1, Ordering::SeqCst);
        self.entries.lock().unwrap().clear();
    }
}
