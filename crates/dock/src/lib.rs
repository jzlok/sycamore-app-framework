//! Docking: panes of tabs in a tree of resizable splits. Drag a tab onto another
//! pane to add it there as a tab (centre / tab strip / name bar) or split that pane
//! (edges). Each tab has a close button; [`DockLayout::show`] brings a closed tab back.
//!
//! The app supplies the tabs by implementing [`Tab`] (from the `tab` crate),
//! describes the panes they start in with a [`DockTree`], and renders a [`Dock`]
//! for the resulting [`DockLayout`]:
//!
//! ```ignore
//! let layout = DockLayout::new(DockTree::row([
//!     (1.0, DockTree::pane(Pane::new().name("Notes").component(notes))),
//!     (3.0, DockTree::tabs(Pane::new().name("Editors"), Tabs::new([MyTab::Editor, MyTab::Preview]))),
//! ]));
//! view! { Dock(layout=layout) }
//! ```
//!
//! A pane holds one component or nothing: a [`Component`] (anything with a name and
//! a view), or [`Tabs`], the component that holds tabs. Its [`Pane`] settings give it
//! an optional name and tooltips; its [`Tabs`] settings say which kinds of tab may be
//! docked there, how they look, and whether the pane hides a lone tab or closes once
//! it has no tabs. Panes made by splitting have the defaults.
//!
//! Tab contents are rebuilt whenever the layout changes, so tabs must not own
//! long-lived state: keep it in signals provided as context above the [`Dock`].
//!
//! Styles are in `dock.css`, next to this crate's `Cargo.toml`.

use std::rc::Rc;

use cursor::{clear_cursor, set_cursor, Cursor};
use filedrop::FileDrop;
use sycamore::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::PointerEvent;

pub use tab::{BecomesPane, Tab};

/// Distance (in pixels) a pointer must move from a tab before it counts as a drag rather than a click.
const DRAG_THRESHOLD: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SplitDir {
    Row,
    Column,
}

/// A side of a pane, or of the window (see [`Pane::refuse_panes`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where a refused drop would go (see [`Pane::refuse_panes`]): beside the pane itself,
/// on its own side, or along the window's edge that the pane lies against, which comes
/// between the pane and the window there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beside {
    Pane,
    Window,
}

/// Where a tab went when it left a pane's tabs (see [`Tabs::on_tab_left`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    /// Dropped on an edge, it became a pane of its own ([`Tabs::tabs_become_panes`]).
    OwnPane,
    /// Into another pane's tabs.
    OtherTabs,
    /// Closed.
    Closed,
}

/// Which of the window's edges a pane touches, worked out from where it is in the
/// layout (see [`Pane::refuse_panes`]). A pane beside only hidden panes touches the
/// edge they'd otherwise be between.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowEdges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl WindowEdges {
    const ALL: Self = Self { left: true, right: true, top: true, bottom: true };

    /// Whether the pane touches the window's `edge`.
    pub fn touches(self, edge: Edge) -> bool {
        match edge {
            Edge::Left => self.left,
            Edge::Right => self.right,
            Edge::Top => self.top,
            Edge::Bottom => self.bottom,
        }
    }
}

/// The whole window, as a drop target: dropping on one of its edges puts a pane along
/// that side of the window. Pane ids count up from 0, so never reach it.
const WINDOW: u32 = u32::MAX;

/// The drop zones on a pane's (or the window's) edges, as opposed to its centre.
const EDGE_ZONES: [Zone; 4] = [Zone::Left, Zone::Right, Zone::Top, Zone::Bottom];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

impl Zone {
    fn from_edge(edge: Edge) -> Self {
        match edge {
            Edge::Left => Zone::Left,
            Edge::Right => Zone::Right,
            Edge::Top => Zone::Top,
            Edge::Bottom => Zone::Bottom,
        }
    }

    /// The side of the pane this zone is on; `None` for the centre.
    fn edge(self) -> Option<Edge> {
        match self {
            Zone::Center => None,
            Zone::Left => Some(Edge::Left),
            Zone::Right => Some(Edge::Right),
            Zone::Top => Some(Edge::Top),
            Zone::Bottom => Some(Edge::Bottom),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Zone::Center => "center",
            Zone::Left => "left",
            Zone::Right => "right",
            Zone::Top => "top",
            Zone::Bottom => "bottom",
        }
    }

    /// Arrow glyph shown for this zone's drop indicator. Center has no icon -- it's merged
    /// via the tab strip or by dropping in the (otherwise unmarked) middle of the pane.
    fn icon(self) -> &'static str {
        match self {
            Zone::Center => "",
            Zone::Left => "\u{25c0}",
            Zone::Right => "\u{25b6}",
            Zone::Top => "\u{25b2}",
            Zone::Bottom => "\u{25bc}",
        }
    }
}

/// Which kinds of tab may be docked into a pane's [`Tabs`] (see [`Tabs::docks_with`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Docking {
    /// Any kind.
    #[default]
    Any,
    /// Only these kinds.
    Only(&'static [&'static str]),
    /// Any kind except these.
    Except(&'static [&'static str]),
}

impl Docking {
    /// Whether a tab of this kind may dock.
    pub fn allows(self, kind: &str) -> bool {
        match self {
            Docking::Any => true,
            Docking::Only(kinds) => kinds.contains(&kind),
            Docking::Except(kinds) => !kinds.contains(&kind),
        }
    }

    /// Whether `tab` may dock: its kind is allowed, and named if it must be
    /// ([`Tab::listed_only`]).
    pub fn allows_tab<T: Tab>(self, tab: T) -> bool {
        match self {
            Docking::Only(kinds) => kinds.contains(&tab.kind()),
            _ => !tab.listed_only() && self.allows(tab.kind()),
        }
    }
}

/// A yes/no setting that can be fixed (`true`/`false`) or a closure that reads
/// signals, so it can change while the app runs.
pub trait IntoFlag {
    fn into_flag(self) -> Rc<dyn Fn() -> bool>;
}

impl IntoFlag for bool {
    fn into_flag(self) -> Rc<dyn Fn() -> bool> {
        Rc::new(move || self)
    }
}

impl<F: Fn() -> bool + 'static> IntoFlag for F {
    fn into_flag(self) -> Rc<dyn Fn() -> bool> {
        Rc::new(self)
    }
}

/// Something a pane can hold: a name and the view it shows. A pane holds one
/// component or nothing (see [`Pane::component`]).
///
/// ```ignore
/// Component::new("Hello", || view! { p { "Hello, world!" } })
/// ```
#[derive(Clone)]
pub struct Component {
    name: &'static str,
    view: Rc<dyn Fn() -> View>,
    hide_pane_name: Option<Rc<dyn Fn() -> bool>>,
}

impl Component {
    /// A component called `name`, built by `view`. Like tab content it's rebuilt
    /// whenever the layout changes, so keep its state in context.
    pub fn new(name: &'static str, view: impl Fn() -> View + 'static) -> Self {
        Self { name, view: Rc::new(view), hide_pane_name: None }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Hide the name bar of the pane holding it, whatever the pane's settings say,
    /// while this returns true. It's asked whenever the layout changes.
    pub fn hide_pane_name(mut self, hide: impl IntoFlag) -> Self {
        self.hide_pane_name = Some(hide.into_flag());
        self
    }
}

/// The component that holds a pane's [`Tab`]s: one showing at a time, under a strip
/// of their labels. Tabs are dragged from one pane's `Tabs` to another's, or onto a
/// pane's edge to make a new pane beside it. Its settings say which tabs it takes and
/// how they look. Give a pane its tabs with [`DockTree::tabs`].
///
/// A tab dropped into a pane that holds nothing gets a default `Tabs` there, which
/// goes again (leaving the pane empty) when its last tab is moved away.
///
/// ```ignore
/// Tabs::new([MyTab::Editor, MyTab::Preview])
///     .name("Documents")
///     .class("compact-tabs")
///     .docks_with(Docking::Except(&["tool"]))
///     .close_when_empty(false)
/// ```
#[derive(Clone)]
pub struct Tabs<T> {
    name: &'static str,
    description: Option<&'static str>,
    empty_tooltip: Option<String>,
    tabs: Vec<T>,
    /// The tab showing; `None` only while there are none.
    active: Option<T>,
    class: &'static str,
    docks_with: Docking,
    allow_docking: Option<Rc<dyn Fn() -> bool>>,
    hide_lone_tab: Option<Rc<dyn Fn() -> bool>>,
    close_when_empty: bool,
    show_name_when_empty: bool,
    name_from_lone_tab: bool,
    hide_pane_name: Option<Rc<dyn Fn(&[T]) -> bool>>,
    tabs_become_panes: bool,
    new_panes: Option<Rc<dyn Fn(T, Tabs<T>) -> Tabs<T>>>,
    refusal: Option<&'static str>,
    on_tab_left: Option<Rc<dyn Fn(T, Went)>>,
    on_tab_joined: Option<Rc<dyn Fn(T)>>,
    empty_view: Option<Rc<dyn Fn() -> View>>,
    /// Made by dropping a tab into an empty pane, so it goes once it's empty again.
    dropped_in: bool,
}

impl<T: Tab> Tabs<T> {
    /// Holding these tabs, the first one showing. The defaults: named "Tabs", any tab
    /// may dock, a lone tab keeps its tab strip, the pane closes once it has no tabs,
    /// and if it doesn't, the name shows in its middle.
    pub fn new(tabs: impl IntoIterator<Item = T>) -> Self {
        let tabs: Vec<T> = tabs.into_iter().collect();
        Self {
            name: "Tabs",
            description: None,
            empty_tooltip: None,
            active: tabs.first().copied(),
            tabs,
            class: "",
            docks_with: Docking::Any,
            allow_docking: None,
            hide_lone_tab: None,
            close_when_empty: true,
            show_name_when_empty: true,
            name_from_lone_tab: false,
            hide_pane_name: None,
            tabs_become_panes: false,
            new_panes: None,
            refusal: None,
            on_tab_left: None,
            on_tab_joined: None,
            empty_view: None,
            dropped_in: false,
        }
    }

    /// A pane that had nothing in it, holding `tab`.
    fn dropped_into(tab: T) -> Self {
        Self { dropped_in: true, ..Self::new([tab]) }
    }

    /// Its name, shown in the pane's name bar if the pane
    /// [shows its component's name](Pane::show_component_name), and in the middle of
    /// the pane while there are no tabs, if there's no [`description`](Self::description).
    pub fn name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    /// Text shown in the middle of the pane while there are no tabs, in place of the
    /// name: what can be docked here, say.
    pub fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    /// A tooltip for the middle of the pane while there are no tabs, gone once one is
    /// docked. It takes the place of the pane's own
    /// [`empty_tooltip`](Pane::empty_tooltip), if it has one.
    pub fn empty_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.empty_tooltip = Some(tooltip.into());
        self
    }

    /// What to show in the middle of the pane while there are no tabs, in place of the
    /// [`description`](Self::description) or name: anything, such as text with a button
    /// that adds a tab ([`DockLayout::add_tab`]). Shown only if the name would be
    /// ([`show_name_when_empty`](Self::show_name_when_empty)).
    pub fn empty_view(mut self, view: impl Fn() -> View + 'static) -> Self {
        self.empty_view = Some(Rc::new(view));
        self
    }

    /// Say so when a tab these tabs won't take is dragged over the pane's middle: `text`
    /// shows there, and the pointer becomes "not allowed" ([`cursor::Cursor::NotAllowed`]).
    /// Without it, such a tab simply finds no drop target there.
    pub fn refusal(mut self, text: &'static str) -> Self {
        self.refusal = Some(text);
        self
    }

    /// Let these tabs become panes: one dragged onto a pane's edge, or the window's,
    /// becomes a pane of its own there. False by default, when tabs can only move
    /// between tabs. This is for tabs that leave it to the tabs they're in
    /// ([`BecomesPane::Inherit`], the default); a tab can say for itself, wherever it is
    /// ([`Tab::becomes_pane`]). The new pane is made with settings tabs already have: it hides its
    /// tab strip for the lone tab, its name bar shows that tab's title, it closes once
    /// it's empty, and it takes what these tabs take (and lets its tabs become panes too).
    /// Dragged by its name bar it moves like any pane, and can also go back into tabs that
    /// take its tab, as that tab, closing behind it.
    pub fn tabs_become_panes(mut self, become_panes: bool) -> Self {
        self.tabs_become_panes = become_panes;
        self
    }

    /// Whether `tab`, among these tabs, can become a pane of its own: as it says, or as
    /// these tabs say if it leaves it to them.
    fn lets_become_pane(&self, tab: T) -> bool {
        match tab.becomes_pane() {
            BecomesPane::Off => false,
            BecomesPane::On => true,
            BecomesPane::Inherit => self.tabs_become_panes,
        }
    }

    /// The pane's lone tab, if the pane, dragged by its name bar, can put it into other
    /// tabs in its own place: the strip is hidden for it, so there's no tab to drag, and
    /// the pane closes without it, so it's the pane going in as a tab.
    fn lone_tab_docks(&self) -> Option<T> {
        match self.tabs[..] {
            [tab] if self.hides_lone_tab() && self.close_when_empty => Some(tab),
            _ => None,
        }
    }

    /// Called with a tab when it leaves these tabs, and where it [went](Went): dragged
    /// into another pane's tabs, onto an edge as a pane of its own, or closed. Not called
    /// when it's only moved among them.
    pub fn on_tab_left(mut self, left: impl Fn(T, Went) + 'static) -> Self {
        self.on_tab_left = Some(Rc::new(left));
        self
    }

    /// Called with a tab when it joins these tabs: dragged in from another pane, or added
    /// by [`DockLayout::add_tab`]. Not called when it's only moved among them.
    pub fn on_tab_joined(mut self, joined: impl Fn(T) + 'static) -> Self {
        self.on_tab_joined = Some(Rc::new(joined));
        self
    }

    /// Shape the tabs of a pane made from one of these tabs
    /// ([`tabs_become_panes`](Self::tabs_become_panes)): `shape` is given the tab and the
    /// tabs made for it, copying these tabs' settings, and returns them changed, say to
    /// take any kind of tab, or none.
    ///
    /// ```ignore
    /// // A child's own pane takes any tab, though its home takes only children
    /// Tabs::new([]).docks_with(Docking::Only(&["child"])).new_panes(|_, tabs| tabs.docks_with(Docking::Any))
    /// ```
    pub fn new_panes(mut self, shape: impl Fn(T, Tabs<T>) -> Tabs<T> + 'static) -> Self {
        self.new_panes = Some(Rc::new(shape));
        self
    }

    /// A CSS class put on the whole pane, so the app's CSS can restyle its tabs,
    /// e.g. `.leaf.compact .tab { font-size: 11px; }`. Every tab docked here takes
    /// on the look while it's here.
    pub fn class(mut self, class: &'static str) -> Self {
        self.class = class;
        self
    }

    /// Which kinds of tab (see `Tab::kind`) may be docked in among these tabs. Any
    /// tab can still be put beside the pane, on one of its edges. Tabs already here
    /// can always be rearranged.
    pub fn docks_with(mut self, docking: Docking) -> Self {
        self.docks_with = docking;
        self
    }

    /// Allow other tabs to dock in among these at all, whatever
    /// [`docks_with`](Self::docks_with) says. Any tab can still be put beside the
    /// pane, on one of its edges.
    pub fn allow_docking(mut self, allow: impl IntoFlag) -> Self {
        self.allow_docking = Some(allow.into_flag());
        self
    }

    /// Hide the tab strip while there's a single tab. Docking another tab here
    /// brings the strip back, and it goes again when one's left.
    pub fn hide_lone_tab(mut self, hide: impl IntoFlag) -> Self {
        self.hide_lone_tab = Some(hide.into_flag());
        self
    }

    /// Close Pane if there are no tabs. True by default; when false, the pane stays
    /// in the layout once its last tab is closed or moved away, showing its name,
    /// and tabs can be docked back into it.
    pub fn close_when_empty(mut self, close: bool) -> Self {
        self.close_when_empty = close;
        self
    }

    /// Show the [`description`](Self::description), or the name if there's none, in
    /// the middle of the pane while there are no tabs (when the pane doesn't
    /// [close when empty](Self::close_when_empty)). True by default; when false, the
    /// pane is left blank.
    pub fn show_name_when_empty(mut self, show: bool) -> Self {
        self.show_name_when_empty = show;
        self
    }

    /// While there's a single tab, go by that tab's title in place of the name (in the
    /// pane's name bar, if the pane [shows its component's name](Pane::show_component_name)).
    /// False by default.
    pub fn name_from_lone_tab(mut self, lone: bool) -> Self {
        self.name_from_lone_tab = lone;
        self
    }

    /// Hide the name bar of the pane holding these tabs, whatever the pane's settings
    /// say, while `hide` returns true. It's given the tabs here, and asked whenever
    /// the layout changes, so it can hide the bar once a tab is docked:
    ///
    /// ```ignore
    /// Tabs::new([]).hide_pane_name(|tabs: &[MyTab]| !tabs.is_empty())
    /// ```
    pub fn hide_pane_name(mut self, hide: impl Fn(&[T]) -> bool + 'static) -> Self {
        self.hide_pane_name = Some(Rc::new(hide));
        self
    }

    /// The name to show: the lone tab's title if [`name_from_lone_tab`](Self::name_from_lone_tab)
    /// says so, otherwise the name.
    fn shown_name(&self) -> &'static str {
        match self.tabs.as_slice() {
            [tab] if self.name_from_lone_tab => tab.title(),
            _ => self.name,
        }
    }

    /// Whether `dragged` may join these tabs: docking must be allowed
    /// ([`allow_docking`](Self::allow_docking)) and the tab's kind accepted
    /// ([`docks_with`](Self::docks_with)). A tab can always be rearranged among its own.
    fn accepts(&self, dragged: T) -> bool {
        self.tabs.contains(&dragged)
            || (self.allow_docking.as_ref().map_or(true, |allow| allow()) && self.docks_with.allows_tab(dragged))
    }

    fn hides_lone_tab(&self) -> bool {
        self.hide_lone_tab.as_ref().is_some_and(|hide| hide())
    }

    /// Adds `tab` at the end, showing it.
    fn push(&mut self, tab: T) {
        self.tabs.push(tab);
        self.active = Some(tab);
    }
}

/// A pane's settings. The defaults are a plain pane: no name and no component. A
/// pane holds one component or nothing: a [`Component`] set here, or [`Tabs`] given
/// with [`DockTree::tabs`].
///
/// ```ignore
/// Pane::new()
///     .name("Output")
///     .component(Component::new("Log", || view! { ... }))
///     .show_component_name(true)
/// ```
#[derive(Clone)]
pub struct Pane {
    id: Option<&'static str>,
    hidden: bool,
    name: Option<&'static str>,
    name_tooltip: Option<&'static str>,
    show_component_name: bool,
    tooltip: Option<&'static str>,
    empty_tooltip: Option<String>,
    hide_name_when_filled: Option<Rc<dyn Fn() -> bool>>,
    refuse_panes: Option<Rc<dyn Fn(Edge, WindowEdges, Beside) -> bool>>,
    refuse_tabs: Option<Rc<dyn Fn(Edge, WindowEdges, Beside) -> bool>>,
    movable: Option<Rc<dyn Fn() -> bool>>,
    allow_tabs: Option<Rc<dyn Fn() -> bool>>,
    file_drop: Option<FileDrop>,
    toolbars: Vec<(Edge, Rc<dyn Fn() -> View>)>,
    on_context_menu: Option<Rc<dyn Fn(f64, f64)>>,
    component: Option<Component>,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            id: None,
            hidden: false,
            name: None,
            name_tooltip: None,
            show_component_name: false,
            tooltip: None,
            empty_tooltip: None,
            hide_name_when_filled: None,
            refuse_panes: None,
            refuse_tabs: None,
            movable: None,
            allow_tabs: None,
            file_drop: None,
            toolbars: Vec::new(),
            on_context_menu: None,
            component: None,
        }
    }
}

impl Pane {
    pub fn new() -> Self {
        Self::default()
    }

    /// An id the app can use to show and hide the pane ([`DockLayout::toggle_pane`]
    /// and friends), for instance from a View menu.
    pub fn id(mut self, id: &'static str) -> Self {
        self.id = Some(id);
        self
    }

    /// Start the pane hidden. A hidden pane keeps its place and contents but isn't
    /// drawn; its neighbours take its space until it's shown again.
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    /// The pane's name, shown in a bar across its top, and in its middle while it
    /// holds nothing. Dragging the bar moves the pane beside another, onto one of its
    /// edges, unless it isn't [`movable`](Self::movable); a pane with no bar can't be
    /// moved. Dropping a tab on the bar docks the tab here, as dropping on the tab
    /// strip does.
    pub fn name(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    /// A tooltip for the name bar, describing the pane.
    pub fn name_tooltip(mut self, tooltip: &'static str) -> Self {
        self.name_tooltip = Some(tooltip);
        self
    }

    /// Show the name of the pane's component (or of its [`Tabs`]) in the name bar,
    /// in place of the pane's own name, while it holds one.
    pub fn show_component_name(mut self, show: bool) -> Self {
        self.show_component_name = show;
        self
    }

    /// A tooltip shown when hovering over the pane's body (below its name and tabs),
    /// whatever it holds, unless the content has a tooltip of its own.
    pub fn tooltip(mut self, tooltip: &'static str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// A tooltip shown only while the pane is empty: holding nothing, or tabs with no
    /// tabs in them. It's on the middle of the pane, where its name or its tabs'
    /// description shows, so it goes once anything's docked, and while it shows it takes
    /// the place of the [`tooltip`](Self::tooltip). Empty tabs can have their own
    /// ([`Tabs::empty_tooltip`]), which is used instead.
    pub fn empty_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.empty_tooltip = Some(tooltip.into());
        self
    }

    /// The tooltip for the pane while it's empty, holding `tabs` (if any): the tabs'
    /// own, or else the pane's; blank if neither has one.
    fn shown_empty_tooltip<T: Tab>(&self, tabs: Option<&Tabs<T>>) -> String {
        tabs.and_then(|tabs| tabs.empty_tooltip.clone()).or_else(|| self.empty_tooltip.clone()).unwrap_or_default()
    }

    /// Hide the name bar while the pane holds something (a component or tabs), so it
    /// shows only while the pane is empty. What the pane holds can also hide the bar
    /// itself ([`Tabs::hide_pane_name`], [`Component::hide_pane_name`]).
    pub fn hide_name_when_filled(mut self, hide: impl IntoFlag) -> Self {
        self.hide_name_when_filled = Some(hide.into_flag());
        self
    }

    /// Refuse a pane dragged by its name bar where `refuse` returns true. It's asked
    /// about each side of this pane ([`Beside::Pane`]), and about each window edge this
    /// pane touches ([`Beside::Window`]), since a pane put along that edge of the window
    /// would come between them; either way with the window edges this pane touches where
    /// it is now, so a rule can follow the pane as it moves. A refused arrow doesn't show
    /// while a pane is dragged. Tabs can still be dropped anywhere, unless refused too
    /// ([`refuse_tabs`](Self::refuse_tabs)).
    ///
    /// ```ignore
    /// // Nothing between this pane and the window, wherever it touches it
    /// Pane::new().refuse_panes(|edge, at, _| at.touches(edge))
    /// // Nothing above it, wherever it is
    /// Pane::new().refuse_panes(|edge, _, _| edge == Edge::Top)
    /// // Nothing just below it while it's against the window's bottom, though a pane can
    /// // still go along the window's bottom, under everything
    /// Pane::new().refuse_panes(|edge, at, beside| edge == Edge::Bottom && at.touches(edge) && beside == Beside::Pane)
    /// ```
    pub fn refuse_panes(mut self, refuse: impl Fn(Edge, WindowEdges, Beside) -> bool + 'static) -> Self {
        self.refuse_panes = Some(Rc::new(refuse));
        self
    }

    /// Refuse a tab dropped beside this pane, or along a window edge it touches, where
    /// `refuse` returns true, as [`refuse_panes`](Self::refuse_panes) does for panes: the
    /// refused arrows don't show while a tab is dragged. Whether a tab may join the pane's
    /// own tabs is up to the tabs.
    ///
    /// ```ignore
    /// // Nothing above it, tab or pane
    /// Pane::new().refuse_panes(|edge, _, _| edge == Edge::Top).refuse_tabs(|edge, _, _| edge == Edge::Top)
    /// ```
    pub fn refuse_tabs(mut self, refuse: impl Fn(Edge, WindowEdges, Beside) -> bool + 'static) -> Self {
        self.refuse_tabs = Some(Rc::new(refuse));
        self
    }

    /// Whether the pane can be moved by dragging its name bar. True by default; when
    /// false the bar stays, and tabs can still be dropped on it, dragged out of the pane,
    /// or put beside it.
    pub fn movable(mut self, movable: impl IntoFlag) -> Self {
        self.movable = Some(movable.into_flag());
        self
    }

    fn is_movable(&self) -> bool {
        self.movable.as_ref().map_or(true, |movable| movable())
    }

    /// Whether a tab dropped into the pane while it holds nothing gives it [`Tabs`] to
    /// hold it. True by default; when false the pane stays empty, though tabs and panes can
    /// still go beside it. A pane given tabs or a component decides nothing here: its
    /// tabs say what they take.
    pub fn allow_tabs(mut self, allow: impl IntoFlag) -> Self {
        self.allow_tabs = Some(allow.into_flag());
        self
    }

    /// What the pane does with files dragged in from outside the window onto it, in place
    /// of what the window does ([`filedrop::window_file_drop`]). While files are over it,
    /// it's shaded, showing the [`FileDrop`]'s hint if it takes them, or its refusal (in
    /// red) if not. Without one, files dragged over it are the window's.
    ///
    /// ```ignore
    /// Pane::new().file_drop(FileDrop::new(open).accepts(|dragged| dragged.all(|mime| mime == "text/plain")))
    /// ```
    pub fn file_drop(mut self, drop: FileDrop) -> Self {
        self.file_drop = Some(drop);
        self
    }

    /// A toolbar along the pane's `edge` side, showing `view`: buttons and the like, in a
    /// strip that's part of the pane's frame, so it doesn't scroll with what the pane
    /// shows. One on top goes below the name bar, if there is one, and above the tab strip,
    /// if there is one; one on the left or right runs down beside the tabs and what they
    /// show, between those on top and bottom. One per side: another for the same side
    /// replaces it. Within it, `toolbar-gap` pushes what follows to the far end and
    /// `toolbar-divider` draws a line between groups (`dock.css`); on the left and right
    /// its items stack, their text running down.
    ///
    /// ```ignore
    /// Pane::new().toolbar(Edge::Top, || view! {
    ///     button(on:click=|_| run()) { "Run" }
    ///     span(class="toolbar-divider")
    ///     button(on:click=|_| stop()) { "Stop" }
    ///     span(class="toolbar-gap")
    ///     button(on:click=|_| help()) { "Help" }
    /// })
    /// ```
    pub fn toolbar(mut self, edge: Edge, view: impl Fn() -> View + 'static) -> Self {
        self.toolbars.retain(|&(side, _)| side != edge);
        self.toolbars.push((edge, Rc::new(view)));
        self
    }

    /// Called with where the pointer is, in the window, when the pane is right-clicked (or
    /// its context menu asked for otherwise), in place of the browser's own menu: say to
    /// open a context menu there (the `menu` crate's `ContextMenu`).
    pub fn on_context_menu(mut self, open: impl Fn(f64, f64) + 'static) -> Self {
        self.on_context_menu = Some(Rc::new(open));
        self
    }

    /// The pane's toolbar along `edge`, if it has one, drawn.
    fn toolbar_at(&self, edge: Edge) -> View {
        match self.toolbars.iter().find(|&&(side, _)| side == edge) {
            Some((_, view)) => {
                let class = format!("toolbar {}", Zone::from_edge(edge).as_str());
                let view = view();
                view! { div(class=class) { (view) } }
            }
            None => View::new(),
        }
    }

    /// Whether the pane, holding nothing, can be given tabs.
    fn takes_tabs(&self) -> bool {
        self.component.is_none() && self.allow_tabs.as_ref().map_or(true, |allow| allow())
    }

    /// Whether this pane, touching the window edges `at`, refuses a moved pane at `edge`
    /// of itself or of the window (`beside`).
    fn refuses_pane(&self, edge: Edge, at: WindowEdges, beside: Beside) -> bool {
        self.refuse_panes.as_ref().is_some_and(|refuse| refuse(edge, at, beside))
    }

    /// Whether this pane, touching the window edges `at`, refuses a tab put at `edge` of
    /// itself or of the window (`beside`).
    fn refuses_tab(&self, edge: Edge, at: WindowEdges, beside: Beside) -> bool {
        self.refuse_tabs.as_ref().is_some_and(|refuse| refuse(edge, at, beside))
    }

    /// The pane's one component. Without one, the pane shows its name in the middle
    /// (or "Untitled" if it has none), and a tab dropped into it gets [`Tabs`] to hold
    /// it. A pane with a component takes no tabs, though they can go beside it.
    pub fn component(mut self, component: Component) -> Self {
        self.component = Some(component);
        self
    }

    /// What the name bar shows, if anything, for a pane holding `tabs` (if any).
    fn bar_name<T: Tab>(&self, tabs: Option<&Tabs<T>>) -> Option<&'static str> {
        let (component_name, filled, component_hides) = match (tabs, &self.component) {
            (Some(tabs), _) => (
                Some(tabs.shown_name()),
                !tabs.tabs.is_empty(),
                tabs.hide_pane_name.as_ref().is_some_and(|hide| hide(&tabs.tabs)),
            ),
            (None, Some(component)) => {
                (Some(component.name), true, component.hide_pane_name.as_ref().is_some_and(|hide| hide()))
            }
            (None, None) => (None, false, false),
        };
        if component_hides || (filled && self.hide_name_when_filled.as_ref().is_some_and(|hide| hide())) {
            return None;
        }
        match component_name {
            Some(name) if self.show_component_name => Some(name),
            _ => self.name,
        }
    }
}

#[derive(Clone)]
enum DockNode<T> {
    Leaf {
        id: u32,
        pane: Pane,
        /// The pane's component when it holds tabs (it then has no other).
        tabs: Option<Tabs<T>>,
    },
    Split {
        dir: SplitDir,
        /// Each child paired with its flex-grow weight, so the two panes either side of a
        /// resize handle can be adjusted without disturbing their other siblings.
        children: Vec<(f64, DockNode<T>)>,
    },
}

/// What's being dragged: a tab, or a pane by its name bar, with its lone tab if that can
/// join other tabs in place of the pane ([`Tabs::lone_tab_docks`]).
#[derive(Clone, Copy)]
enum Dragged<T> {
    Tab(T),
    Pane { leaf: u32, name: &'static str, tab: Option<T> },
}

/// Snapshot taken when a resize handle is grabbed, so the drag can compute new weights purely
/// from how far the pointer has moved, without re-measuring the DOM every frame.
#[derive(Clone, Copy)]
struct ResizeState {
    start_client: f64,
    size_a: f64,
    size_b: f64,
    weight_a: f64,
    weight_b: f64,
}

/// Minimum on-screen size (px) a pane is allowed to shrink to via a resize handle.
const MIN_PANE_SIZE: f64 = 80.0;

/// A starting layout for a [`DockLayout`]: panes ([`DockTree::pane`]) and panes of
/// tabs ([`DockTree::tabs`]) in rows and columns of weighted, resizable splits.
#[derive(Clone)]
pub struct DockTree<T>(DockNode<T>);

impl<T: Tab> DockTree<T> {
    /// A pane holding its [`Pane::component`], or nothing.
    pub fn pane(pane: Pane) -> Self {
        // Ids are assigned by `DockLayout::new`.
        Self(DockNode::Leaf { id: 0, pane, tabs: None })
    }

    /// A pane whose one component is `tabs`, in place of any [`Pane::component`].
    pub fn tabs(mut pane: Pane, tabs: Tabs<T>) -> Self {
        pane.component = None;
        Self(DockNode::Leaf { id: 0, pane, tabs: Some(tabs) })
    }

    /// Side-by-side children, each paired with its share (flex-grow weight) of the width.
    pub fn row(children: impl IntoIterator<Item = (f64, DockTree<T>)>) -> Self {
        Self::split(SplitDir::Row, children)
    }

    /// Stacked children, each paired with its share (flex-grow weight) of the height.
    pub fn column(children: impl IntoIterator<Item = (f64, DockTree<T>)>) -> Self {
        Self::split(SplitDir::Column, children)
    }

    fn split(dir: SplitDir, children: impl IntoIterator<Item = (f64, DockTree<T>)>) -> Self {
        Self(DockNode::Split {
            dir,
            children: children.into_iter().map(|(w, c)| (w, c.0)).collect(),
        })
    }
}

/// A dock's live layout. It is `Copy`, so it can be shared (for instance as context)
/// with things outside the [`Dock`], such as a menu that resets it.
pub struct DockLayout<T: 'static> {
    /// `None` once every pane has closed.
    tree: Signal<Option<DockNode<T>>>,
    initial: Signal<DockNode<T>>,
    next_id: Signal<u32>,
}

impl<T> Clone for DockLayout<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for DockLayout<T> {}

impl<T: Tab> DockLayout<T> {
    pub fn new(initial: DockTree<T>) -> Self {
        let mut root = initial.0;
        let mut next_id = 0;
        assign_ids(&mut root, &mut next_id);
        Self {
            tree: create_signal(Some(root.clone())),
            initial: create_signal(root),
            next_id: create_signal(next_id),
        }
    }

    /// Puts every tab and pane back where it started, reopening any that were closed.
    pub fn reset(&self) {
        self.tree.set(Some(self.initial.get_clone()));
    }

    /// Brings `tab` to the front: the showing tab of its pane if it's open, otherwise
    /// reopened as a new tab in the first (top-left) pane showing that can hold it
    /// (one with [`Tabs`], or one holding nothing), or in a new pane if none can.
    pub fn show(&self, tab: T) {
        let next_id = self.next_id;
        self.tree.update(|root| {
            show_tab(root, tab, || {
                let id = next_id.get();
                next_id.set(id + 1);
                id
            })
        });
    }

    /// Adds `tab` to the tabs of the pane with this [`Pane::id`], showing it, whatever
    /// their docking rules say, or gives the pane tabs to hold it if it holds nothing. If
    /// the tab is already open it's just shown, where it is. Does nothing if there's no
    /// such pane, or it holds a component.
    pub fn add_tab(&self, id: &str, tab: T) {
        if self.tree.with_untracked(|root| root.as_ref().is_some_and(|node| contains_tab(node, tab))) {
            self.show(tab);
            return;
        }
        let mut added = false;
        self.tree.update(|root| {
            if let Some(node) = root {
                added = add_to_named_pane(node, id, tab);
            }
        });
        let joined = self.tree.with_untracked(|root| {
            let leaf = root.as_ref().and_then(|node| holding(node, tab)).map(|(leaf, _)| leaf)?;
            joined_callback_at(root, leaf)
        });
        if let Some(joined) = joined.filter(|_| added) {
            joined(tab);
        }
    }

    /// Opens each of `tabs` in a pane of its own, together beside the pane with this
    /// [`Pane::id`] on its `edge` side (stacked across that side, if there are several),
    /// or along that side of the window if there's no such pane showing. Each new pane
    /// is made with existing settings, as for a tab dragged onto an edge: it takes its
    /// name from its tab, has no tab strip for it, and closes once empty. Tabs already
    /// open are just shown, where they are.
    pub fn open_panes(&self, beside: &str, edge: Edge, tabs: impl IntoIterator<Item = T>) {
        let (open, new): (Vec<T>, Vec<T>) = tabs.into_iter().partition(|&tab| {
            self.tree.with_untracked(|root| root.as_ref().is_some_and(|node| contains_tab(node, tab)))
        });
        open.into_iter().for_each(|tab| self.show(tab));
        let next_id = self.next_id;
        let Some(new) = panes_for_tabs(&new, edge, || {
            let id = next_id.get_untracked();
            next_id.set(id + 1);
            id
        }) else {
            return;
        };
        let target = self.tree.with_untracked(|root| root.as_ref().and_then(|node| shown_leaf_with_id(node, beside)));
        let zone = Zone::from_edge(edge);
        self.tree.update(|root| {
            *root = Some(match (root.take(), target) {
                (Some(node), Some(target)) => insert_beside(&node, target, zone, new),
                (Some(node), None) => insert_at_window(&node, zone, new),
                (None, _) => new,
            });
        });
    }

    /// Closes `tab`, if it's open.
    pub fn close(&self, tab: T) {
        close_tab(self.tree, tab);
    }

    /// Closes `tab` if it's open, otherwise reopens it as [`show`](Self::show) does.
    pub fn toggle(&self, tab: T) {
        if self.tree.with_untracked(|root| root.as_ref().is_some_and(|node| contains_tab(node, tab))) {
            self.close(tab);
        } else {
            self.show(tab);
        }
    }

    /// Whether `tab` is open (in any pane, showing or not). Reading it inside a
    /// reactive closure tracks the layout, so the closure reruns when it changes.
    pub fn is_open(&self, tab: T) -> bool {
        self.tree.with(|root| root.as_ref().is_some_and(|node| contains_tab(node, tab)))
    }

    /// Shows the pane with this [`Pane::id`], if it's hidden.
    pub fn show_pane(&self, id: &str) {
        self.tree.update(|root| set_pane_hidden(root, id, false));
    }

    /// Hides the pane with this [`Pane::id`]: it keeps its place and tabs, and its
    /// neighbours take its space until it's shown again.
    pub fn hide_pane(&self, id: &str) {
        self.tree.update(|root| set_pane_hidden(root, id, true));
    }

    /// Hides the pane with this id if it's showing, otherwise shows it.
    pub fn toggle_pane(&self, id: &str) {
        if self.is_pane_shown_untracked(id) {
            self.hide_pane(id);
        } else {
            self.show_pane(id);
        }
    }

    /// Whether the pane with this id is in the layout and not hidden. Tracks the
    /// layout, like [`is_open`](Self::is_open).
    pub fn is_pane_shown(&self, id: &str) -> bool {
        self.tree.with(|root| root.as_ref().and_then(|node| find_pane(node, id)).is_some_and(|pane| !pane.hidden))
    }

    fn is_pane_shown_untracked(&self, id: &str) -> bool {
        self.tree
            .with_untracked(|root| root.as_ref().and_then(|node| find_pane(node, id)).is_some_and(|pane| !pane.hidden))
    }

    /// Whether the layout is still as it started (or as [`reset`](Self::reset) left it):
    /// the same panes, tabs, showing tabs and sizes. Tracks the layout, like
    /// [`is_open`](Self::is_open).
    pub fn is_initial(&self) -> bool {
        self.initial
            .with(|initial| self.tree.with(|root| root.as_ref().is_some_and(|node| same_layout(node, initial))))
    }
}

fn assign_ids<T>(node: &mut DockNode<T>, next_id: &mut u32) {
    match node {
        DockNode::Leaf { id, .. } => {
            *id = *next_id;
            *next_id += 1;
        }
        DockNode::Split { children, .. } => {
            for (_, child) in children.iter_mut() {
                assign_ids(child, next_id);
            }
        }
    }
}

struct DockCtx<T: 'static> {
    tree: Signal<Option<DockNode<T>>>,
    dragging: Signal<Option<Dragged<T>>>,
    drag_start: Signal<Option<(T, u32, f64, f64)>>,
    /// A pane's name bar pressed: the pane, its name, and where the pointer went down.
    pane_drag_start: Signal<Option<(u32, &'static str, f64, f64)>>,
    drag_pos: Signal<(f64, f64)>,
    hover: Signal<Option<(u32, Zone)>>,
    /// The pane whose tabs refuse the dragged tab, saying so ([`Tabs::refusal`]), while
    /// it's over that pane's middle.
    refused: Signal<Option<u32>>,
    /// The pane files from outside the window are dragged over, if it handles them
    /// ([`Pane::file_drop`]), and whether it takes them.
    file_over: Signal<Option<(u32, bool)>>,
    next_id: Signal<u32>,
}

impl<T> Clone for DockCtx<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for DockCtx<T> {}

#[component(inline_props)]
pub fn Dock<T: Tab>(layout: DockLayout<T>) -> View {
    let ctx = DockCtx {
        tree: layout.tree,
        dragging: create_signal(None),
        drag_start: create_signal(None),
        pane_drag_start: create_signal(None),
        drag_pos: create_signal((0.0, 0.0)),
        hover: create_signal(None),
        refused: create_signal(None),
        file_over: create_signal(None),
        // Ids only need to be unique within the current tree; the counter never
        // restarts, so ids handed out before a reset can't clash with the initial ones.
        next_id: layout.next_id,
    };

    let ctx_tree = ctx.clone();
    let ctx_window = ctx.clone();
    let ctx_ghost = ctx.clone();
    // Files dragged anywhere a pane doesn't handle them, or out of the window, or dropped,
    // are over no pane: panes handling them stop their events getting here.
    let file_over = ctx.file_over;
    let files_gone = move |_| file_over.set(None);
    let files_left = move |e: web_sys::DragEvent| {
        if e.related_target().is_none() {
            file_over.set(None);
        }
    };

    view! {
        div(class="dock", on:dragover=files_gone, on:drop=files_gone, on:dragleave=files_left) {
            div(class="dock-body") {
                (match ctx_tree.tree.get_clone() {
                    Some(root) if is_visible(&root) => render_tree(&root, Vec::new(), ctx_tree.clone()),
                    _ => view! { div(class="dock-empty") { "No panes showing" } },
                })
                (match ctx_window.dragging.get() {
                    Some(dragged) => window_zones(dragged, ctx_window),
                    None => View::new(),
                })
            }
            (if let Some(payload) = ctx_ghost.dragging.get() {
                let (x, y) = ctx_ghost.drag_pos.get();
                view! {
                    div(class="drag-ghost", style=format!("left: {}px; top: {}px;", x + 14.0, y + 10.0)) {
                        (match payload {
                            Dragged::Tab(tab) => tab.title(),
                            Dragged::Pane { name, .. } => name,
                        })
                    }
                }
            } else {
                View::new()
            })
        }
    }
}

fn render_tree<T: Tab>(node: &DockNode<T>, path: Vec<usize>, ctx: DockCtx<T>) -> View {
    match node {
        DockNode::Split { dir, children } => render_split(*dir, children, path, ctx),
        DockNode::Leaf { id, pane, tabs } => render_leaf(*id, pane.clone(), tabs.clone(), ctx),
    }
}

/// Whether a node has anything to draw: a pane that isn't hidden, or a split with one.
fn is_visible<T>(node: &DockNode<T>) -> bool {
    match node {
        DockNode::Leaf { pane, .. } => !pane.hidden,
        DockNode::Split { children, .. } => children.iter().any(|(_, child)| is_visible(child)),
    }
}

/// The leaf holding the pane with this [`Pane::id`], if it's showing.
fn shown_leaf_with_id<T>(node: &DockNode<T>, pane_id: &str) -> Option<u32> {
    match node {
        DockNode::Leaf { id, pane, .. } => (pane.id == Some(pane_id) && !pane.hidden).then_some(*id),
        DockNode::Split { children, .. } => children.iter().find_map(|(_, child)| shown_leaf_with_id(child, pane_id)),
    }
}

/// A pane of its own for each of `tabs` ([`pane_for_tab`]), with ids from `new_id`: the
/// one, or several stacked across the side `edge` names, sharing it equally.
fn panes_for_tabs<T: Tab>(tabs: &[T], edge: Edge, mut new_id: impl FnMut() -> u32) -> Option<DockNode<T>> {
    let mut panes = tabs.iter().map(|&tab| pane_for_tab(new_id(), tab, None)).collect::<Vec<_>>();
    match panes.len() {
        0 => None,
        1 => panes.pop(),
        _ => Some(DockNode::Split {
            dir: match edge {
                Edge::Left | Edge::Right => SplitDir::Column,
                Edge::Top | Edge::Bottom => SplitDir::Row,
            },
            children: panes.into_iter().map(|pane| (1.0, pane)).collect(),
        }),
    }
}

fn find_pane<'a, T>(node: &'a DockNode<T>, id: &str) -> Option<&'a Pane> {
    match node {
        DockNode::Leaf { pane, .. } => (pane.id == Some(id)).then_some(pane),
        DockNode::Split { children, .. } => children.iter().find_map(|(_, child)| find_pane(child, id)),
    }
}

/// Adds `tab` to the pane with the id `id`, as [`DockLayout::add_tab`] does. False if
/// there's no such pane, or it can't hold tabs.
fn add_to_named_pane<T: Tab>(node: &mut DockNode<T>, id: &str, tab: T) -> bool {
    match node {
        DockNode::Leaf { pane, tabs, .. } if pane.id == Some(id) => match tabs {
            Some(tabs) => {
                tabs.push(tab);
                true
            }
            None if pane.component.is_none() => {
                *tabs = Some(Tabs::new([tab]));
                true
            }
            None => false,
        },
        DockNode::Leaf { .. } => false,
        DockNode::Split { children, .. } => children.iter_mut().any(|(_, child)| add_to_named_pane(child, id, tab)),
    }
}

fn set_pane_hidden<T>(root: &mut Option<DockNode<T>>, id: &str, hidden: bool) {
    fn walk<T>(node: &mut DockNode<T>, id: &str, hidden: bool) {
        match node {
            DockNode::Leaf { pane, .. } if pane.id == Some(id) => pane.hidden = hidden,
            DockNode::Leaf { .. } => {}
            DockNode::Split { children, .. } => children.iter_mut().for_each(|(_, child)| walk(child, id, hidden)),
        }
    }
    if let Some(node) = root {
        walk(node, id, hidden);
    }
}

fn render_split<T: Tab>(dir: SplitDir, children: &[(f64, DockNode<T>)], path: Vec<usize>, ctx: DockCtx<T>) -> View {
    let class = match dir {
        SplitDir::Row => "split split-row",
        SplitDir::Column => "split split-column",
    };

    // Hidden panes (and splits holding only hidden panes) aren't drawn; a resize
    // handle goes between each pair of children that are, sizing those two.
    let shown: Vec<usize> = (0..children.len()).filter(|&i| is_visible(&children[i].1)).collect();
    let mut items: Vec<View> = Vec::with_capacity(shown.len() * 2);
    for (n, &i) in shown.iter().enumerate() {
        let (weight, child) = &children[i];
        let weight = *weight;
        let mut child_path = path.clone();
        child_path.push(i);
        let rendered_child = render_tree(child, child_path, ctx.clone());
        items.push(view! {
            div(class="split-item", style=format!("flex: {weight} 1 0%;"), data-weight=weight.to_string()) {
                (rendered_child)
            }
        });
        if let Some(&next) = shown.get(n + 1) {
            items.push(resize_handle(dir, path.clone(), (i, next), ctx.clone()));
        }
    }

    view! {
        div(class=class) { (items) }
    }
}

/// A handle between two children of a split, `pair` being their indices.
fn resize_handle<T: Tab>(dir: SplitDir, split_path: Vec<usize>, pair: (usize, usize), ctx: DockCtx<T>) -> View {
    let class = match dir {
        SplitDir::Row => "resize-handle resize-handle-row",
        SplitDir::Column => "resize-handle resize-handle-column",
    };
    let resize_state: Signal<Option<ResizeState>> = create_signal(None);

    view! {
        div(
            class=class,
            on:pointerdown=move |e: PointerEvent| {
                let Some(target) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
                    return;
                };
                let _ = target.set_pointer_capture(e.pointer_id());
                if let Some(state) = measure_resize_state(&target, dir, e.client_x() as f64, e.client_y() as f64) {
                    resize_state.set(Some(state));
                }
            },
            on:pointermove=move |e: PointerEvent| {
                let Some(state) = resize_state.get() else { return; };
                let Some(target) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
                    return;
                };
                // Live feedback is a direct DOM write, not a tree update: updating the
                // reactive tree on every pointermove would tear down and recreate this very
                // handle (and its drag state) mid-gesture, killing the drag after one step.
                preview_resize(&target, dir, state, e.client_x() as f64, e.client_y() as f64);
            },
            on:pointerup=move |e: PointerEvent| {
                let Some(state) = resize_state.get() else { return; };
                resize_state.set(None);
                commit_resize(&ctx, &split_path, pair, dir, state, e.client_x() as f64, e.client_y() as f64);
            },
        ) {}
    }
}

fn measure_resize_state(handle: &web_sys::Element, dir: SplitDir, client_x: f64, client_y: f64) -> Option<ResizeState> {
    let prev = handle.previous_element_sibling()?;
    let next = handle.next_element_sibling()?;
    let prev_rect = prev.get_bounding_client_rect();
    let next_rect = next.get_bounding_client_rect();
    let (size_a, size_b, start_client) = match dir {
        SplitDir::Row => (prev_rect.width(), next_rect.width(), client_x),
        SplitDir::Column => (prev_rect.height(), next_rect.height(), client_y),
    };
    let weight_a: f64 = prev.get_attribute("data-weight")?.parse().ok()?;
    let weight_b: f64 = next.get_attribute("data-weight")?.parse().ok()?;
    Some(ResizeState {
        start_client,
        size_a,
        size_b,
        weight_a,
        weight_b,
    })
}

/// Computes the (weight_a, weight_b) pair that keeps weight_a + weight_b constant -- so only
/// the two panes either side of the handle change size, leaving every other sibling untouched.
fn compute_new_weights(dir: SplitDir, state: ResizeState, client_x: f64, client_y: f64) -> (f64, f64) {
    let current = match dir {
        SplitDir::Row => client_x,
        SplitDir::Column => client_y,
    };
    // Neither pane shrinks below MIN_PANE_SIZE, or at all if it's smaller already, as two
    // panes together narrower than twice that are. Bounds the wrong way round would panic,
    // and a panic stops the whole app.
    let low = (MIN_PANE_SIZE - state.size_a).min(0.0);
    let high = (state.size_b - MIN_PANE_SIZE).max(0.0);
    let delta = (current - state.start_client).clamp(low, high);
    let new_size_a = state.size_a + delta;
    let new_size_b = state.size_b - delta;
    let scale = (state.size_a + state.size_b) / (state.weight_a + state.weight_b);
    if scale <= 0.0 {
        return (state.weight_a, state.weight_b);
    }
    ((new_size_a / scale).max(0.01), (new_size_b / scale).max(0.01))
}

fn preview_resize(handle: &web_sys::Element, dir: SplitDir, state: ResizeState, client_x: f64, client_y: f64) {
    let (weight_a, weight_b) = compute_new_weights(dir, state, client_x, client_y);
    if let Some(prev) = handle.previous_element_sibling() {
        let _ = prev.set_attribute("style", &format!("flex: {weight_a} 1 0%;"));
    }
    if let Some(next) = handle.next_element_sibling() {
        let _ = next.set_attribute("style", &format!("flex: {weight_b} 1 0%;"));
    }
}

fn commit_resize<T: Tab>(
    ctx: &DockCtx<T>,
    split_path: &[usize],
    pair: (usize, usize),
    dir: SplitDir,
    state: ResizeState,
    client_x: f64,
    client_y: f64,
) {
    let (weight_a, weight_b) = compute_new_weights(dir, state, client_x, client_y);
    ctx.tree.update(|root| {
        if let Some(children) = root.as_mut().and_then(|root| split_children_at(root, split_path)) {
            if let Some(child) = children.get_mut(pair.0) {
                child.0 = weight_a;
            }
            if let Some(child) = children.get_mut(pair.1) {
                child.0 = weight_b;
            }
        }
    });
}

fn split_children_at<'a, T>(node: &'a mut DockNode<T>, path: &[usize]) -> Option<&'a mut Vec<(f64, DockNode<T>)>> {
    match path {
        [] => match node {
            DockNode::Split { children, .. } => Some(children),
            DockNode::Leaf { .. } => None,
        },
        [first, rest @ ..] => match node {
            DockNode::Split { children, .. } => {
                let (_, child) = children.get_mut(*first)?;
                split_children_at(child, rest)
            }
            DockNode::Leaf { .. } => None,
        },
    }
}

/// One tab in a pane's tab strip: the tab's [`Tab::label`] and a × to close it.
/// Dragging it moves the tab; clicking it makes it the showing tab.
#[component(inline_props)]
fn TabButton<T: Tab>(tab: T, leaf: u32, active: bool, ctx: DockCtx<T>) -> View {
    view! {
        div(
            class=format!("tab{}{}", if active { " active" } else { "" }, if tab.movable() { "" } else { " fixed" }),
            on:pointerdown=move |e: PointerEvent| press_tab(&ctx, tab, leaf, &e),
            on:pointermove=move |e: PointerEvent| drag_tab(&ctx, &e),
            on:pointerup=move |_: PointerEvent| release_tab(&ctx),
        ) {
            span(class="tab-title") { (tab.label()) }
            span(
                class="tab-close",
                title="Close",
                // Keep the tab from treating this as the start of a drag or a
                // click to activate it.
                on:pointerdown=|e: PointerEvent| e.stop_propagation(),
                on:click=move |_| close_tab(ctx.tree, tab),
            ) { "\u{d7}" }
        }
    }
}

/// A tab, or a name bar dragging one, pressed: a click or the start of a drag.
fn press_tab<T: Tab>(ctx: &DockCtx<T>, tab: T, leaf: u32, e: &PointerEvent) {
    if let Some(target) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
        let _ = target.set_pointer_capture(e.pointer_id());
    }
    let pos = (e.client_x() as f64, e.client_y() as f64);
    ctx.drag_start.set(Some((tab, leaf, pos.0, pos.1)));
    ctx.drag_pos.set(pos);
}

/// The pointer moved while a tab is pressed: past a few pixels it's a drag, showing
/// where the tab may go and what it's over.
fn drag_tab<T: Tab>(ctx: &DockCtx<T>, e: &PointerEvent) {
    let Some((tab, _, sx, sy)) = ctx.drag_start.get() else { return };
    let (cx, cy) = (e.client_x() as f64, e.client_y() as f64);
    ctx.drag_pos.set((cx, cy));
    if ctx.dragging.get().is_none() {
        if !tab.movable() {
            return;
        }
        if (cx - sx).abs() > DRAG_THRESHOLD || (cy - sy).abs() > DRAG_THRESHOLD {
            ctx.dragging.set(Some(Dragged::Tab(tab)));
        } else {
            return;
        }
    }
    // Joining a pane as a tab follows its docking rules; going beside it, as a pane of its
    // own, follows the rules of the tabs it's leaving and the pane beside.
    let target = hit_test(cx, cy).filter(|&(leaf_id, zone)| {
        tab_may_go(ctx, tab, leaf_id, zone) && (zone != Zone::Center || tab_may_join(ctx, tab, leaf_id))
    });
    ctx.hover.set(target);
    show_refusal(ctx, target, cx, cy);
}

/// Over the middle of a pane whose tabs won't take the dragged tab and say so (with no
/// drop `target`), shows that, with a "no" pointer; elsewhere, stops showing it.
fn show_refusal<T: Tab>(ctx: &DockCtx<T>, target: Option<(u32, Zone)>, cx: f64, cy: f64) {
    let refused = if target.is_none() { refused_at(cx, cy) } else { None };
    if refused != ctx.refused.get_untracked() {
        match refused {
            Some(_) => set_cursor(Cursor::NotAllowed),
            None => clear_cursor(),
        }
        ctx.refused.set(refused);
    }
}

/// Stops showing a refusal, the drag over.
fn stop_refusal<T: Tab>(ctx: &DockCtx<T>) {
    if ctx.refused.get_untracked().is_some() {
        clear_cursor();
        ctx.refused.set(None);
    }
}

/// A pressed tab let go: dropped where it's over, or, if it didn't move, shown.
fn release_tab<T: Tab>(ctx: &DockCtx<T>) {
    stop_refusal(ctx);
    let was_dragging = ctx.dragging.get();
    let start = ctx.drag_start.get();
    ctx.drag_start.set(None);
    ctx.dragging.set(None);
    let hover_target = ctx.hover.get();
    ctx.hover.set(None);
    match (was_dragging, hover_target) {
        (Some(Dragged::Tab(tab)), Some((leaf_id, zone))) => handle_drop(ctx, tab, leaf_id, zone),
        (None, _) => {
            if let Some((tab, leaf_id, _, _)) = start {
                set_active(ctx, leaf_id, tab);
            }
        }
        _ => {}
    }
}

/// A pane's name bar, above its tabs. Dragging it moves the pane onto another pane's
/// edge, beside it, if the pane is `movable`; panes never go into one another, except
/// that a pane with a lone `tab` that can dock ([`Tabs::lone_tab_docks`]) can go into
/// tabs that take that tab, as the tab, the pane closing behind it. Dropping a tab on it
/// docks the tab here, as dropping on the tab strip does.
#[component(inline_props)]
fn NameBar<T: Tab>(
    name: &'static str,
    tooltip: &'static str,
    leaf: u32,
    movable: bool,
    tab: Option<T>,
    ctx: DockCtx<T>,
) -> View {
    let end_drag = move || {
        ctx.pane_drag_start.set(None);
        ctx.dragging.set(None);
        ctx.hover.set(None);
        stop_refusal(&ctx);
    };
    view! {
        div(
            class=if movable { "pane-name" } else { "pane-name fixed" },
            title=tooltip,
            data-drop-leaf=leaf.to_string(),
            data-drop-zone="center",
            on:pointerdown=move |e: PointerEvent| {
                if !movable {
                    return;
                }
                if let Some(target) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                    let _ = target.set_pointer_capture(e.pointer_id());
                }
                let pos = (e.client_x() as f64, e.client_y() as f64);
                ctx.pane_drag_start.set(Some((leaf, name, pos.0, pos.1)));
                ctx.drag_pos.set(pos);
            },
            on:pointermove=move |e: PointerEvent| {
                let Some((leaf, name, sx, sy)) = ctx.pane_drag_start.get() else { return; };
                let (cx, cy) = (e.client_x() as f64, e.client_y() as f64);
                ctx.drag_pos.set((cx, cy));
                if ctx.dragging.get().is_none() {
                    if (cx - sx).abs() > DRAG_THRESHOLD || (cy - sy).abs() > DRAG_THRESHOLD {
                        ctx.dragging.set(Some(Dragged::Pane { leaf, name, tab }));
                    } else {
                        return;
                    }
                }
                // Beside another pane by the pane rules, or, with a lone tab that docks, into
                // tabs that take it.
                let target = hit_test(cx, cy).filter(|&(target, zone)| match (zone, tab) {
                    (Zone::Center, Some(tab)) => lone_tab_may_join(&ctx, tab, leaf, target),
                    _ => pane_drop_allowed(&ctx, leaf, target, zone),
                });
                ctx.hover.set(target);
                show_refusal(&ctx, target, cx, cy);
            },
            on:pointerup=move |_: PointerEvent| {
                let dragged = ctx.dragging.get();
                let target = ctx.hover.get();
                end_drag();
                match (dragged, target) {
                    (Some(Dragged::Pane { tab: Some(tab), .. }), Some((target, Zone::Center))) => {
                        move_tab(&ctx, tab, target, Zone::Center);
                    }
                    (Some(Dragged::Pane { leaf, .. }), Some((target, zone))) => move_pane(&ctx, leaf, target, zone),
                    _ => {}
                }
            },
            on:pointercancel=move |_: PointerEvent| end_drag(),
        ) { (name) }
    }
}

fn render_leaf<T: Tab>(id: u32, pane: Pane, tabs: Option<Tabs<T>>, ctx: DockCtx<T>) -> View {
    let ctx_tabs = ctx.clone();
    let ctx_zones = ctx.clone();
    let file_over = ctx.file_over;
    let over_drop = pane.file_drop.clone();
    let drop_drop = pane.file_drop.clone();
    let shown_drop = pane.file_drop.clone();
    // Files dragged over it are its own, if it handles them, not the window's.
    let files_over = move |e: web_sys::DragEvent| {
        if let Some(takes) = over_drop.as_ref().and_then(|drop| drop.over(&e)) {
            file_over.set(Some((id, takes)));
        }
    };
    let files_dropped = move |e: web_sys::DragEvent| {
        if let Some(drop) = &drop_drop {
            drop.drop(&e);
            file_over.set(None);
        }
    };
    let context_menu = pane.on_context_menu.clone();
    let open_context_menu = move |e: web_sys::MouseEvent| {
        if let Some(open) = &context_menu {
            e.prevent_default();
            open(e.client_x() as f64, e.client_y() as f64);
        }
    };
    let docking_tabs = tabs.clone();
    let docking_pane = pane.clone();
    let strip_tabs = tabs.clone();
    let content_pane = pane.clone();
    let content_tabs = tabs.clone();
    let active = tabs.as_ref().and_then(|tabs| tabs.active);
    let bar_name = pane.bar_name(tabs.as_ref());
    let bar_tooltip = pane.name_tooltip.unwrap_or("");
    // A lone tab the pane closes without can go into other tabs, in the pane's place.
    let bar_tab = tabs.as_ref().and_then(Tabs::lone_tab_docks);
    let bar_movable = pane.is_movable();
    let class = match &tabs {
        Some(tabs) if !tabs.class.is_empty() => format!("leaf {}", tabs.class),
        _ => "leaf".to_string(),
    };
    let [top_bar, left_bar, right_bar, bottom_bar] =
        [Edge::Top, Edge::Left, Edge::Right, Edge::Bottom].map(|edge| pane.toolbar_at(edge));

    view! {
        div(
            class=class,
            on:dragenter=files_over.clone(),
            on:dragover=files_over,
            on:drop=files_dropped,
            on:contextmenu=open_context_menu,
        ) {
            // An `Option` prop is set by its value, so a bar with no tab leaves it out.
            (match (bar_name, bar_tab) {
                (Some(name), Some(tab)) => view! {
                    NameBar(name=name, tooltip=bar_tooltip, leaf=id, movable=bar_movable, tab=tab, ctx=ctx)
                },
                (Some(name), None) => view! {
                    NameBar(name=name, tooltip=bar_tooltip, leaf=id, movable=bar_movable, ctx=ctx)
                },
                (None, _) => View::new(),
            })
            // Its toolbars (`Pane::toolbar`): on top below the name bar, above the tabs; on
            // the left and right beside the tabs and what they show; then at the bottom.
            (top_bar)
            div(class="leaf-middle") {
                (left_bar)
                div(class="leaf-main") {
                    // No tab strip without tabs, and `Tabs` can hide it while there's a single
                    // tab (`Tabs::hide_lone_tab`).
                    (match strip_tabs.clone() {
                        Some(tabs) if !(tabs.tabs.is_empty() || (tabs.tabs.len() == 1 && tabs.hides_lone_tab())) => view! {
                            // Dropping anywhere on the tab strip (including on top of another tab)
                            // always merges as a tab there -- splitting from it would be surprising.
                            div(class="tab-strip", data-drop-leaf=id.to_string(), data-drop-zone="center") {
                                (tabs.tabs.iter().copied().map(|tab| {
                                    view! { TabButton(tab=tab, leaf=id, active=Some(tab) == active, ctx=ctx_tabs) }
                                }).collect::<Vec<_>>())
                            }
                        },
                        _ => View::new(),
                    })
                    div(class="leaf-content", title=pane.tooltip.unwrap_or("")) {
                        // Files from outside the window over it, if it handles them: shaded, with
                        // its hint if it takes them, or its refusal if not.
                        (match (file_over.get(), &shown_drop) {
                            (Some((leaf, takes)), Some(drop)) if leaf == id => {
                                let (class, text) = match takes {
                                    true => ("file-drop", drop.hint_text()),
                                    false => ("file-drop refused", drop.refusal_text()),
                                };
                                view! { div(class=class) { (text.unwrap_or("")) } }
                            }
                            _ => View::new(),
                        })
                        (match (active, &content_tabs, &content_pane.component) {
                            (Some(tab), _, _) => tab.content(),
                            // Tabs with none in them show their description or name, if they're set to.
                            // Each with the empty pane's tooltip, if it has one.
                            (None, Some(tabs), _) if tabs.show_name_when_empty => {
                                let tip = content_pane.shown_empty_tooltip(Some(tabs));
                                let shown = match &tabs.empty_view {
                                    Some(view) => view(),
                                    None => tabs.description.unwrap_or(tabs.name).into(),
                                };
                                view! { div(class="pane-empty", title=tip) { (shown) } }
                            }
                            (None, Some(tabs), _) => {
                                let tip = content_pane.shown_empty_tooltip(Some(tabs));
                                view! { div(class="pane-empty", title=tip) }
                            }
                            (None, None, Some(component)) => (component.view)(),
                            // An empty pane.
                            (None, None, None) => {
                                let text = content_pane.name.unwrap_or("Untitled");
                                let tip = content_pane.shown_empty_tooltip::<T>(None);
                                view! { div(class="pane-empty", title=tip) { (text) } }
                            }
                        })
                        (match ctx_zones.dragging.get() {
                            Some(Dragged::Tab(tab)) => {
                                let center = can_dock(tab, &docking_pane, docking_tabs.as_ref());
                                let refused: Vec<Edge> = EDGE_ZONES
                                    .into_iter()
                                    .filter(|&zone| {
                                        !tab_may_go(&ctx_zones, tab, id, zone) || !tab_drop_allowed(&ctx_zones, id, zone)
                                    })
                                    .filter_map(Zone::edge)
                                    .collect();
                                // Tabs that won't take it may say so (`Tabs::refusal`).
                                let refusal = if center { None } else { docking_tabs.as_ref().and_then(|tabs| tabs.refusal) };
                                drop_zones(id, center, &refused, refusal, ctx_zones.clone())
                            }
                            // A pane goes beside another, never into it, nor beside itself.
                            // Into it too, as its lone tab, if that can dock and these tabs take it.
                            Some(Dragged::Pane { leaf, tab, .. }) if leaf != id => {
                                let refused: Vec<Edge> = EDGE_ZONES
                                    .into_iter()
                                    .filter(|&zone| !pane_drop_allowed(&ctx_zones, leaf, id, zone))
                                    .filter_map(Zone::edge)
                                    .collect();
                                let center = tab.is_some_and(|tab| lone_tab_may_join(&ctx_zones, tab, leaf, id));
                                let refusal = match tab {
                                    Some(_) if !center => docking_tabs.as_ref().and_then(|tabs| tabs.refusal),
                                    _ => None,
                                };
                                drop_zones(id, center, &refused, refusal, ctx_zones.clone())
                            }
                            _ => View::new(),
                        })
                    }
                }
                (right_bar)
            }
            (bottom_bar)
        }
    }
}

/// The drop targets over a pane while something is dragged: its edges (all but those
/// in `refused`), and its centre when a tab may join it as a tab (`center`), or else
/// the tabs' `refusal`, if they say why not, shown while the tab is over the middle.
fn drop_zones<T: Tab>(
    leaf_id: u32,
    center: bool,
    refused: &[Edge],
    refusal: Option<&'static str>,
    ctx: DockCtx<T>,
) -> View {
    if ctx.dragging.get().is_none() {
        return View::new();
    }
    let zones: Vec<View> = EDGE_ZONES
        .into_iter()
        .chain([Zone::Center])
        .filter(|zone| match zone.edge() {
            Some(edge) => !refused.contains(&edge),
            None => center,
        })
        .map(|zone| drop_zone(leaf_id, zone, ctx.hover))
        .collect();
    let refusal = match refusal {
        Some(text) => view! {
            div(
                class=if ctx.refused.get() == Some(leaf_id) { "drop-refused hover" } else { "drop-refused" },
                data-refused-leaf=leaf_id.to_string(),
            ) {
                (if ctx.refused.get() == Some(leaf_id) { text } else { "" })
            }
        },
        None => View::new(),
    };
    view! {
        div(class="drop-overlay") {
            (drop_preview(leaf_id, ctx.hover))
            (refusal)
            (zones)
        }
    }
}

/// While a drop target of `leaf_id` (a pane or the [`WINDOW`]) is hovered, the area the
/// dropped tab or pane would take, shaded.
fn drop_preview(leaf_id: u32, hover: Signal<Option<(u32, Zone)>>) -> View {
    view! {
        (match hover.get() {
            Some((id, zone)) if id == leaf_id => view! { div(class=format!("drop-preview {}", zone.as_str())) },
            _ => View::new(),
        })
    }
}

/// The drop targets along the window's edges while something is dragged: a tab or pane
/// may go along those no pane refuses (see [`Pane::refuse_tabs`], [`Pane::refuse_panes`]).
fn window_zones<T: Tab>(dragged: Dragged<T>, ctx: DockCtx<T>) -> View {
    let zones: Vec<View> = EDGE_ZONES
        .into_iter()
        .filter(|&zone| match dragged {
            Dragged::Tab(tab) => tab_may_go(&ctx, tab, WINDOW, zone) && tab_drop_allowed(&ctx, WINDOW, zone),
            Dragged::Pane { leaf, .. } => pane_drop_allowed(&ctx, leaf, WINDOW, zone),
        })
        .map(|zone| drop_zone(WINDOW, zone, ctx.hover))
        .collect();
    view! {
        div(class="window-drop") {
            (drop_preview(WINDOW, ctx.hover))
            (zones)
        }
    }
}

fn drop_zone(leaf_id: u32, zone: Zone, hover: Signal<Option<(u32, Zone)>>) -> View {
    let base_class = format!("drop-zone {}", zone.as_str());
    view! {
        div(
            class=if hover.get() == Some((leaf_id, zone)) { format!("{base_class} hover") } else { base_class.clone() },
            data-drop-leaf=leaf_id.to_string(),
            data-drop-zone=zone.as_str(),
        ) {
            (if !zone.icon().is_empty() {
                view! { div(class="drop-icon") { (zone.icon()) } }
            } else {
                View::new()
            })
        }
    }
}

/// The pane whose tabs' refusal ([`Tabs::refusal`]) is under the point, if any.
fn refused_at(client_x: f64, client_y: f64) -> Option<u32> {
    let mut node = document().element_from_point(client_x as f32, client_y as f32);
    while let Some(el) = node {
        if let Some(leaf) = el.get_attribute("data-refused-leaf") {
            return leaf.parse().ok();
        }
        node = el.parent_element();
    }
    None
}

fn hit_test(client_x: f64, client_y: f64) -> Option<(u32, Zone)> {
    let mut node = document().element_from_point(client_x as f32, client_y as f32);
    while let Some(el) = node {
        if let Some(zone_str) = el.get_attribute("data-drop-zone") {
            let leaf_id: u32 = el.get_attribute("data-drop-leaf")?.parse().ok()?;
            let zone = match zone_str.as_str() {
                "center" => Zone::Center,
                "left" => Zone::Left,
                "right" => Zone::Right,
                "top" => Zone::Top,
                "bottom" => Zone::Bottom,
                _ => return None,
            };
            return Some((leaf_id, zone));
        }
        node = el.parent_element();
    }
    None
}

fn set_active<T: Tab>(ctx: &DockCtx<T>, leaf_id: u32, tab: T) {
    ctx.tree.update(|root| {
        if let Some(root) = root {
            set_active_node(root, leaf_id, tab);
        }
    });
}

/// Whether `dragged` may join the given pane as a tab (see [`can_dock`]).
fn leaf_accepts<T: Tab>(node: &DockNode<T>, leaf_id: u32, dragged: T) -> bool {
    match node {
        DockNode::Leaf { id, pane, tabs } => *id != leaf_id || can_dock(dragged, pane, tabs.as_ref()),
        DockNode::Split { children, .. } => children.iter().all(|(_, child)| leaf_accepts(child, leaf_id, dragged)),
    }
}

/// Whether `dragged` may join a pane as a tab: its [`Tabs`] must accept it, or the
/// pane must hold nothing and allow tabs ([`Pane::allow_tabs`]), so it can be given them.
fn can_dock<T: Tab>(dragged: T, pane: &Pane, tabs: Option<&Tabs<T>>) -> bool {
    match tabs {
        Some(tabs) => tabs.accepts(dragged),
        None => pane.takes_tabs(),
    }
}

/// Adds `tab` to a pane's tabs, showing it, giving a pane that holds nothing tabs to
/// hold it. False if the pane holds a component instead, or doesn't allow tabs.
fn add_to_pane<T: Tab>(pane: &Pane, tabs: &mut Option<Tabs<T>>, tab: T) -> bool {
    match tabs {
        Some(tabs) => {
            tabs.push(tab);
            true
        }
        None if pane.takes_tabs() => {
            *tabs = Some(Tabs::dropped_into(tab));
            true
        }
        None => false,
    }
}

fn set_active_node<T: Tab>(node: &mut DockNode<T>, leaf_id: u32, tab: T) {
    match node {
        DockNode::Leaf { id, tabs: Some(tabs), .. } if *id == leaf_id => tabs.active = Some(tab),
        DockNode::Leaf { .. } => {}
        DockNode::Split { children, .. } => {
            for (_, child) in children.iter_mut() {
                set_active_node(child, leaf_id, tab);
            }
        }
    }
}

fn handle_drop<T: Tab>(ctx: &DockCtx<T>, tab: T, target_leaf: u32, zone: Zone) {
    // Dropping a pane's only tab back onto that pane would close the target before it could
    // be re-inserted into, silently losing the tab -- skip instead.
    let skip = ctx.tree.with(|root| {
        matches!(
            root.as_ref().and_then(|root| find_leaf(root, target_leaf)),
            Some(DockNode::Leaf { tabs: Some(tabs), .. })
                if tabs.tabs == [tab] && tabs.close_when_empty && !tabs.dropped_in
        )
    });
    if skip {
        return;
    }
    move_tab(ctx, tab, target_leaf, zone);
}

/// Whether a pane dragged by its name bar may be put at `zone` of the pane `leaf_id`,
/// or of the [`WINDOW`], in the tree `node` (the layout without the dragged pane). See
/// [`Pane::refuse_panes`]. Panes never go into one another.
fn takes_pane<T>(node: &DockNode<T>, leaf_id: u32, zone: Zone) -> bool {
    takes_beside(node, leaf_id, zone, Pane::refuses_pane)
}

/// Whether a tab may be put beside the pane `leaf_id`, or along an edge of the
/// [`WINDOW`], at `zone`, in the tree `node`. See [`Pane::refuse_tabs`]. Whether it may
/// join a pane's tabs (the centre) is [`can_dock`]'s to say.
fn takes_tab<T>(node: &DockNode<T>, leaf_id: u32, zone: Zone) -> bool {
    takes_beside(node, leaf_id, zone, Pane::refuses_tab)
}

/// Whether something may go at the edge `zone` of the pane `leaf_id`, or of the
/// [`WINDOW`], where `refuses` says which panes refuse it on which sides.
fn takes_beside<T>(
    node: &DockNode<T>,
    leaf_id: u32,
    zone: Zone,
    refuses: fn(&Pane, Edge, WindowEdges, Beside) -> bool,
) -> bool {
    let Some(edge) = zone.edge() else { return false };
    if leaf_id == WINDOW {
        // Along a window edge, it comes between that edge and every pane touching it.
        return !leaves(node).into_iter().any(|(id, pane)| {
            !pane.hidden
                && window_edges(node, id).is_some_and(|at| at.touches(edge) && refuses(pane, edge, at, Beside::Window))
        });
    }
    match (find_leaf(node, leaf_id), window_edges(node, leaf_id)) {
        (Some(DockNode::Leaf { pane, .. }), Some(at)) => !refuses(pane, edge, at, Beside::Pane),
        _ => false,
    }
}

/// Every pane, with its id, top-left first.
fn leaves<T>(node: &DockNode<T>) -> Vec<(u32, &Pane)> {
    match node {
        DockNode::Leaf { id, pane, .. } => vec![(*id, pane)],
        DockNode::Split { children, .. } => children.iter().flat_map(|(_, child)| leaves(child)).collect(),
    }
}

/// Which window edges the pane `leaf_id` touches; `None` if it isn't in the tree.
fn window_edges<T>(node: &DockNode<T>, leaf_id: u32) -> Option<WindowEdges> {
    match node {
        DockNode::Leaf { id, .. } => (*id == leaf_id).then_some(WindowEdges::ALL),
        DockNode::Split { dir, children } => children.iter().enumerate().find_map(|(i, (_, child))| {
            let mut at = window_edges(child, leaf_id)?;
            // Only panes that are showing come between it and an edge.
            let before = children[..i].iter().any(|(_, c)| is_visible(c));
            let after = children[i + 1..].iter().any(|(_, c)| is_visible(c));
            match dir {
                SplitDir::Row => (at.left, at.right) = (at.left && !before, at.right && !after),
                SplitDir::Column => (at.top, at.bottom) = (at.top && !before, at.bottom && !after),
            }
            Some(at)
        }),
    }
}

/// Whether a pane dragged by its name bar, `leaf`, may be dropped at `zone` of
/// `target` (a pane or the [`WINDOW`]), judged on the layout without it.
fn pane_drop_allowed<T: Tab>(ctx: &DockCtx<T>, leaf: u32, target: u32, zone: Zone) -> bool {
    target != leaf
        && ctx.tree.with_untracked(|tree| {
            tree.as_ref().and_then(|tree| remove_leaf(tree, leaf)).is_some_and(|rest| takes_pane(&rest, target, zone))
        })
}

/// The pane holding `tab`, and its tabs.
fn holding<T: Tab>(node: &DockNode<T>, tab: T) -> Option<(u32, &Tabs<T>)> {
    match node {
        DockNode::Leaf { id, tabs: Some(tabs), .. } if tabs.tabs.contains(&tab) => Some((*id, tabs)),
        DockNode::Leaf { .. } => None,
        DockNode::Split { children, .. } => children.iter().find_map(|(_, child)| holding(child, tab)),
    }
}

/// Whether a dragged tab may go onto an edge of `target` (a pane or the [`WINDOW`]) as
/// far as the tabs it's leaving go: as a pane of its own, only if it can become one there
/// ([`Tab::becomes_pane`], [`Tabs::tabs_become_panes`]), and not onto the edge of the pane it would
/// close by leaving. Into a pane's tabs is up to them.
fn tab_may_go<T: Tab>(ctx: &DockCtx<T>, tab: T, target: u32, zone: Zone) -> bool {
    if zone.edge().is_none() {
        return true;
    }
    ctx.tree.with_untracked(|tree| {
        let Some((leaf, tabs)) = tree.as_ref().and_then(|tree| holding(tree, tab)) else { return true };
        let closes = tabs.tabs.len() == 1 && tabs.close_when_empty;
        tabs.lets_become_pane(tab) && !(target == leaf && closes)
    })
}

/// Whether a dragged tab may join the tabs of the pane `leaf_id`.
fn tab_may_join<T: Tab>(ctx: &DockCtx<T>, tab: T, leaf_id: u32) -> bool {
    ctx.tree.with(|tree| tree.as_ref().is_some_and(|tree| leaf_accepts(tree, leaf_id, tab)))
}

/// A pane of its own for `tab`, dragged from tabs `from` (if any), made with existing
/// settings: its name bar shows the tab's title, there's no tab strip for the lone tab,
/// and it closes once it's empty. It takes what `from` takes and lets its own tabs become
/// panes, even if `from` didn't (the tab could say so for itself, [`Tab::becomes_pane`]),
/// unless `from` shapes it otherwise ([`Tabs::new_panes`]).
fn pane_for_tab<T: Tab>(id: u32, tab: T, from: Option<&Tabs<T>>) -> DockNode<T> {
    let mut new_tabs = Tabs::new([tab]).hide_lone_tab(true).name_from_lone_tab(true);
    if let Some(tabs) = from {
        new_tabs.name = tabs.name;
        new_tabs.class = tabs.class;
        new_tabs.docks_with = tabs.docks_with;
        new_tabs.allow_docking = tabs.allow_docking.clone();
        new_tabs.refusal = tabs.refusal;
        new_tabs.tabs_become_panes = true;
        if let Some(shape) = &tabs.new_panes {
            new_tabs = shape(tab, new_tabs);
        }
    }
    DockNode::Leaf { id, pane: Pane::new().show_component_name(true), tabs: Some(new_tabs) }
}

/// Whether a dragged tab may be dropped at the edge `zone` of `target` (a pane or the
/// [`WINDOW`]), judged on the layout as it is.
/// A tab dropped on an edge becomes a pane there, so the pane rules
/// ([`Pane::refuse_panes`]) apply as well as the tab rules ([`Pane::refuse_tabs`]).
fn tab_drop_allowed<T: Tab>(ctx: &DockCtx<T>, target: u32, zone: Zone) -> bool {
    ctx.tree.with_untracked(|tree| {
        tree.as_ref().is_some_and(|tree| takes_tab(tree, target, zone) && takes_pane(tree, target, zone))
    })
}

/// Whether the pane `leaf`, dragged by its name bar, may put its lone `tab` into the tabs
/// of the pane `target` ([`Tabs::lone_tab_docks`]).
fn lone_tab_may_join<T: Tab>(ctx: &DockCtx<T>, tab: T, leaf: u32, target: u32) -> bool {
    target != leaf && tab.movable() && tab_may_go(ctx, tab, target, Zone::Center) && tab_may_join(ctx, tab, target)
}

/// Moves the pane `leaf` beside the pane `target_leaf`, on the side `zone` names.
fn move_pane<T: Tab>(ctx: &DockCtx<T>, leaf: u32, target_leaf: u32, zone: Zone) {
    if leaf == target_leaf || zone == Zone::Center {
        return;
    }
    ctx.tree.update(|root| {
        let Some(node) = root.as_ref() else { return };
        let Some(pane) = find_leaf(node, leaf).cloned() else { return };
        // The target is another pane or the window, and there's another pane either way
        // (a pane alone has no edges to go beside), so something is left.
        if let Some(rest) = remove_leaf(node, leaf) {
            *root = Some(match target_leaf {
                WINDOW => insert_at_window(&rest, zone, pane),
                _ => insert_beside(&rest, target_leaf, zone, pane),
            });
        }
    });
}

fn move_tab<T: Tab>(ctx: &DockCtx<T>, tab: T, target_leaf: u32, zone: Zone) {
    // Told once the move's done, unless it's only moving among its own tabs.
    let (left, joined) = ctx.tree.with_untracked(|root| {
        let left = left_callback(root, tab);
        let joined = if zone == Zone::Center { joined_callback_at(root, target_leaf) } else { None };
        (left, joined)
    });
    let from = ctx.tree.with_untracked(|root| root.as_ref().and_then(|node| holding(node, tab)).map(|(leaf, _)| leaf));
    ctx.tree.update(|root| {
        // A drag starts from a tab, so there is always a tree to move it within.
        let Some(node) = root.as_ref() else { return };
        let new_id = || {
            let id = ctx.next_id.get();
            ctx.next_id.set(id + 1);
            id
        };
        // On an edge, the tab becomes a pane of its own, shaped by the tabs it left.
        let own_pane = (zone != Zone::Center).then(|| pane_for_tab(new_id(), tab, holding(node, tab).map(|(_, tabs)| tabs)));
        let removed = remove_tab(node, tab);
        if target_leaf == WINDOW {
            let Some(pane) = own_pane else { return };
            *root = Some(match removed {
                Some(rest) => insert_at_window(&rest, zone, pane),
                None => pane,
            });
            return;
        }
        let removed = removed.unwrap_or_else(|| DockNode::Leaf { id: new_id(), pane: Pane::default(), tabs: None });
        *root = Some(insert_tab(&removed, target_leaf, zone, tab, own_pane.as_ref()));
    });
    if zone == Zone::Center && from == Some(target_leaf) {
        return;
    }
    if let Some((_, left)) = left {
        left(tab, if zone == Zone::Center { Went::OtherTabs } else { Went::OwnPane });
    }
    if let Some(joined) = joined {
        joined(tab);
    }
}

fn contains_tab<T: Tab>(node: &DockNode<T>, tab: T) -> bool {
    match node {
        DockNode::Leaf { tabs, .. } => tabs.as_ref().is_some_and(|tabs| tabs.tabs.contains(&tab)),
        DockNode::Split { children, .. } => children.iter().any(|(_, c)| contains_tab(c, tab)),
    }
}

/// Whether two trees lay their tabs out the same way. Pane ids are ignored: they're
/// only names for drop targets, and a pane made again by moving a tab gets a new one.
fn same_layout<T: Tab>(a: &DockNode<T>, b: &DockNode<T>) -> bool {
    match (a, b) {
        (DockNode::Leaf { tabs: tabs_a, pane: pane_a, .. }, DockNode::Leaf { tabs: tabs_b, pane: pane_b, .. }) => {
            let same_tabs = match (tabs_a, tabs_b) {
                (Some(a), Some(b)) => a.tabs == b.tabs && a.active == b.active,
                (None, None) => true,
                _ => false,
            };
            same_tabs && pane_a.hidden == pane_b.hidden
        }
        (
            DockNode::Split { dir: dir_a, children: children_a },
            DockNode::Split { dir: dir_b, children: children_b },
        ) => {
            dir_a == dir_b
                && children_a.len() == children_b.len()
                && children_a
                    .iter()
                    .zip(children_b)
                    .all(|((wa, ca), (wb, cb))| wa == wb && same_layout(ca, cb))
        }
        _ => false,
    }
}

fn close_tab<T: Tab>(tree: Signal<Option<DockNode<T>>>, tab: T) {
    let left = tree.with_untracked(|root| left_callback(root, tab));
    tree.update(|root| *root = root.as_ref().and_then(|node| remove_tab(node, tab)));
    if let Some((_, left)) = left {
        left(tab, Went::Closed);
    }
}

/// The pane holding `tab`, and its tabs' [`Tabs::on_tab_left`], if they have one.
fn left_callback<T: Tab>(root: &Option<DockNode<T>>, tab: T) -> Option<(u32, Rc<dyn Fn(T, Went)>)> {
    let (leaf, tabs) = holding(root.as_ref()?, tab)?;
    Some((leaf, tabs.on_tab_left.clone()?))
}

/// The [`Tabs::on_tab_joined`] of the tabs in the pane `leaf_id`, if they have one.
fn joined_callback_at<T: Tab>(root: &Option<DockNode<T>>, leaf_id: u32) -> Option<Rc<dyn Fn(T)>> {
    match root.as_ref().and_then(|node| find_leaf(node, leaf_id)) {
        Some(DockNode::Leaf { tabs: Some(tabs), .. }) => tabs.on_tab_joined.clone(),
        _ => None,
    }
}

/// Makes `tab` the showing tab of its pane, or adds it to the first pane that can hold
/// it if it isn't open (see [`DockLayout::show`]). `new_id` supplies a pane id when a
/// new pane is needed.
fn show_tab<T: Tab>(root: &mut Option<DockNode<T>>, tab: T, new_id: impl FnOnce() -> u32) {
    let new_pane = |id| DockNode::Leaf { id, pane: Pane::default(), tabs: Some(Tabs::new([tab])) };
    match root {
        Some(node) => {
            if !activate_tab(node, tab) && !add_to_first_leaf(node, tab, true) && !add_to_first_leaf(node, tab, false) {
                let children = vec![(1.0, node.clone()), (1.0, new_pane(new_id()))];
                *node = DockNode::Split { dir: SplitDir::Row, children };
            }
        }
        None => *root = Some(new_pane(new_id())),
    }
}

/// Makes `tab` the showing tab of the pane holding it. False if no pane holds it.
fn activate_tab<T: Tab>(node: &mut DockNode<T>, tab: T) -> bool {
    match node {
        DockNode::Leaf { tabs: Some(tabs), .. } if tabs.tabs.contains(&tab) => {
            tabs.active = Some(tab);
            true
        }
        DockNode::Leaf { .. } => false,
        DockNode::Split { children, .. } => children.iter_mut().any(|(_, c)| activate_tab(c, tab)),
    }
}

/// Adds `tab` to the first pane that can hold it, passing over hidden panes if
/// `shown_only`. False if none can.
fn add_to_first_leaf<T: Tab>(node: &mut DockNode<T>, tab: T, shown_only: bool) -> bool {
    match node {
        DockNode::Leaf { pane, .. } if shown_only && pane.hidden => false,
        DockNode::Leaf { pane, tabs, .. } => add_to_pane(pane, tabs, tab),
        DockNode::Split { children, .. } => {
            children.iter_mut().any(|(_, child)| add_to_first_leaf(child, tab, shown_only))
        }
    }
}

fn find_leaf<T>(node: &DockNode<T>, id: u32) -> Option<&DockNode<T>> {
    match node {
        DockNode::Leaf { id: lid, .. } if *lid == id => Some(node),
        DockNode::Leaf { .. } => None,
        DockNode::Split { children, .. } => children.iter().find_map(|(_, c)| find_leaf(c, id)),
    }
}

/// The tree without `tab`. A pane left with no tabs closes, unless its tabs say
/// otherwise (`Tabs::close_when_empty`); tabs a pane was given when a tab was dropped
/// into it go, leaving the pane empty. `None` if nothing is left at all.
fn remove_tab<T: Tab>(node: &DockNode<T>, tab: T) -> Option<DockNode<T>> {
    match node {
        DockNode::Leaf { id, pane, tabs: Some(tabs) } if tabs.tabs.contains(&tab) => {
            let mut tabs = tabs.clone();
            tabs.tabs.retain(|t| *t != tab);
            if tabs.tabs.is_empty() {
                if tabs.dropped_in {
                    return Some(DockNode::Leaf { id: *id, pane: pane.clone(), tabs: None });
                }
                if tabs.close_when_empty {
                    return None;
                }
            }
            if tabs.active == Some(tab) {
                tabs.active = tabs.tabs.first().copied();
            }
            Some(DockNode::Leaf { id: *id, pane: pane.clone(), tabs: Some(tabs) })
        }
        DockNode::Leaf { .. } => Some(node.clone()),
        DockNode::Split { dir, children } => collapse(
            *dir,
            children.iter().filter_map(|(w, c)| remove_tab(c, tab).map(|nc| (*w, nc))).collect(),
        ),
    }
}

/// The tree without the pane `leaf_id`; `None` if nothing is left.
fn remove_leaf<T: Tab>(node: &DockNode<T>, leaf_id: u32) -> Option<DockNode<T>> {
    match node {
        DockNode::Leaf { id, .. } if *id == leaf_id => None,
        DockNode::Leaf { .. } => Some(node.clone()),
        DockNode::Split { dir, children } => collapse(
            *dir,
            children.iter().filter_map(|(w, c)| remove_leaf(c, leaf_id).map(|nc| (*w, nc))).collect(),
        ),
    }
}

/// A split of what's left of its children: nothing if none are left, and just the
/// child if only one is.
fn collapse<T>(dir: SplitDir, children: Vec<(f64, DockNode<T>)>) -> Option<DockNode<T>> {
    match children.len() {
        0 => None,
        1 => children.into_iter().next().map(|(_, child)| child),
        _ => Some(DockNode::Split { dir, children }),
    }
}

/// The tree with `pane` put beside the pane `target_id`, on the side `zone` names.
fn insert_beside<T: Tab>(node: &DockNode<T>, target_id: u32, zone: Zone, pane: DockNode<T>) -> DockNode<T> {
    match node {
        DockNode::Leaf { id, .. } if *id == target_id => split_beside(node.clone(), zone, pane),
        DockNode::Leaf { .. } => node.clone(),
        DockNode::Split { dir, children } => DockNode::Split {
            dir: *dir,
            children: children.iter().map(|(w, c)| (*w, insert_beside(c, target_id, zone, pane.clone()))).collect(),
        },
    }
}

/// A split of `existing` and `new`, half each, with `new` on the side `zone` names (an edge).
fn split_beside<T>(existing: DockNode<T>, zone: Zone, new: DockNode<T>) -> DockNode<T> {
    split_with(existing, 1.0, zone, new, 1.0)
}

/// The whole tree with `new` along the window's side that `zone` names, taking a
/// quarter of the window.
fn insert_at_window<T: Tab>(root: &DockNode<T>, zone: Zone, new: DockNode<T>) -> DockNode<T> {
    split_with(root.clone(), 3.0, zone, new, 1.0)
}

/// A split of `existing` and `new`, weighted, with `new` on the side `zone` names.
fn split_with<T>(
    existing: DockNode<T>,
    existing_weight: f64,
    zone: Zone,
    new: DockNode<T>,
    new_weight: f64,
) -> DockNode<T> {
    let dir = if matches!(zone, Zone::Left | Zone::Right) { SplitDir::Row } else { SplitDir::Column };
    let children = if matches!(zone, Zone::Left | Zone::Top) {
        vec![(new_weight, new), (existing_weight, existing)]
    } else {
        vec![(existing_weight, existing), (new_weight, new)]
    };
    DockNode::Split { dir, children }
}

/// Puts `tab` in the pane `target_id`'s tabs (`Zone::Center`), or `own_pane`, holding
/// it, beside that pane on the edge `zone` names.
fn insert_tab<T: Tab>(
    node: &DockNode<T>,
    target_id: u32,
    zone: Zone,
    tab: T,
    own_pane: Option<&DockNode<T>>,
) -> DockNode<T> {
    match node {
        DockNode::Leaf { id, pane, tabs } => {
            if *id != target_id {
                return node.clone();
            }
            match zone {
                Zone::Center => {
                    let mut tabs = tabs.clone();
                    add_to_pane(pane, &mut tabs, tab);
                    DockNode::Leaf { id: *id, pane: pane.clone(), tabs }
                }
                Zone::Left | Zone::Right | Zone::Top | Zone::Bottom => match own_pane {
                    Some(own_pane) => split_beside(node.clone(), zone, own_pane.clone()),
                    None => node.clone(),
                },
            }
        }
        DockNode::Split { dir, children } => DockNode::Split {
            dir: *dir,
            children: children
                .iter()
                .map(|(w, c)| (*w, insert_tab(c, target_id, zone, tab, own_pane)))
                .collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resize(size_a: f64, size_b: f64) -> ResizeState {
        ResizeState { start_client: 100.0, size_a, size_b, weight_a: 1.0, weight_b: 1.0 }
    }

    #[test]
    fn resizing_keeps_panes_to_their_least() {
        // Dragged far either way, each pane stops at MIN_PANE_SIZE
        let (a, b) = compute_new_weights(SplitDir::Row, resize(200.0, 200.0), -1000.0, 0.0);
        assert_eq!((a * 200.0, b * 200.0), (MIN_PANE_SIZE, 400.0 - MIN_PANE_SIZE));
        let (a, b) = compute_new_weights(SplitDir::Column, resize(200.0, 200.0), 0.0, 1000.0);
        assert_eq!((a * 200.0, b * 200.0), (400.0 - MIN_PANE_SIZE, MIN_PANE_SIZE));
    }

    #[test]
    fn resizing_panes_already_too_small() {
        // Bounds that used to cross and panic: the first pane can't shrink, the second only
        // to its least
        let (a, b) = compute_new_weights(SplitDir::Row, resize(69.3, 88.4), 1000.0, 0.0);
        assert!((a * 78.85 - 77.7).abs() < 1e-9 && (b * 78.85 - MIN_PANE_SIZE).abs() < 1e-9, "{a} {b}");
        let unmoved = compute_new_weights(SplitDir::Row, resize(69.3, 88.4), 100.0, 0.0);
        assert_eq!(compute_new_weights(SplitDir::Row, resize(69.3, 88.4), -1000.0, 0.0), unmoved);
        // Both smaller than their least: neither shrinks, either way
        let unmoved = compute_new_weights(SplitDir::Row, resize(60.0, 70.0), 100.0, 0.0);
        for to in [-1000.0, 90.0, 110.0, 1000.0] {
            assert_eq!(compute_new_weights(SplitDir::Row, resize(60.0, 70.0), to, 0.0), unmoved, "{to}");
        }
        // One pane too small can grow, as far as the other can shrink
        let (a, b) = compute_new_weights(SplitDir::Row, resize(50.0, 150.0), 1000.0, 0.0);
        assert_eq!((a * 100.0, b * 100.0), (120.0, MIN_PANE_SIZE));
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Test {
        A,
        B,
        C,
        D,
    }

    impl Tab for Test {
        fn title(self) -> &'static str {
            "test"
        }

        fn content(self) -> View {
            View::new()
        }

        fn kind(self) -> &'static str {
            match self {
                Test::A => "tool",
                Test::B => "doc",
                Test::C => "other",
                Test::D => "family",
            }
        }

        fn listed_only(self) -> bool {
            self == Test::D
        }

        fn becomes_pane(self) -> BecomesPane {
            match self {
                Test::C => BecomesPane::On,
                Test::D => BecomesPane::Off,
                _ => BecomesPane::Inherit,
            }
        }
    }


    fn none_tabs() -> Option<&'static Tabs<Test>> {
        None
    }

    fn leaf(id: u32, tabs: &[Test]) -> DockNode<Test> {
        DockNode::Leaf { id, pane: Pane::default(), tabs: Some(Tabs::new(tabs.iter().copied())) }
    }

    /// Each pane's tabs and showing tab, top-left first.
    fn groups(node: &DockNode<Test>) -> Vec<(Vec<Test>, Option<Test>)> {
        match node {
            DockNode::Leaf { tabs: Some(tabs), .. } => vec![(tabs.tabs.clone(), tabs.active)],
            DockNode::Leaf { tabs: None, .. } => vec![(vec![], None)],
            DockNode::Split { children, .. } => children.iter().flat_map(|(_, c)| groups(c)).collect(),
        }
    }

    fn row(children: Vec<DockNode<Test>>) -> DockNode<Test> {
        DockNode::Split { dir: SplitDir::Row, children: children.into_iter().map(|c| (1.0, c)).collect() }
    }

    fn column(children: Vec<DockNode<Test>>) -> DockNode<Test> {
        DockNode::Split { dir: SplitDir::Column, children: children.into_iter().map(|c| (1.0, c)).collect() }
    }

    #[test]
    fn closing_tabs() {
        let tree = row(vec![leaf(0, &[Test::A, Test::B]), leaf(1, &[Test::C])]);
        // Closing the showing tab shows the pane's next one
        let tree = remove_tab(&tree, Test::A).unwrap();
        assert_eq!(groups(&tree), vec![(vec![Test::B], Some(Test::B)), (vec![Test::C], Some(Test::C))]);
        // Closing a pane's last tab closes the pane, and the split it leaves with one child
        let tree = remove_tab(&tree, Test::C).unwrap();
        assert!(matches!(tree, DockNode::Leaf { id: 0, .. }));
        // Closing the last tab of all leaves nothing
        assert!(remove_tab(&tree, Test::B).is_none());
    }

    #[test]
    fn panes_that_stay_when_empty() {
        // Signals need a reactive root
        let _ = create_root(|| {
            let keep = DockNode::Leaf {
                id: 1,
                pane: Pane::new(),
                tabs: Some(Tabs::new([Test::C]).close_when_empty(false)),
            };
            let tree = row(vec![leaf(0, &[Test::A]), keep]);
            // Its last tab gone, the pane stays, empty
            let tree = remove_tab(&tree, Test::C).unwrap();
            assert_eq!(groups(&tree), vec![(vec![Test::A], Some(Test::A)), (vec![], None)]);
            // A tab docked into it shows
            let tree = insert_tab(&tree, 1, Zone::Center, Test::B, None);
            assert_eq!(groups(&tree)[1], (vec![Test::B], Some(Test::B)));
            // A pane holding nothing gets tabs for a tab dropped into it, and is empty
            // again once the tab's moved away
            let bare = row(vec![leaf(0, &[Test::A]), DockNode::Leaf { id: 2, pane: Pane::new(), tabs: None }]);
            let tree = insert_tab(&bare, 2, Zone::Center, Test::B, None);
            assert_eq!(groups(&tree)[1], (vec![Test::B], Some(Test::B)));
            let tree = remove_tab(&tree, Test::B).unwrap();
            assert!(matches!(find_leaf(&tree, 2), Some(DockNode::Leaf { tabs: None, .. })));
            // An empty pane's tooltip, or its empty tabs' in its place
            let tipped = Pane::new().empty_tooltip("Pane");
            assert_eq!(tipped.shown_empty_tooltip(none_tabs()), "Pane");
            assert_eq!(tipped.shown_empty_tooltip(Some(&Tabs::<Test>::new([]))), "Pane");
            assert_eq!(tipped.shown_empty_tooltip(Some(&Tabs::<Test>::new([]).empty_tooltip("Tabs"))), "Tabs");
            assert_eq!(Pane::new().shown_empty_tooltip(none_tabs()), "");
            // Unless it doesn't allow tabs: then it stays empty
            assert!(can_dock(Test::B, &Pane::new(), None) && !can_dock(Test::B, &Pane::new().allow_tabs(false), None));
            let mut tabs = None;
            assert!(!add_to_pane(&Pane::new().allow_tabs(false), &mut tabs, Test::B) && tabs.is_none());
            // A name can be shown only while the pane is empty
            let none: Option<&Tabs<Test>> = None;
            let pane = Pane::new().name("Stuff").hide_name_when_filled(true);
            let empty_tabs = Tabs::<Test>::new([]);
            let tabs = Tabs::new([Test::A]).name("Things");
            assert_eq!((pane.bar_name(none), pane.bar_name(Some(&empty_tabs))), (Some("Stuff"), Some("Stuff")));
            assert_eq!(pane.bar_name(Some(&tabs)), None);
            let filled = pane.clone().component(Component::new("Thing", View::new));
            assert_eq!(filled.bar_name(none), None);
            assert_eq!(Pane::new().name("Info").bar_name(Some(&tabs)), Some("Info"));
            assert_eq!(Pane::new().bar_name(none), None);
            // Or the component's (or tabs') name, in place of the pane's
            let named = Pane::new().name("Info").component(Component::new("Thing", View::new));
            assert_eq!(named.clone().show_component_name(true).bar_name(none), Some("Thing"));
            assert_eq!(named.bar_name(none), Some("Info"));
            assert_eq!(Pane::new().name("Info").show_component_name(true).bar_name(Some(&tabs)), Some("Things"));
            // Or a lone tab's title, if the tabs go by it
            let shows = Pane::new().show_component_name(true);
            let lone = Tabs::new([Test::A]).name("Things").name_from_lone_tab(true);
            assert_eq!(shows.bar_name(Some(&lone)), Some("test"));
            let two = Tabs::new([Test::A, Test::B]).name("Things").name_from_lone_tab(true);
            assert_eq!(shows.bar_name(Some(&two)), Some("Things"));
            // What the pane holds can hide its bar, here once a tab is docked
            let test = Pane::new().name("Test");
            let hiding = |tabs: &[Test]| {
                Tabs::new(tabs.iter().copied()).hide_pane_name(|tabs: &[Test]| !tabs.is_empty())
            };
            assert_eq!(test.bar_name(Some(&hiding(&[]))), Some("Test"));
            assert_eq!(test.bar_name(Some(&hiding(&[Test::A]))), None);
            let hidden = Pane::new().name("Info").component(Component::new("Thing", View::new).hide_pane_name(true));
            assert_eq!(hidden.bar_name(none), None);
        });
    }

    #[test]
    fn comparing_layouts() {
        let start = row(vec![leaf(0, &[Test::A, Test::B]), leaf(1, &[Test::C])]);
        // Ids don't matter
        assert!(same_layout(&start, &row(vec![leaf(5, &[Test::A, Test::B]), leaf(9, &[Test::C])])));
        // Showing tabs, tab order and sizes do
        let mut other = start.clone();
        set_active_node(&mut other, 0, Test::B);
        assert!(!same_layout(&start, &other));
        assert!(!same_layout(&start, &row(vec![leaf(0, &[Test::B, Test::A]), leaf(1, &[Test::C])])));
        let mut resized = start.clone();
        split_children_at(&mut resized, &[]).unwrap()[0].0 = 2.0;
        assert!(!same_layout(&start, &resized));
        assert!(contains_tab(&start, Test::C) && !contains_tab(&remove_tab(&start, Test::C).unwrap(), Test::C));
    }

    #[test]
    fn showing_tabs() {
        let mut root = Some(row(vec![leaf(0, &[Test::A, Test::B]), leaf(1, &[Test::C])]));
        // An open tab is brought to the front of its pane, with nothing added
        show_tab(&mut root, Test::B, || unreachable!());
        assert_eq!(
            groups(root.as_ref().unwrap()),
            vec![(vec![Test::A, Test::B], Some(Test::B)), (vec![Test::C], Some(Test::C))]
        );
        // A closed one comes back as the showing tab of the first pane
        root = remove_tab(root.as_ref().unwrap(), Test::C);
        show_tab(&mut root, Test::C, || unreachable!());
        assert_eq!(groups(root.as_ref().unwrap()), vec![(vec![Test::A, Test::B, Test::C], Some(Test::C))]);
        // Into an empty dock, it comes back in a new pane
        let mut root = None;
        show_tab(&mut root, Test::A, || 7);
        assert!(matches!(&root, Some(DockNode::Leaf { id: 7, .. })));
        assert_eq!(groups(root.as_ref().unwrap()), vec![(vec![Test::A], Some(Test::A))]);
        // With no pane able to hold it, it comes back in a new pane beside the others
        let log = DockNode::Leaf { id: 0, pane: Pane::new().component(Component::new("Log", View::new)), tabs: None };
        let mut root = Some(log);
        show_tab(&mut root, Test::B, || 8);
        assert_eq!(groups(root.as_ref().unwrap()), vec![(vec![], None), (vec![Test::B], Some(Test::B))]);
    }

    #[test]
    fn docking_rules() {
        // Signals need a reactive root
        let _ = create_root(|| {
            let pane = Pane::new();
            let docs = Tabs::new([Test::B]).docks_with(Docking::Except(&["tool"]));
            // The tabs refuse tools but take anything else
            assert!(!can_dock(Test::A, &pane, Some(&docs)));
            assert!(can_dock(Test::C, &pane, Some(&docs)));
            // Only: just the kinds named
            let tools = Tabs::new([]).docks_with(Docking::Only(&["tool"]));
            assert!(can_dock(Test::A, &pane, Some(&tools)) && !can_dock(Test::B, &pane, Some(&tools)));
            // allow_docking turns docking off whatever the kinds, and can change
            let on = create_signal(false);
            let switched = Tabs::new([Test::B]).allow_docking(move || on.get());
            assert!(!can_dock(Test::C, &pane, Some(&switched)));
            on.set(true);
            assert!(can_dock(Test::C, &pane, Some(&switched)));
            // A tab can always be rearranged among its own
            assert!(can_dock(Test::A, &pane, Some(&Tabs::new([Test::A, Test::B]).allow_docking(false))));
            // A pane holding nothing takes any tab; one holding a component takes none
            assert!(can_dock(Test::A, &pane, None));
            assert!(!can_dock(Test::A, &Pane::new().component(Component::new("Thing", View::new)), None));
        });
    }

    #[test]
    fn moving_panes() {
        let tree = row(vec![leaf(0, &[Test::A]), leaf(1, &[Test::B]), leaf(2, &[Test::C])]);
        // Taken out, the pane's split closes up around it
        let rest = remove_leaf(&tree, 0).unwrap();
        assert_eq!(groups(&rest), vec![(vec![Test::B], Some(Test::B)), (vec![Test::C], Some(Test::C))]);
        // Put under another pane, the two share a column
        let moved = insert_beside(&rest, 2, Zone::Bottom, find_leaf(&tree, 0).unwrap().clone());
        assert_eq!(groups(&moved).iter().map(|g| g.0[0]).collect::<Vec<_>>(), [Test::B, Test::C, Test::A]);
        assert!(matches!(
            &moved,
            DockNode::Split { children, .. } if matches!(children[1].1, DockNode::Split { dir: SplitDir::Column, .. })
        ));
        // On a left edge, it goes first
        let moved = insert_beside(&rest, 1, Zone::Left, find_leaf(&tree, 0).unwrap().clone());
        assert_eq!(groups(&moved)[0], (vec![Test::A], Some(Test::A)));
        // Taking out the only pane leaves nothing
        assert!(remove_leaf(&leaf(0, &[Test::A]), 0).is_none());
    }

    #[test]
    fn opening_tabs_in_panes_of_their_own() {
        let _ = create_root(|| {
            let workspace = DockNode::Leaf { id: 1, pane: Pane::new().id("workspace"), tabs: Some(Tabs::new([Test::A])) };
            let layout = DockLayout::new(DockTree(row(vec![leaf(0, &[]), workspace])));
            // Several tabs open together, stacked down the workspace's right
            layout.open_panes("workspace", Edge::Right, [Test::B, Test::C]);
            let tree = layout.tree.get_clone().unwrap();
            let DockNode::Split { dir: SplitDir::Row, children } = &tree else { panic!("not a row") };
            let DockNode::Split { dir: SplitDir::Row, children: beside } = &children[1].1 else { panic!("not split") };
            let DockNode::Split { dir: SplitDir::Column, children: stacked } = &beside[1].1 else { panic!("not stacked") };
            assert_eq!(stacked.len(), 2);
            let DockNode::Leaf { pane, tabs: Some(tabs), .. } = &stacked[0].1 else { panic!("no tabs") };
            assert_eq!(pane.bar_name(Some(tabs)), Some(Test::B.title()));
            assert!(tabs.close_when_empty && tabs.hides_lone_tab());
            // An open tab is just shown; with no such pane, a new one goes along the window
            layout.open_panes("nowhere", Edge::Bottom, [Test::B, Test::D]);
            let tree = layout.tree.get_clone().unwrap();
            let DockNode::Split { dir: SplitDir::Column, children } = &tree else { panic!("not along the window") };
            assert!(matches!(&children[1].1, DockNode::Leaf { tabs: Some(tabs), .. } if tabs.tabs == [Test::D]));
        });
    }

    #[test]
    fn one_toolbar_a_side() {
        let pane = Pane::new()
            .toolbar(Edge::Top, View::new)
            .toolbar(Edge::Left, View::new)
            .toolbar(Edge::Top, View::new);
        // Another for the same side replaces the first
        let sides: Vec<Edge> = pane.toolbars.iter().map(|&(side, _)| side).collect();
        assert_eq!(sides, [Edge::Left, Edge::Top]);
    }

    #[test]
    fn kinds_only_listed_tabs_take() {
        // D must be named: rules taking any kind, or any but some, don't take it
        assert!(Docking::Any.allows_tab(Test::A));
        assert!(!Docking::Any.allows_tab(Test::D));
        assert!(!Docking::Except(&["tool"]).allows_tab(Test::D));
        assert!(Docking::Except(&["tool"]).allows_tab(Test::B));
        assert!(Docking::Only(&["family"]).allows_tab(Test::D));
        assert!(!Docking::Only(&["family"]).allows_tab(Test::A));
        // And so do tabs that take it
        assert!(!Tabs::new([Test::A]).accepts(Test::D));
        assert!(Tabs::new([Test::A]).docks_with(Docking::Only(&["family"])).accepts(Test::D));
    }

    #[test]
    fn adding_tabs_and_tabs_becoming_panes() {
        let _ = create_root(|| {
            let home = DockNode::Leaf {
                id: 1,
                pane: Pane::new().id("home"),
                tabs: Some(Tabs::new([Test::B]).allow_docking(false).close_when_empty(false)),
            };
            let mut tree = row(vec![leaf(0, &[Test::A]), home]);
            // A tab is added to the named pane's tabs, whatever they take
            assert!(add_to_named_pane(&mut tree, "home", Test::C));
            assert_eq!(groups(&tree)[1], (vec![Test::B, Test::C], Some(Test::C)));
            // Not to a pane that isn't there
            assert!(!add_to_named_pane(&mut tree, "nowhere", Test::C));
            // A tab becoming a pane of its own is shaped by existing settings, taking what
            // its old tabs took
            let from = Tabs::new([Test::B]).name("Home").tabs_become_panes(true).allow_docking(false);
            let own = pane_for_tab(7, Test::B, Some(&from));
            let DockNode::Leaf { pane, tabs: Some(tabs), .. } = &own else { panic!("no tabs") };
            assert_eq!(pane.bar_name(Some(tabs)), Some(Test::B.title()));
            assert!(tabs.hides_lone_tab() && tabs.close_when_empty && tabs.tabs_become_panes);
            assert_eq!(tabs.lone_tab_docks(), Some(Test::B));
            assert!(!tabs.accepts(Test::A));
            // Unless its old tabs shape it otherwise
            let shaping = from.new_panes(|_, tabs| tabs.allow_docking(true));
            let DockNode::Leaf { tabs: Some(tabs), .. } = pane_for_tab(8, Test::B, Some(&shaping)) else { panic!() };
            assert!(tabs.accepts(Test::A));
            // A pane that stays when empty moves by its bar, though its strip is hidden
            let stays = Tabs::new([Test::A]).hide_lone_tab(true).close_when_empty(false);
            assert_eq!(stays.lone_tab_docks(), None);
        });
    }

    #[test]
    fn tabs_on_edges_follow_pane_rules() {
        let _ = create_root(|| {
            // A refuses panes on its left; a tab dropped there would be a pane there too
            let keep_left = Pane::new().refuse_panes(|edge, _, _| edge == Edge::Left);
            let tree = DockTree::row([
                (1.0, DockTree::tabs(keep_left, Tabs::new([Test::A]))),
                (1.0, DockTree::tabs(Pane::new(), Tabs::new([Test::B, Test::C]).tabs_become_panes(true))),
            ]);
            let ctx = test_ctx(DockLayout::new(tree));
            assert!(!tab_drop_allowed(&ctx, 0, Zone::Left) && tab_drop_allowed(&ctx, 0, Zone::Right));
            assert!(!tab_drop_allowed(&ctx, WINDOW, Zone::Left));
        });
    }

    #[test]
    fn tabs_say_whether_they_become_panes() {
        let _ = create_root(|| {
            // A inherits, C is always on and D always off, among tabs that let them or don't
            for (lets, expected) in [(false, [false, true, false]), (true, [true, true, false])] {
                let tabs = Tabs::new([Test::A, Test::C, Test::D]).tabs_become_panes(lets);
                let other = DockTree::tabs(Pane::new(), Tabs::new([Test::B]));
                let tree = DockTree::row([(1.0, DockTree::tabs(Pane::new(), tabs)), (1.0, other)]);
                let ctx = test_ctx(DockLayout::new(tree));
                let may = [Test::A, Test::C, Test::D].map(|tab| tab_may_go(&ctx, tab, 1, Zone::Left));
                assert_eq!(may, expected, "among tabs that let them become panes: {lets}");
                // Whatever they say, any of them can go into tabs that take it
                assert!(tab_may_go(&ctx, Test::A, 1, Zone::Center));
            }
        });
    }

    #[test]
    fn a_tab_keeps_its_say_wherever_it_goes() {
        let _ = create_root(|| {
            // Home doesn't let its tabs become panes, but C says it can
            let home = Tabs::new([Test::A, Test::C]).close_when_empty(false);
            let other = DockTree::tabs(Pane::new(), Tabs::new([Test::B]));
            let tree = DockTree::row([(1.0, DockTree::tabs(Pane::new(), home)), (1.0, other)]);
            let ctx = test_ctx(DockLayout::new(tree));
            assert!(!tab_may_go(&ctx, Test::A, 1, Zone::Left));
            move_tab(&ctx, Test::C, 1, Zone::Right);
            let tree = ctx.tree.get_clone().unwrap();
            assert_eq!(groups(&tree).len(), 3);
            // Its own pane lets tabs become panes, so A, inheriting, can once it's there
            let (own, tabs) = holding(&tree, Test::C).unwrap();
            assert!(tabs.tabs_become_panes);
            move_tab(&ctx, Test::A, own, Zone::Center);
            assert!(tab_may_go(&ctx, Test::A, 1, Zone::Left));
            // Back home, A can't again, and C still can
            move_tab(&ctx, Test::A, 0, Zone::Center);
            move_tab(&ctx, Test::C, 0, Zone::Center);
            assert!(!tab_may_go(&ctx, Test::A, 1, Zone::Left) && tab_may_go(&ctx, Test::C, 1, Zone::Left));
        });
    }

    fn test_ctx(layout: DockLayout<Test>) -> DockCtx<Test> {
        DockCtx {
            tree: layout.tree,
            dragging: create_signal(None),
            drag_start: create_signal(None),
            pane_drag_start: create_signal(None),
            drag_pos: create_signal((0.0, 0.0)),
            hover: create_signal(None),
            refused: create_signal(None),
            file_over: create_signal(None),
            next_id: layout.next_id,
        }
    }

    #[test]
    fn telling_tabs_who_comes_and_goes() {
        use std::cell::RefCell;
        let _ = create_root(|| {
            let heard = Rc::new(RefCell::new(Vec::new()));
            let (on_left, on_joined) = (heard.clone(), heard.clone());
            let home = Tabs::new([Test::A, Test::B])
                .tabs_become_panes(true)
                .close_when_empty(false)
                .on_tab_left(move |tab, went| on_left.borrow_mut().push(format!("{tab:?} left: {went:?}")))
                .on_tab_joined(move |tab| on_joined.borrow_mut().push(format!("{tab:?} joined")));
            let other = DockTree::tabs(Pane::new(), Tabs::new([Test::C]));
            let tree = DockTree::row([(1.0, DockTree::tabs(Pane::new().id("home"), home)), (1.0, other)]);
            let layout = DockLayout::new(tree);
            let ctx = test_ctx(layout);
            // Moved among its own tabs: nothing to tell
            move_tab(&ctx, Test::A, 0, Zone::Center);
            // Onto an edge, a pane of its own; into the other pane's tabs; and back again
            move_tab(&ctx, Test::A, 1, Zone::Bottom);
            move_tab(&ctx, Test::B, 1, Zone::Center);
            move_tab(&ctx, Test::B, 0, Zone::Center);
            // Added by the app, and closed
            layout.close(Test::B);
            layout.add_tab("home", Test::B);
            assert_eq!(
                *heard.borrow(),
                ["A left: OwnPane", "B left: OtherTabs", "B joined", "B left: Closed", "B joined"]
            );
        });
    }

    #[test]
    fn immovable_panes() {
        let _ = create_root(|| {
            assert!(Pane::new().is_movable() && !Pane::new().movable(false).is_movable());
            let on = create_signal(false);
            let switched = Pane::new().movable(move || on.get());
            assert!(!switched.is_movable());
            on.set(true);
            assert!(switched.is_movable());
        });
    }

    #[test]
    fn touching_window_edges() {
        // A | (B over C)
        let tree = row(vec![leaf(0, &[Test::A]), column(vec![leaf(1, &[Test::B]), leaf(2, &[Test::C])])]);
        let edges = |id| window_edges(&tree, id).unwrap();
        assert_eq!(edges(0), WindowEdges { left: true, right: false, top: true, bottom: true });
        assert_eq!(edges(1), WindowEdges { left: false, right: true, top: true, bottom: false });
        assert_eq!(edges(2), WindowEdges { left: false, right: true, top: false, bottom: true });
        assert!(window_edges(&tree, 9).is_none());
        // With A hidden, B and C touch the left edge
        let mut root = Some(tree.clone());
        if let Some(DockNode::Split { children, .. }) = &mut root {
            if let DockNode::Leaf { pane, .. } = &mut children[0].1 {
                pane.hidden = true;
            }
        }
        assert!(window_edges(root.as_ref().unwrap(), 1).unwrap().left);
    }

    #[test]
    fn refusing_panes() {
        // A keeps to the window: nothing between it and the edges it touches
        let keep = DockNode::Leaf {
            id: 0,
            pane: Pane::new().refuse_panes(|edge, at, _| at.touches(edge)),
            tabs: None,
        };
        let tree = row(vec![keep.clone(), leaf(1, &[Test::B])]);
        assert!(!takes_pane(&tree, 0, Zone::Left) && takes_pane(&tree, 0, Zone::Right));
        assert!(!takes_pane(&tree, 0, Zone::Top));
        // Nor along the window's edges it touches, which would come between them
        assert!(!takes_pane(&tree, WINDOW, Zone::Left) && takes_pane(&tree, WINDOW, Zone::Right));
        // Moved into the middle, it touches only the top and bottom
        let tree = row(vec![leaf(1, &[Test::B]), keep, leaf(2, &[Test::C])]);
        assert!(takes_pane(&tree, 0, Zone::Left) && takes_pane(&tree, WINDOW, Zone::Left));
        assert!(!takes_pane(&tree, 0, Zone::Bottom) && !takes_pane(&tree, WINDOW, Zone::Bottom));
        // Panes never go into one another, and a pane without the rule takes any side
        assert!(!takes_pane(&tree, 1, Zone::Center) && takes_pane(&tree, 1, Zone::Left));
        // A fixed rule, wherever the pane is
        let no_top = Pane::new().refuse_panes(|edge, _, _| edge == Edge::Top);
        let all = WindowEdges::ALL;
        assert!(no_top.refuses_pane(Edge::Top, all, Beside::Pane));
        assert!(!no_top.refuses_pane(Edge::Left, all, Beside::Pane));
        // Tabs are refused separately: a pane refusing panes above it still takes tabs there
        let tree = column(vec![DockNode::Leaf { id: 0, pane: no_top.clone(), tabs: None }, leaf(1, &[Test::B])]);
        assert!(!takes_pane(&tree, 0, Zone::Top) && takes_tab(&tree, 0, Zone::Top));
        let no_top = no_top.refuse_tabs(|edge, _, _| edge == Edge::Top);
        let tree = column(vec![DockNode::Leaf { id: 0, pane: no_top, tabs: None }, leaf(1, &[Test::B])]);
        assert!(!takes_tab(&tree, 0, Zone::Top) && takes_tab(&tree, 0, Zone::Left) && takes_tab(&tree, 1, Zone::Top));
        // Along the window's top it would be above that pane too
        assert!(!takes_tab(&tree, WINDOW, Zone::Top) && takes_tab(&tree, WINDOW, Zone::Bottom));
        // Refusing its own bottom while against the window's, but not the window's bottom
        let anchored = Pane::new()
            .refuse_panes(|edge, at, beside| edge == Edge::Bottom && at.touches(edge) && beside == Beside::Pane);
        let tree = row(vec![DockNode::Leaf { id: 0, pane: anchored.clone(), tabs: None }, leaf(1, &[Test::B])]);
        assert!(!takes_pane(&tree, 0, Zone::Bottom) && takes_pane(&tree, WINDOW, Zone::Bottom));
        // Away from the window's bottom, its own bottom takes panes again
        let tree = column(vec![DockNode::Leaf { id: 0, pane: anchored, tabs: None }, leaf(1, &[Test::B])]);
        assert!(takes_pane(&tree, 0, Zone::Bottom));
    }

    #[test]
    fn dropping_at_the_window() {
        let tree = row(vec![leaf(0, &[Test::A]), leaf(1, &[Test::B])]);
        // Along the bottom, under everything, taking a quarter
        let dropped = insert_at_window(&tree, Zone::Bottom, leaf(2, &[Test::C]));
        let DockNode::Split { dir: SplitDir::Column, children } = &dropped else { panic!("not a column") };
        assert_eq!((children[0].0, children[1].0), (3.0, 1.0));
        assert_eq!(groups(&dropped).iter().map(|g| g.0[0]).collect::<Vec<_>>(), [Test::A, Test::B, Test::C]);
        let along_bottom = WindowEdges { left: true, right: true, top: false, bottom: true };
        assert_eq!(window_edges(&dropped, 2).unwrap(), along_bottom);
    }

    #[test]
    fn hiding_panes() {
        let named = |id, tabs: &[Test]| DockNode::Leaf {
            id: 0,
            pane: Pane::new().id(id),
            tabs: Some(Tabs::new(tabs.iter().copied())),
        };
        let mut root = Some(row(vec![named("left", &[Test::A]), row(vec![named("right", &[Test::B])])]));
        set_pane_hidden(&mut root, "left", true);
        let tree = root.as_ref().unwrap();
        assert!(find_pane(tree, "left").unwrap().hidden && is_visible(tree));
        // A split holding only hidden panes isn't drawn, nor is a tree with nothing showing
        set_pane_hidden(&mut root, "right", true);
        let tree = root.as_ref().unwrap();
        assert!(!is_visible(tree));
        // Showing a tab puts it in the first pane showing
        set_pane_hidden(&mut root, "right", false);
        show_tab(&mut root, Test::C, || unreachable!());
        assert_eq!(groups(root.as_ref().unwrap())[1], (vec![Test::B, Test::C], Some(Test::C)));
        // An unknown id changes nothing
        set_pane_hidden(&mut root, "nowhere", true);
        assert!(is_visible(root.as_ref().unwrap()));
    }
}
