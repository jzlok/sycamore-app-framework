//! This app's panels, and where they start in the dock.
//!
//! To add a panel: add a [`PanelId`] variant (and list it in [`PanelId::ALL`]),
//! give it a title and content in the [`Panel`] impl, and place it in
//! [`default_layout`].

use std::rc::Rc;

use dock::{DockTree, Panel};
use sycamore::prelude::*;
use widgets::{Orientation, Slider};

use crate::log::ActionLog;
use crate::source::example;

const SOURCE: &str = include_str!("panels.rs");

/// Panel 1's slider value. It's kept in context, not in the panel, because the dock
/// rebuilds a panel's content whenever the layout changes.
#[derive(Clone, Copy)]
pub struct Panel1Level(pub Signal<f64>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelId {
    Panel1,
    Panel2,
    Panel3,
    Panel4,
}

impl PanelId {
    /// Every panel, in the order the View menu lists them.
    pub const ALL: [PanelId; 4] = [PanelId::Panel1, PanelId::Panel2, PanelId::Panel3, PanelId::Panel4];
}

impl Panel for PanelId {
    fn title(self) -> &'static str {
        match self {
            PanelId::Panel1 => "Panel 1",
            PanelId::Panel2 => "Panel 2",
            PanelId::Panel3 => "Log",
            PanelId::Panel4 => "Panel 4",
        }
    }

    fn content(self) -> View {
        match self {
            PanelId::Panel1 => {
                let Panel1Level(level) = use_context::<Panel1Level>();
                let log = use_context::<ActionLog>();
                let tooltip = format!("Log the slider's value like this:\n\n{}", example(SOURCE, "panel1-slider"));
                // example:start panel1-slider
                view! {
                    div(class="panel slider-panel") {
                        div(class="slider-box", title=tooltip) {
                            Slider(
                                value=level,
                                orientation=Orientation::Vertical,
                                label="Level",
                                on_change=Rc::new(move |v| log.record(&format!("Panel 1 slider: {v}"))),
                            )
                            span(class="slider-value") { (level.get()) }
                        }
                    }
                }
                // example:end panel1-slider
            }
            PanelId::Panel2 => view! {
                div(class="panel hello-panel") {
                    h1 { "Hello, world!" }
                    p(class="panel-hint") { "Drag a tab onto another panel to dock it there." }
                }
            },
            PanelId::Panel3 => {
                let log = use_context::<ActionLog>();
                view! {
                    div(class="panel") {
                        p(class="panel-hint") { (PanelId::Panel3.title()) }
                        p { "Last action: " (log.last.get_clone()) }
                    }
                }
            }
            other => view! {
                div(class="panel") {
                    p(class="panel-hint") { (other.title()) }
                }
            },
        }
    }
}

/// The starting layout: Panel 1 | (Panel 2 over Panel 3) | Panel 4.
pub fn default_layout() -> DockTree<PanelId> {
    DockTree::row([
        (1.0, DockTree::leaf([PanelId::Panel1])),
        (
            3.5,
            DockTree::column([
                (3.0, DockTree::leaf([PanelId::Panel2])),
                (1.0, DockTree::leaf([PanelId::Panel3])),
            ]),
        ),
        (1.3, DockTree::leaf([PanelId::Panel4])),
    ])
}
