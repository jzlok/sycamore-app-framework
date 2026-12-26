//! The app's dialogs: the two examples on the Dialogs menu, Help → About, and the one
//! for files dropped on the window.
//!
//! Each example shows its own source, read from this file between its `example:`
//! marker comments, so what it displays is the code that built it.

use std::rc::Rc;

use dialog::Dialog;
use sycamore::prelude::*;

use crate::log::ActionLog;
use crate::source::{code_block, example};

const SOURCE: &str = include_str!("dialogs.rs");

fn source(name: &str) -> View {
    code_block(example(SOURCE, name))
}

#[component(inline_props)]
pub fn PopupDialog(open: Signal<bool>) -> View {
    // example:start popup
    view! {
        Dialog(open=open, close_on_outside_click=true) {
            p { "No title bar and no buttons: click anywhere outside to close." }
            (source("popup"))
        }
    }
    // example:end popup
}

#[component(inline_props)]
pub fn ConfirmDialog(open: Signal<bool>) -> View {
    let log = use_context::<ActionLog>();
    // example:start confirm
    /// Called when the dialog closes itself, by the × in its title bar.
    fn closed(log: ActionLog) {
        log.record("Confirm: closed with the \u{d7} button");
    }

    view! {
        Dialog(
            open=open,
            title="Confirm",
            close_button=true,
            on_close=Rc::new(move || closed(log)),
        ) {
            p { "A title bar with a \u{d7} to close, and Cancel and OK buttons of its own." }
            (source("confirm"))
            div(class="dialog-buttons") {
                button(on:click=move |_| {
                    open.set(false);
                    log.record("Confirm: Cancel");
                }) { "Cancel" }
                button(class="primary", on:click=move |_| {
                    open.set(false);
                    log.record("Confirm: OK");
                }) { "OK" }
            }
        }
    }
    // example:end confirm
}

/// Shown when files are dropped on the window, outside the Workspace.
#[component(inline_props)]
pub fn WindowDropDialog(open: Signal<bool>) -> View {
    view! {
        Dialog(open=open, title="Dropped on the Window") {
            p {
                "This just proves we accept drag and drop onto the window. But in this case, we're going to \
                 pretend we don't."
            }
            p { "Error: try dropping a text file into the Workspace pane." }
            div(class="dialog-buttons") {
                button(class="primary", on:click=move |_| open.set(false)) { "OK" }
            }
        }
    }
}

#[component(inline_props)]
pub fn AboutDialog(open: Signal<bool>) -> View {
    view! {
        Dialog(open=open, title="About") {
            p { "Sycamore App Framework" }
            p(class="dialog-hint") { (format!("Version {}", env!("CARGO_PKG_VERSION"))) }
            div(class="dialog-buttons") {
                button(class="primary", on:click=move |_| open.set(false)) { "OK" }
            }
        }
    }
}
