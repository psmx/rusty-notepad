//! Zero-overhead optional JSONL performance milestone logger (`--perf-log <path>`).
//! Mirrors `contracts/diagnostics_and_async.md` (Section 4).

use notepad_contracts::{DocumentId, PerfEvent, PerfMilestone, Revision};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

#[derive(Debug)]
pub struct PerfLogger {
    start: Instant,
    writer: Option<BufWriter<File>>,
}

impl PerfLogger {
    /// Returns a no-op logger when `path` is `None` (zero file I/O in normal runs).
    pub fn open(path: Option<&Path>) -> Self {
        let writer = path.and_then(|p| {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .ok()
                .map(BufWriter::new)
        });
        Self {
            start: Instant::now(),
            writer,
        }
    }

    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.writer.is_some()
    }

    pub fn record(
        &mut self,
        milestone: PerfMilestone,
        value: Option<u64>,
        doc_id: Option<DocumentId>,
        revision: Option<Revision>,
    ) {
        let Some(w) = self.writer.as_mut() else {
            return;
        };
        let elapsed_us = self.start.elapsed().as_micros().min(i64::MAX as u128) as i64;
        let event = PerfEvent {
            milestone,
            qpc_ticks: elapsed_us,
            qpc_freq_hz: 1_000_000,
            value,
            doc_id,
            revision,
        };
        if let Ok(line) = serde_json::to_string(&event) {
            let _ = writeln!(w, "{line}");
            let _ = w.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_logger_is_noop_and_enabled_writes_valid_jsonl() {
        let mut noop = PerfLogger::open(None);
        assert!(!noop.is_enabled());
        noop.record(PerfMilestone::ProcessStart, None, None, None);

        let path =
            std::env::temp_dir().join(format!("rusty-perf-log-test-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let mut log = PerfLogger::open(Some(&path));
            assert!(log.is_enabled());
            log.record(
                PerfMilestone::ProcessStart,
                Some(42),
                Some(DocumentId(1)),
                Some(Revision(0)),
            );
        }
        let raw = std::fs::read_to_string(&path).unwrap();
        let parsed: PerfEvent = serde_json::from_str(raw.trim()).unwrap();
        assert_eq!(parsed.milestone, PerfMilestone::ProcessStart);
        assert_eq!(parsed.value, Some(42));
        let _ = std::fs::remove_file(&path);
    }
}
