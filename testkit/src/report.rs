//! Counts checks and writes one log line per check, for the script and for people.

use std::sync::atomic::{AtomicU32, Ordering};

/// The results of one run.
#[derive(Debug, Default)]
pub struct Report {
    passed: AtomicU32,
    failed: AtomicU32,
    skipped: AtomicU32,
}

impl Report {
    pub fn pass(&self, name: &str) {
        self.passed.fetch_add(1, Ordering::Relaxed);
        soulshale_plugin::info!("LBTEST PASS {name}");
    }

    pub fn fail(&self, name: &str, expected: &str, got: &str) {
        self.failed.fetch_add(1, Ordering::Relaxed);
        soulshale_plugin::info!("LBTEST FAIL {name}: expected {expected}, got {got}");
    }

    pub fn skip(&self, name: &str, why: &str) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
        soulshale_plugin::info!("LBTEST SKIP {name}: {why}");
    }

    pub fn note(&self, name: &str, text: &str) {
        soulshale_plugin::info!("LBTEST NOTE {name}: {text}");
    }

    pub fn done(&self, seconds: f64) {
        let count = |n: &AtomicU32| n.load(Ordering::Relaxed);
        soulshale_plugin::info!(
            "LBTEST DONE passed={} failed={} skipped={} seconds={seconds:.1}",
            count(&self.passed),
            count(&self.failed),
            count(&self.skipped)
        );
    }
}
