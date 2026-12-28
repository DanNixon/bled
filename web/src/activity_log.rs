//! Activity log: a running record of notable actions and their outcomes, shown in a persistent panel.

use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Success,
    Warn,
    Error,
}

impl LogLevel {
    /// A short prefix shown before the message, matching the old UI's log formatting.
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Info => "",
            Self::Success => "✓ ",
            Self::Warn => "⚠️ ",
            Self::Error => "❌ ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

impl LogEntry {
    /// The entry formatted as a single display line, e.g. `[12:34:56] ✓ Connected.`.
    pub fn formatted(&self) -> String {
        format!(
            "[{}] {}{}",
            self.timestamp,
            self.level.prefix(),
            self.message
        )
    }
}

fn format_timestamp(hours: u32, minutes: u32, seconds: u32) -> String {
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

fn now_timestamp() -> String {
    let now = js_sys::Date::new_0();
    format_timestamp(now.get_hours(), now.get_minutes(), now.get_seconds())
}

/// Activity log, provided as a Leptos context value.
#[derive(Clone, Copy)]
pub struct ActivityLog {
    pub entries: RwSignal<Vec<LogEntry>, LocalStorage>,
}

impl Default for ActivityLog {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivityLog {
    pub fn new() -> Self {
        Self {
            entries: RwSignal::new_local(Vec::new()),
        }
    }

    pub fn log(&self, level: LogLevel, message: impl Into<String>) {
        let entry = LogEntry {
            timestamp: now_timestamp(),
            level,
            message: message.into(),
        };
        log::debug!("{}", entry.formatted());
        self.entries.update(|entries| entries.push(entry));
    }

    pub fn info(&self, message: impl Into<String>) {
        self.log(LogLevel::Info, message);
    }

    pub fn success(&self, message: impl Into<String>) {
        self.log(LogLevel::Success, message);
    }

    pub fn warn(&self, message: impl Into<String>) {
        self.log(LogLevel::Warn, message);
    }

    pub fn error(&self, message: impl Into<String>) {
        self.log(LogLevel::Error, message);
    }

    pub fn clear(&self) {
        self.entries.set(Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_timestamp_pads_to_two_digits() {
        assert_eq!(format_timestamp(1, 2, 3), "01:02:03");
        assert_eq!(format_timestamp(12, 34, 56), "12:34:56");
    }

    #[test]
    fn entry_formatting_includes_timestamp_and_level_prefix() {
        let entry = LogEntry {
            timestamp: "12:00:00".to_string(),
            level: LogLevel::Success,
            message: "Connected.".to_string(),
        };
        assert_eq!(entry.formatted(), "[12:00:00] ✓ Connected.");

        let entry = LogEntry {
            timestamp: "12:00:00".to_string(),
            level: LogLevel::Info,
            message: "Reading fixtures.".to_string(),
        };
        assert_eq!(entry.formatted(), "[12:00:00] Reading fixtures.");
    }
}
