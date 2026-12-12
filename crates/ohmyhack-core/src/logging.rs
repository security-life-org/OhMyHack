//! Structured event logging for one agent run.
//!
//! Production code must not `println!` session state. This module keeps a small
//! in-memory ring of structured fields (session, iteration, tool, duration,
//! error kind) that the runtime can flush to the session store or attach to
//! diagnostics. No prompts, file contents, or credentials are recorded.

use serde_json::{Value, json};
use std::collections::VecDeque;

/// One structured log record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    /// Monotonic sequence within this logger.
    pub seq: u64,
    /// Event name: `model.request`, `tool.call`, `approval.*`, `run.*`, ...
    pub event: String,
    /// Correlation id, typically the session or tool call id.
    pub correlation: String,
    /// Small structured fields; never prompts or file contents.
    pub fields: Value,
}

/// Bounded in-memory logger drained by the runtime.
#[derive(Debug)]
pub struct RunLogger {
    capacity: usize,
    next: u64,
    records: VecDeque<LogRecord>,
}

impl RunLogger {
    /// Builds a logger keeping at most `capacity` records.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(16),
            next: 0,
            records: VecDeque::new(),
        }
    }

    /// Records one event with correlation and structured fields.
    pub fn record(
        &mut self,
        event: impl Into<String>,
        correlation: impl Into<String>,
        fields: Value,
    ) {
        let record = LogRecord {
            seq: self.next,
            event: event.into(),
            correlation: correlation.into(),
            fields,
        };
        self.next = self.next.saturating_add(1);
        if self.records.len() >= self.capacity {
            self.records.pop_front();
        }
        self.records.push_back(record);
    }

    /// Records `run.latency_ms` style timing.
    pub fn timing(
        &mut self,
        event: impl Into<String>,
        correlation: impl Into<String>,
        duration_ms: u64,
        extra: Value,
    ) {
        let mut fields = json!({ "duration_ms": duration_ms });
        if let (Value::Object(base), Value::Object(more)) = (&mut fields, extra) {
            base.extend(more);
        }
        self.record(event, correlation, fields);
    }

    /// Returns the records in insertion order.
    #[must_use]
    pub fn records(&self) -> Vec<LogRecord> {
        self.records.iter().cloned().collect()
    }

    /// Number of retained records.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Whether no records are retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_keep_order_and_capacity() {
        let mut logger = RunLogger::new(2);
        assert_eq!(logger.len(), 0);
        assert!(logger.is_empty());
        for index in 0..20 {
            logger.record(format!("event-{index}"), "s-1", json!({}));
        }
        // Capacity floors at 16; the four oldest records are evicted.
        assert_eq!(logger.len(), 16);
        let events: Vec<String> = logger.records().into_iter().map(|r| r.event).collect();
        assert_eq!(events[0], "event-4");
        assert_eq!(events[15], "event-19");
        assert!(!logger.is_empty());
    }

    #[test]
    fn timing_merges_fields() {
        let mut logger = RunLogger::new(8);
        logger.timing("tool.call", "tc-1", 42, json!({"tool": "read_file"}));
        let record = &logger.records()[0];
        assert_eq!(record.fields["duration_ms"], 42);
        assert_eq!(record.fields["tool"], "read_file");
    }
}
