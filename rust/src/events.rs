use serde_json::{Value, json};
use std::{
    io::Write,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();

pub fn enable(on: bool) {
    ENABLED.store(on, Ordering::Release);
    if on {
        let _ = START.get_or_init(Instant::now);
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn format_event(phase: &str, detail: Value, hb_seq: u64, elapsed_ms: u128) -> String {
    json!({
        "version": 1,
        "type": "event",
        "hb_seq": hb_seq,
        "elapsed_ms": elapsed_ms,
        "phase": phase,
        "detail": detail,
    })
    .to_string()
}

pub fn emit(phase: &str, detail: Value) {
    if !enabled() {
        return;
    }
    let seq = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    let elapsed_ms = START.get_or_init(Instant::now).elapsed().as_millis();
    let line = format_event(phase, detail, seq, elapsed_ms);
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
    let _ = err.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_event_produces_valid_jsonl_object() {
        let line = format_event("capturing", json!({"frame": 2, "total": 10}), 7, 145);
        assert!(!line.contains('\n'));
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["type"], "event");
        assert_eq!(v["hb_seq"], 7);
        assert_eq!(v["elapsed_ms"], 145);
        assert_eq!(v["phase"], "capturing");
        assert_eq!(v["detail"]["frame"], 2);
    }
}
