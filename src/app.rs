//! The Sycamore frontend's root component.
//!
//! This crate is compiled to WASM and runs inside the Tauri webview (or a
//! plain browser via `trunk serve`/`scons web` — see the README).
//!
//! The window is a menu bar (the `menu` crate) over a dock of tabbed, resizable
//! panels (the `dock` crate). Its dialogs (the `dialog` crate) are in
//! [`crate::dialogs`], and its panels in [`crate::panels`].

use dock::{Dock, DockLayout, Panel};
use menu::{Menu, MenuBar, MenuItem};
use sycamore::prelude::*;

use crate::dialogs::{AboutDialog, ConfirmDialog, DialogLog, PopupDialog};
use crate::panels::{default_layout, PanelId};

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
    provide_context(DialogLog(create_signal("None yet".to_string())));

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
            MenuItem::new("Reset Layout", move || layout.reset())
                .enabled_when(move || !layout.is_initial())
                .tooltip("Put every panel back where it started")
                .disabled_tooltip("The layout is already as it started"),
        ]);

    let menus = vec![
        Menu::new("File", [todo("New"), todo("Open"), todo("Save")]),
        Menu::new("Edit", [todo("Undo"), todo("Redo"), todo("Preferences")]),
        Menu::new("View", view_items),
        Menu::new("Dialogs", [
            MenuItem::new("Popup", move || popup_open.set(true))
                .tooltip("No title bar; closes when you click outside it"),
            MenuItem::new("Confirm", move || confirm_open.set(true))
                .tooltip("A title bar with a close button, and Cancel and OK"),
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
