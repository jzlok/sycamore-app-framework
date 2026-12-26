//! What was last done in the app, shown in the Log panel. Recording can be
//! switched off from the Dialogs menu.

use sycamore::prelude::*;

#[derive(Clone, Copy)]
pub struct ActionLog {
    pub last: Signal<String>,
    pub enabled: Signal<bool>,
}

impl ActionLog {
    pub fn new() -> Self {
        Self {
            last: create_signal("None yet".to_string()),
            enabled: create_signal(true),
        }
    }

    pub fn record(&self, action: &str) {
        if self.enabled.get() {
            self.last.set(action.to_string());
        }
    }
}
