//! The app's dialogs: the two examples on the Dialogs menu, and Help → About.
//!
//! Each example shows its own source, read from this file between its `example:`
//! marker comments, so what it displays is the code that built it.

use std::rc::Rc;

use dialog::Dialog;
use sycamore::prelude::*;

/// What the last example dialog did, shown in the Log panel.
#[derive(Clone, Copy)]
pub struct DialogLog(pub Signal<String>);

const SOURCE: &str = include_str!("dialogs.rs");

/// The lines of this file between `// example:start <name>` and `// example:end <name>`,
/// with their shared indentation removed.
fn example(name: &str) -> String {
    let start = format!("// example:start {name}\n");
    let end = format!("// example:end {name}");
    let Some(from) = SOURCE.find(&start).map(|i| i + start.len()) else {
        return String::new();
    };
    let to = SOURCE[from..].find(&end).map_or(SOURCE.len(), |i| from + i);
    let lines: Vec<&str> = SOURCE[from..to].lines().filter(|l| !l.trim_start().starts_with("// example:")).collect();
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(indent..).unwrap_or("").trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

fn source(name: &str) -> View {
    let code = example(name);
    view! {
        pre(class="example-code") { code { (code) } }
    }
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
    let log = use_context::<DialogLog>();
    // example:start confirm
    /// Called when the dialog closes itself, by the × in its title bar.
    fn closed(log: DialogLog) {
        log.0.set("Confirm: closed with the \u{d7} button".to_string());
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
                    log.0.set("Confirm: Cancel".to_string());
                }) { "Cancel" }
                button(class="primary", on:click=move |_| {
                    open.set(false);
                    log.0.set("Confirm: OK".to_string());
                }) { "OK" }
            }
        }
    }
    // example:end confirm
}

#[component(inline_props)]
pub fn AboutDialog(open: Signal<bool>) -> View {
    view! {
        Dialog(open=open, title="About") {
            p { "Sycamore App Framework" }
            p(class="panel-hint") { (format!("Version {}", env!("CARGO_PKG_VERSION"))) }
            div(class="dialog-buttons") {
                button(class="primary", on:click=move |_| open.set(false)) { "OK" }
            }
        }
    }
}
