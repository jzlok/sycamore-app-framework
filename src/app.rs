//! The Sycamore frontend's root component.
//!
//! This crate is compiled to WASM and runs inside the Tauri webview (or a
//! plain browser via `trunk serve`/`scons web` — see the README).
//!
//! The window is a menu bar (the `menu` crate) over a dock of tabbed, resizable
//! panels (the `dock` crate). Its dialogs (the `dialog` crate) are in
//! [`crate::dialogs`], and its panels in [`crate::panels`]. Sliders come from the
//! `widgets` crate.

use std::rc::Rc;

use dock::{Dock, DockLayout, Panel};
use menu::{Menu, MenuBar, MenuItem};
use sycamore::prelude::*;
use widgets::Slider;

use crate::dialogs::{AboutDialog, ConfirmDialog, PopupDialog};
use crate::log::ActionLog;
use crate::panels::{default_layout, Panel1Level, PanelId};
use crate::source::example;

const SOURCE: &str = include_str!("app.rs");

/// A menu item with an icon, a label, and a dimmer second line describing it.
fn rich_item(icon: &'static str, label: &'static str, detail: &'static str) -> View {
    view! {
        span(class="menu-icon") { (icon) }
        span(class="menu-text") {
            span { (label) }
            span(class="menu-detail") { (detail) }
        }
    }
}

/// Panel 1's tooltip in the View menu: how to give a menu item a tooltip.
const TOOLTIP_EXAMPLE: &str = r#"Give a menu item a tooltip like this:

MenuItem::new("Save", save)
    .tooltip("Save your changes")
    .disabled_tooltip("Nothing to save")

The text can also be a closure returning a String,
which is rerun as the signals it reads change:

    .tooltip(move || format!("Save {}", name.get_clone()))"#;

#[component]
pub fn App() -> View {
    let layout = DockLayout::new(default_layout());
    let about_open = create_signal(false);
    let popup_open = create_signal(false);
    let confirm_open = create_signal(false);
    let log = ActionLog::new();
    provide_context(log);
    provide_context(Panel1Level(create_signal(50.0)));
    let view_slider = create_signal(50.0);
    let slider_tooltip = format!("Log the slider's value like this:\n\n{}", example(SOURCE, "view-slider"));

    // Placeholders: greyed out, with a tooltip saying why.
    let todo = |label| MenuItem::disabled(label).disabled_tooltip("Not part of the template yet");

    // View lists every panel, ticked while it's open: clicking one hides or shows it.
    let view_items = PanelId::ALL
        .into_iter()
        .map(|panel| {
            MenuItem::new(panel.title(), move || layout.toggle(panel))
                .checked_when(move || layout.is_open(panel))
                .tooltip(move || match panel {
                    PanelId::Panel1 => TOOLTIP_EXAMPLE.to_string(),
                    PanelId::Panel3 => "The log panel".to_string(),
                    _ if layout.is_open(panel) => format!("Hide {}", panel.title()),
                    _ => format!("Show {}", panel.title()),
                })
        })
        .chain([
            MenuItem::separator(),
            // A slider in the menu: each move writes its value to the Log.
            MenuItem::custom(move || {
                let tooltip = slider_tooltip.clone();
                // example:start view-slider
                view! {
                    div(class="menu-slider", title=tooltip) {
                        span { "Slider" }
                        Slider(
                            value=view_slider,
                            on_change=Rc::new(move |v| log.record(&format!("View slider: {v}"))),
                        )
                    }
                }
                // example:end view-slider
            }),
            MenuItem::separator(),
            MenuItem::new("Reset Layout", move || layout.reset())
                .enabled_when(move || !layout.is_initial())
                .tooltip("Put every panel back where it started")
                .disabled_tooltip("The layout is already as it started"),
        ]);

    let menus = vec![
        Menu::new("File", [todo("New"), todo("Open"), todo("Save")]),
        Menu::new("Edit", [todo("Undo"), todo("Redo"), todo("Preferences")]),
        Menu::new("View", view_items),
        // Menu entries can hold any content: here a heading, items with an icon and a
        // second line, and a checkbox that works inside the open menu.
        Menu::new("Dialogs", [
            MenuItem::custom(|| view! { div(class="menu-heading") { "Example dialogs" } }),
            MenuItem::new(
                || rich_item("\u{25ad}", "Popup", "No title bar; click outside to close"),
                move || popup_open.set(true),
            )
            .tooltip("Open the popup example"),
            MenuItem::new(
                || rich_item("\u{2611}", "Confirm", "Title bar, \u{d7} button, Cancel and OK"),
                move || confirm_open.set(true),
            )
            .tooltip("Open the confirm example"),
            MenuItem::separator(),
            MenuItem::custom(move || {
                view! {
                    label(class="menu-option") {
                        input(r#type="checkbox", bind:checked=log.enabled)
                        "Record actions in the Log"
                    }
                }
            }),
        ]),
        Menu::new("Help", [MenuItem::new("About", move || about_open.set(true)).tooltip("Show the app's name and version")]),
    ];

    view! {
        div(class="app") {
            MenuBar(menus=menus)
            Dock(layout=layout)
            AboutDialog(open=about_open)
            PopupDialog(open=popup_open)
            ConfirmDialog(open=confirm_open)
        }
    }
}
