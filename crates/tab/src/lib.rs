//! A tab is a piece of UI shown in a dock pane (see the `dock` crate). A pane holds
//! one or more tabs, one showing at a time; the pane's own settings (its title,
//! docking rules and so on) are the dock's `Pane`.
//!
//! An app usually implements [`Tab`] on a plain enum with one variant per tab.
//!
//! Styles for tab content (`.tab-body`, `.tab-hint`) are in `tab.css`, next to
//! this crate's `Cargo.toml`.

use sycamore::prelude::*;

/// Whether a tab can be dragged onto an edge to become a pane of its own (see
/// [`Tab::becomes_pane`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BecomesPane {
    /// Never, whatever the tabs it's in say.
    Off,
    /// Always, whatever the tabs it's in say.
    On,
    /// As the tabs it's in say (the dock's `Tabs::tabs_become_panes`).
    Inherit,
}

pub trait Tab: Copy + Eq + 'static {
    /// The tab's name: its label, unless [`Tab::label`] says otherwise, and what's
    /// shown while it's dragged.
    fn title(self) -> &'static str;

    /// What the tab's label shows. Defaults to [`Tab::title`]; override it to show
    /// anything else, such as an icon or a live count. It's rebuilt when signals it
    /// reads change. The dock draws the tab around it, with dragging and the × button.
    fn label(self) -> View {
        self.title().into()
    }

    /// Builds the tab's content. A dock calls this again every time its layout
    /// changes, so tabs should read their state from context rather than own it.
    fn content(self) -> View;

    /// The tab's kind: any string, such as "tool" or "document", for a pane's
    /// docking rules to name. Defaults to "". It's asked each time it's needed, so it can
    /// change as the app runs: a tab that has moved out of its home pane, say, can become
    /// another kind.
    fn kind(self) -> &'static str {
        ""
    }

    /// Whether only tabs that name this tab's kind take it: rules taking any kind, or any
    /// but some, don't. False by default.
    fn listed_only(self) -> bool {
        false
    }

    /// Whether the tab can be dragged onto an edge to become a pane of its own. Defaults to
    /// [`BecomesPane::Inherit`], leaving it to the tabs it's in. It's asked each time it's
    /// needed, so it can change as the app runs. Wherever the tab goes it keeps this: one
    /// that inherits always goes by the tabs it's in now.
    fn becomes_pane(self) -> BecomesPane {
        BecomesPane::Inherit
    }

    /// Whether the tab can be dragged to another pane. When false it can still be
    /// clicked to make it active, and closed with its ×.
    fn movable(self) -> bool {
        true
    }
}
