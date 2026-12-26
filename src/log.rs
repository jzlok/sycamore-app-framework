//! What's been done in the app, shown in the Log console in the Info pane.
//! Recording can be switched off from the Dialogs menu.

use sycamore::prelude::*;
use widgets::ConsoleText;

#[derive(Clone, Copy)]
pub struct ActionLog {
    pub last: Signal<String>,
    pub enabled: Signal<bool>,
    /// Every action recorded, newest last (the last 500).
    pub text: ConsoleText,
}

impl ActionLog {
    pub fn new() -> Self {
        Self {
            last: create_signal("None yet".to_string()),
            enabled: create_signal(true),
            text: ConsoleText::with_limit(500),
        }
    }

    pub fn record(&self, action: &str) {
        if self.enabled.get() {
            self.last.set(action.to_string());
            self.text.push(action);
        }
    }
}
