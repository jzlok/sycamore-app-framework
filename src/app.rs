//! The Sycamore frontend's root component.
//!
//! This crate is compiled to WASM and runs inside the Tauri webview (or a
//! plain browser via `trunk serve`/`scons web` — see the README).
//!
//! The window is a menu bar (the `menu` crate) over a dock of tabbed, resizable
//! panes of tabs (the `dock` crate). Its dialogs (the `dialog` crate) are in
//! [`crate::dialogs`], and its tabs and panes in [`crate::tabs`]. Sliders come from the
//! `widgets` crate.

use std::rc::Rc;

use dock::{Dock, DockLayout};
use filedrop::{window_file_drop, FileDrop};
use menu::{ContextMenu, Menu, MenuBar, MenuItem};
use sycamore::prelude::*;
use widgets::Slider;

use crate::dialogs::{AboutDialog, ConfirmDialog, PopupDialog, WindowDropDialog};
use crate::log::ActionLog;
use crate::tabs::{
    default_layout, next_tab, AwayChildren, FlexibleMenu, LayoutSlot, RightPaneLoneTab, Tab1Level, TabId,
    WorkspaceDocking, PANES,
};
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

/// The Stuff pane's tooltip in the View menu: how to give a menu item a tooltip.
const TOOLTIP_EXAMPLE: &str = r#"Give a menu item a tooltip like this:

MenuItem::new("Save", save)
    .tooltip("Save your changes")
    .disabled_tooltip("Nothing to save")

The text can also be a closure returning a String,
which is rerun as the signals it reads change:

    .tooltip(move || format!("Save {}", name.get_clone()))"#;

#[component]
pub fn App() -> View {
    let about_open = create_signal(false);
    let popup_open = create_signal(false);
    let confirm_open = create_signal(false);
    let window_drop_open = create_signal(false);
    let log = ActionLog::new();
    provide_context(log);
    provide_context(Tab1Level(create_signal(50.0)));
    let workspace_docking = create_signal(true);
    provide_context(WorkspaceDocking(workspace_docking));
    let right_lone_tab = create_signal(true);
    provide_context(RightPaneLoneTab(right_lone_tab));
    provide_context(AwayChildren::new());
    let layout_slot = create_signal(None);
    provide_context(LayoutSlot(layout_slot));
    let flexible_menu = create_signal(None);
    provide_context(FlexibleMenu(flexible_menu));
    // After the switches above: the layout's panes read them.
    let layout = DockLayout::new(default_layout());
    layout_slot.set(Some(layout));
    // Files dropped on the window: its callback, given them once dropped, pretends it
    // can't take them, saying so. Panes with their own (the Workspace's) take files
    // dropped on them instead.
    window_file_drop(FileDrop::new(move |files| {
        log.record(&format!("Window: {} file(s) dropped, and turned away", files.len()));
        window_drop_open.set(true);
    }));
    // For tabs that change the layout, such as Stubborn's Add Child button.
    provide_context(layout);
    let view_slider = create_signal(50.0);
    let slider_tooltip = format!("Log the slider's value like this:\n\n{}", example(SOURCE, "view-slider"));

    // Placeholders: greyed out, with a tooltip saying why.
    let todo = |label| MenuItem::disabled(label).disabled_tooltip("Not part of the template yet");

    // View lists every pane, ticked while it's showing: clicking one hides or shows it.
    let view_items = PANES
        .into_iter()
        .map(|(id, label)| {
            MenuItem::new(label, move || layout.toggle_pane(id))
                .checked_when(move || layout.is_pane_shown(id))
                .tooltip(move || match id {
                    "stuff" => TOOLTIP_EXAMPLE.to_string(),
                    "info" => "The info pane".to_string(),
                    _ if layout.is_pane_shown(id) => format!("Hide {label}"),
                    _ => format!("Show {label}"),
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
            MenuItem::new("Workspace Allows Docking", move || workspace_docking.set(!workspace_docking.get()))
                .checked_when(move || workspace_docking.get())
                .tooltip("Whether other tabs can be dropped into the Workspace pane, as a tab or beside it."),
            MenuItem::new("Right Pane Shows a Lone Tab", move || right_lone_tab.set(!right_lone_tab.get()))
                .checked_when(move || right_lone_tab.get())
                .tooltip("Whether the right-hand pane shows its tab strip while it holds one tab. Dock another tab there and the tabs appear either way."),
            MenuItem::new("Clear Log", move || log.text.clear())
                .enabled_when(move || !log.text.is_empty())
                .tooltip("Empty the Log console in the Info pane")
                .disabled_tooltip("The Log is already empty"),
            MenuItem::separator(),
            MenuItem::new("Reset Layout", move || layout.reset())
                .enabled_when(move || !layout.is_initial())
                .tooltip("Put every tab and pane back where they started")
                .disabled_tooltip("The layout is already as it started"),
        ]);

    // Flexible's context menu, opened by right-clicking it: for show, but for Add Content.
    // Right-click near the window's edges and it opens the other side of the pointer.
    let pretend = move |name: &'static str| move || log.record(&format!("Flexible's context menu: {name}"));
    let flexible_items = vec![
        MenuItem::new("Cut", pretend("Cut")).tooltip("Pretends to cut, and says so in the Log"),
        MenuItem::new("Copy", pretend("Copy")).tooltip("Pretends to copy, and says so in the Log"),
        MenuItem::disabled("Paste").disabled_tooltip("Nothing to paste: this menu is for show"),
        MenuItem::separator(),
        MenuItem::new("Add Content", move || {
            if let Some(next) = next_tab(layout, TabId::Content) {
                layout.add_tab("flexible", next);
            }
        })
        .enabled_when(move || next_tab(layout, TabId::Content).is_some())
        .tooltip("Add a content tab to Flexible, as its toolbar's button does")
        .disabled_tooltip("Flexible has all its content"),
        MenuItem::separator(),
        MenuItem::new("Properties\u{2026}", pretend("Properties")).tooltip("Pretends to show properties"),
    ];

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
            WindowDropDialog(open=window_drop_open)
            ContextMenu(at=flexible_menu, items=flexible_items)
        }
    }
}
