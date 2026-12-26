//! The Sycamore frontend's root component.
//!
//! This crate is compiled to WASM and runs inside the Tauri webview (or a
//! plain browser via `trunk serve`/`scons web` — see the README).
//!
//! The window is a menu bar (the `menu` crate) over a dock of tabbed, resizable
//! panels (the `dock` crate), plus an About box (the `dialog` crate). This
//! app's panels are in [`crate::panels`].

use dialog::Dialog;
use dock::{Dock, DockLayout, Panel};
use menu::{Menu, MenuBar, MenuItem};
use sycamore::prelude::*;

use crate::panels::{default_layout, PanelId};

#[component]
pub fn App() -> View {
    let layout = DockLayout::new(default_layout());
    let about_open = create_signal(false);

    // Placeholders: greyed out, with a tooltip saying why.
    let todo = |label| MenuItem::disabled(label).disabled_tooltip("Not part of the template yet");

    // View lists every panel, to bring it to the front or reopen it once closed. The
    // tooltip follows the panel's state.
    let view_items = PanelId::ALL
        .into_iter()
        .map(|panel| {
            MenuItem::new(panel.title(), move || layout.show(panel)).tooltip(move || {
                if layout.is_open(panel) {
                    format!("Bring {} to the front", panel.title())
                } else {
                    format!("Reopen {}", panel.title())
                }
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
        Menu::new("Help", [MenuItem::new("About", move || about_open.set(true)).tooltip("Show the app's name and version")]),
    ];

    view! {
        div(class="app") {
            MenuBar(menus=menus)
            Dock(layout=layout)
            Dialog(open=about_open, title="About") {
                p { "Sycamore App Framework" }
                p(class="panel-hint") { (format!("Version {}", env!("CARGO_PKG_VERSION"))) }
            }
        }
    }
}
