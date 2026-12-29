//! This app's tabs, and the panes they start in.
//!
//! To add a tab: add a [`TabId`] variant (and list it in [`TabId::ALL`]), give it a
//! title and content in the [`Tab`] impl, and put it in a pane's [`Tabs`] in
//! [`default_layout`]. Pane and tabs settings (names, components, docking rules and so
//! on) are set there too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dock::{BecomesPane, Beside, DockLayout, DockTree, Docking, Edge, Pane, Tab, Tabs, Went};
use filedrop::{DroppedFile, FileDrop};
use sycamore::prelude::*;
use wasm_bindgen_futures::spawn_local;
use widgets::{Console, Orientation, Slider};

use crate::log::ActionLog;
use crate::source::{code_block, example};

const SOURCE: &str = include_str!("tabs.rs");

/// Tab 1's slider value. It's kept in context, not in the tab, because the dock
/// rebuilds a tab's content whenever the layout changes.
#[derive(Clone, Copy)]
pub struct Tab1Level(pub Signal<f64>);

/// Where Flexible's context menu is open, if it is: set by right-clicking the pane.
#[derive(Clone, Copy)]
pub struct FlexibleMenu(pub Signal<Option<(f64, f64)>>);

/// Whether other tabs may dock into the Workspace pane, switched from the View menu.
#[derive(Clone, Copy)]
pub struct WorkspaceDocking(pub Signal<bool>);

/// Whether the right-hand pane shows its tab strip while it holds a single tab,
/// switched from the View menu.
#[derive(Clone, Copy)]
pub struct RightPaneLoneTab(pub Signal<bool>);

/// The layout, once it's made: the panes are made first, and the Workspace opens files
/// dropped on it in panes of their own.
#[derive(Clone, Copy)]
pub struct LayoutSlot(pub Signal<Option<DockLayout<TabId>>>);

thread_local! {
    /// The text files opened, by [`TabId::TextFile`] number: each one's name, and text.
    static TEXT_FILES: RefCell<Vec<(&'static str, Rc<str>)>> = const { RefCell::new(Vec::new()) };
}

/// Keeps a text file, for a tab to show: the tab for it.
fn keep_text_file(name: String, text: String) -> TabId {
    TEXT_FILES.with(|files| {
        let mut files = files.borrow_mut();
        // Tab titles live as long as the app, as the names of tabs not made as they run do.
        files.push((Box::leak(name.into_boxed_str()), text.into()));
        TabId::TextFile(files.len() as u16 - 1)
    })
}

fn text_file(n: u16) -> (&'static str, Rc<str>) {
    TEXT_FILES.with(|files| files.borrow()[n as usize].clone())
}

/// Opens the .txt files among `files`, each in a Doc pane of its own beside the
/// Workspace, recording what it opened, and what it couldn't, in the Log.
fn open_text_files(files: Vec<DroppedFile>, layout: Signal<Option<DockLayout<TabId>>>, log: ActionLog) {
    spawn_local(async move {
        let mut tabs = Vec::new();
        for file in files {
            if file.extension().as_deref() != Some("txt") {
                log.record(&format!("Didn't open {}: the Workspace only opens .txt files", file.name));
                continue;
            }
            match file.text().await {
                Ok(text) => {
                    log.record(&format!("Opened {} in a Doc pane", file.name));
                    tabs.push(keep_text_file(file.name, text));
                }
                Err(err) => log.record(&format!("Couldn't read {}: {err}", file.name)),
            }
        }
        if let Some(layout) = layout.get_untracked() {
            layout.open_panes("workspace", Edge::Right, tabs);
        }
    });
}

/// Which children (by family and number) have moved out of their family's pane: its tabs
/// keep it up to date as children leave and come back, and the children read it, for
/// their kind and what they say.
#[derive(Clone, Copy)]
pub struct AwayChildren(pub Signal<Vec<(Family, u8)>>);

thread_local! {
    /// The app's [`AwayChildren`], for [`Tab::kind`]: it's asked in event handlers, which
    /// can't use context.
    static AWAY: Cell<Option<AwayChildren>> = const { Cell::new(None) };
}

impl AwayChildren {
    /// Make the app's away children, none to start with: call once, at startup.
    pub fn new() -> Self {
        let away = AwayChildren(create_signal(Vec::new()));
        AWAY.with(|cell| cell.set(Some(away)));
        away
    }

    /// Whether `child` of `family` has moved out (false before [`new`](Self::new)).
    fn has(family: Family, child: u8) -> bool {
        AWAY.with(|cell| cell.get())
            .is_some_and(|AwayChildren(away)| away.with_untracked(|away| away.contains(&(family, child))))
    }
}

/// The panes with children, each treating them its own way when they leave: their kind
/// changes as they move out, and each pane's tabs name the kinds they take.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// Moved out, its children can go anywhere, back home included, and any tab can join
    /// them.
    Stubborn,
    /// Its children can leave, but only for panes of their own, and only ever go back
    /// home or join each other; only their siblings join them. Only tabs naming their
    /// kinds take them ([`Tab::listed_only`]).
    StubbornFamily,
    /// Moved out, its children are abandoned: a kind it never takes, so they can never go
    /// back.
    Deadbeat,
}

impl Family {
    /// The id of the family's pane.
    fn pane(self) -> &'static str {
        match self {
            Family::Stubborn => "stubborn",
            Family::StubbornFamily => "family",
            Family::Deadbeat => "deadbeat",
        }
    }

    /// The family's children, by number, for an [`AddTab`] button.
    fn child(self) -> fn(u8) -> TabId {
        match self {
            Family::Stubborn => |n| TabId::Child(Family::Stubborn, n),
            Family::StubbornFamily => |n| TabId::Child(Family::StubbornFamily, n),
            Family::Deadbeat => |n| TabId::Child(Family::Deadbeat, n),
        }
    }

    /// Its children's kinds: at home, then moved out.
    fn kinds(self) -> &'static [&'static str] {
        match self {
            Family::Stubborn => &["child of stubborn", "child of stubborn - moved out"],
            Family::StubbornFamily => &["child of stubborn family", "child of stubborn family - moved out"],
            Family::Deadbeat => &["child of deadbeat", "abandoned child"],
        }
    }

    /// Its children's titles: as many as it can have.
    fn titles(self) -> [&'static str; MANY as usize] {
        match self {
            Family::Stubborn => {
                ["Child 1", "Child 2", "Child 3", "Child 4", "Child 5", "Child 6", "Child 7", "Child 8", "Child 9"]
            }
            Family::StubbornFamily => [
                "Family Child 1", "Family Child 2", "Family Child 3", "Family Child 4", "Family Child 5",
                "Family Child 6", "Family Child 7", "Family Child 8", "Family Child 9",
            ],
            Family::Deadbeat => [
                "Deadbeat's Child 1", "Deadbeat's Child 2", "Deadbeat's Child 3", "Deadbeat's Child 4",
                "Deadbeat's Child 5", "Deadbeat's Child 6", "Deadbeat's Child 7", "Deadbeat's Child 8",
                "Deadbeat's Child 9",
            ],
        }
    }

    /// What a child, called `name`, says: at home, and moved out.
    fn texts(self, name: &str) -> (String, String) {
        match self {
            Family::Stubborn => (
                format!(
                    "I'm {name}. Drag me onto an edge and I'll become a pane of my own. Once I've moved out I can \
                     join any tabs that take me, any tab can join me, and I can always move back in with Stubborn."
                ),
                format!(
                    "I'm {name}, and I'm from Stubborn. I've moved out: I can join any tabs that take me, any tab \
                     can join me, and I can always move back in."
                ),
            ),
            Family::StubbornFamily => (
                format!(
                    "I'm {name}. I can leave and become a pane of my own, but I can only ever come back home to \
                     Stubborn Family, and I won't let anything join me unless it's my own sibling."
                ),
                format!(
                    "I'm {name}, and I'm from Stubborn Family. I've moved out, but I can only go back home or \
                     join my siblings, and nothing but my siblings can join me."
                ),
            ),
            Family::Deadbeat => (
                format!(
                    "I'm {name}. Drag me away and I'll become a pane of my own, but then I'll be an abandoned \
                     child: Deadbeat will never take me back."
                ),
                format!(
                    "I'm {name}, and I've been abandoned. Deadbeat won't take my kind, so I can never go back, \
                     though other tabs can still take me."
                ),
            ),
        }
    }
}

/// What Stubborn's soulless child `n` says, wherever it is.
fn soulless_text(n: u8) -> String {
    format!(
        "I'm {}. I have no soul. I can't be a pane. I can still join any tabs that take me, and I can always move \
         back in with Stubborn.",
        SOULLESS[n as usize]
    )
}

// Tab 1 isn't in the layout for now; it's kept for later.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabId {
    Tab1,
    Doc1,
    Doc2,
    Doc3,
    Log,
    Information,
    /// A child of one of the [`Family`] panes, added by its Add Child button, numbered
    /// from 0.
    Child(Family, u8),
    /// A soulless child of Stubborn, added by its Add Soulless Child button, numbered from
    /// 0. Unlike Stubborn's other children it can never become a pane of its own.
    SoullessChild(u8),
    /// Some of Flexible's content, added by its Add Content button, numbered from 0.
    Content(u8),
    /// A text file dropped on the Workspace, opened in a Doc pane: its text, numbered
    /// from 0 as they're opened.
    TextFile(u16),
}

/// How many children each family, or how many content tabs Flexible, can have.
const MANY: u8 = 9;

/// Stubborn's soulless children's titles.
const SOULLESS: [&str; MANY as usize] = [
    "Soulless Child 1", "Soulless Child 2", "Soulless Child 3", "Soulless Child 4", "Soulless Child 5",
    "Soulless Child 6", "Soulless Child 7", "Soulless Child 8", "Soulless Child 9",
];

/// Flexible's content tabs' titles.
const CONTENTS: [&str; MANY as usize] = [
    "Content 1", "Content 2", "Content 3", "Content 4", "Content 5", "Content 6", "Content 7", "Content 8", "Content 9",
];

/// Why Doc 1 stays a tab.
const DOC1_TEXT: &str = "I stay a tab. Like most tabs I leave it to the tabs I'm in (BecomesPane::Inherit, the \
                         default), and the Workspace's tabs don't let their tabs become panes, as their code \
                         shows. So I can be docked into other tabs, but dragged onto an edge I find nowhere to \
                         land. Doc 2, beside me, says otherwise for itself.";

/// Why Doc 2 can become a pane.
const DOC2_TEXT: &str = "I can be a pane. Unlike Doc 1 I don't leave it to the tabs I'm in: I say so for myself \
                         (BecomesPane::On), as the code below shows, so it doesn't matter that the Workspace's \
                         tabs don't let theirs. Drag me onto any pane's edge, or the window's, and I'll become a \
                         pane of my own, and wherever I go I keep saying so.";

/// What Stubborn's tabs show while it has no children.
const STUBBORN_TEXT: &str = "You can't dock anything here but my own children. You might be able to manipulate my \
                             neighbors, but you can't drag me anywhere.";

#[allow(dead_code)]
impl TabId {
    /// Every tab but the children and Flexible's content, which are made as they're added.
    pub const ALL: [TabId; 6] =
        [TabId::Tab1, TabId::Doc1, TabId::Doc2, TabId::Doc3, TabId::Log, TabId::Information];
}

impl Tab for TabId {
    fn title(self) -> &'static str {
        match self {
            TabId::Tab1 => "Tab 1",
            TabId::Doc1 => "Doc 1: Stays a Tab",
            TabId::Doc2 => "Doc 2: Can Be a Pane",
            TabId::Doc3 => "Immovable Tab",
            TabId::Log => "Log",
            TabId::Information => "Information",
            TabId::Child(family, n) => family.titles()[n as usize],
            TabId::SoullessChild(n) => SOULLESS[n as usize],
            TabId::Content(n) => CONTENTS[n as usize],
            TabId::TextFile(n) => text_file(n).0,
        }
    }

    /// Tab 1's label also shows its slider's value; the others show their title.
    fn label(self) -> View {
        match self {
            TabId::Tab1 => {
                let Tab1Level(level) = use_context::<Tab1Level>();
                view! {
                    (self.title())
                    span(class="tab-badge") { (level.get()) }
                }
            }
            _ => self.title().into(),
        }
    }

    /// Tab 1 is a tool, the Docs documents, the Log and Information outputs, and Flexible's
    /// content the only kind its tabs take. A child's kind is its family's, at home or
    /// moved out; a soulless child is always one of Stubborn's at home, as it never has a
    /// pane of its own to move out to.
    fn kind(self) -> &'static str {
        match self {
            TabId::Tab1 => "tool",
            TabId::Doc1 | TabId::Doc2 | TabId::Doc3 | TabId::TextFile(_) => "document",
            TabId::Log | TabId::Information => "output",
            TabId::Child(family, n) => family.kinds()[AwayChildren::has(family, n) as usize],
            TabId::SoullessChild(_) => Family::Stubborn.kinds()[0],
            TabId::Content(_) => "content",
        }
    }

    /// Only tabs naming Stubborn Family's children's kinds take them: its own.
    fn listed_only(self) -> bool {
        matches!(self, TabId::Child(Family::StubbornFamily, _))
    }

    /// Doc 2 can become a pane of its own, though the Workspace's tabs don't let theirs,
    /// and Doc 1 beside it can't; Stubborn's soulless children can't, though its other
    /// children can. Doc 1, and every other tab, goes by the tabs it's in.
    // example:start becomes-pane
    fn becomes_pane(self) -> BecomesPane {
        match self {
            TabId::Doc2 => BecomesPane::On,
            TabId::SoullessChild(_) => BecomesPane::Off,
            _ => BecomesPane::Inherit,
        }
    }
    // example:end becomes-pane

    /// The Immovable Tab (Doc 3) and Information can't be dragged.
    fn movable(self) -> bool {
        !matches!(self, TabId::Doc3 | TabId::Information)
    }

    fn content(self) -> View {
        match self {
            TabId::Tab1 => {
                let Tab1Level(level) = use_context::<Tab1Level>();
                let log = use_context::<ActionLog>();
                let tooltip = format!("Log the slider's value like this:\n\n{}", example(SOURCE, "tab1-slider"));
                // example:start tab1-slider
                view! {
                    div(class="tab-body slider-panel") {
                        div(class="slider-box", title=tooltip) {
                            Slider(
                                value=level,
                                orientation=Orientation::Vertical,
                                label="Level",
                                on_change=Rc::new(move |v| log.record(&format!("Tab 1 slider: {v}"))),
                            )
                            span(class="slider-value") { (level.get()) }
                        }
                    }
                }
                // example:end tab1-slider
            }
            // Why it can't become a pane, with the Workspace's tabs' code that says so.
            TabId::Doc1 => view! {
                div(class="tab-body info-panel") {
                    h1 { "Hello, world!" }
                    p { "Drag a tab onto another pane to dock it there." }
                    p { (DOC1_TEXT) }
                    (code_block(example(SOURCE, "workspace-tabs")))
                    p { "The Workspace's tabs are smaller, take any kind of tab except Flexible's (yeah, right), and stay open with no tabs. Whether they take any tabs at all is set in View \u{2192} Workspace Allows Docking." }
                }
            },
            // Every action recorded, newest at the bottom.
            TabId::Log => {
                let log = use_context::<ActionLog>();
                view! {
                    Console(
                        text=log.text,
                        scroll=Orientation::Vertical,
                        placeholder="Nothing yet: move a slider to log it.",
                    )
                }
            }
            // Why it can become a pane, with its own code that says so.
            TabId::Doc2 => view! {
                div(class="tab-body info-panel") {
                    p { (DOC2_TEXT) }
                    (code_block(example(SOURCE, "becomes-pane")))
                    p { "The small tabs belong to the Workspace pane's tabs, not to me: move me elsewhere and I look like any other tab." }
                }
            },
            // How the Info pane is set up, with the code that does it.
            TabId::Information => view! {
                div(class="tab-body info-panel") {
                    p { "How the Info pane is set up:" }
                    ul {
                        li { "Its one component is tabs: the Log and this tab, Information." }
                        li { "Its name bar shows the tabs' name, \u{201c}Info Tabs in the Info Pane\u{201d}, in place of the pane's own, \u{201c}Info\u{201d}." }
                        li { "With one tab left, the bar shows that tab's title instead, and the tab strip hides." }
                        li { "Its tabs take any kind of tab, and the pane stays when they're all gone." }
                        li { "This tab can't be dragged, so it always stays here." }
                    }
                    (code_block(example(SOURCE, "info-pane")))
                }
            },
            TabId::Doc3 => view! {
                div(class="tab-body") {
                    p { "This Tab has been made immovable" }
                }
            },
            // At home it can add a sibling; moved out, it says where it's from.
            TabId::Child(family, n) => {
                let AwayChildren(away) = use_context::<AwayChildren>();
                let (home, from) = family.texts(self.title());
                let shown = move || {
                    let (home, from) = (home.clone(), from.clone());
                    if away.with(|away| away.contains(&(family, n))) {
                        view! { p { (from) } }
                    } else {
                        view! {
                            p { (home) }
                            AddTab(label="Add Sibling", pane=family.pane(), tab=family.child())
                        }
                    }
                };
                view! {
                    div(class="tab-body tab-with-button") {
                        (shown())
                    }
                }
            }
            // Like Stubborn's other children at home, but it can't become a pane of its own.
            TabId::SoullessChild(n) => {
                let text = soulless_text(n);
                view! {
                    div(class="tab-body tab-with-button") {
                        p { (text) }
                        AddTab(label="Add Sibling", pane=Family::Stubborn.pane(), tab=TabId::SoullessChild)
                    }
                }
            }
            TabId::TextFile(n) => {
                let text = text_file(n).1.to_string();
                view! {
                    div(class="tab-body text-file") {
                        pre { (text) }
                    }
                }
            }
            // Flexible's tabs take this kind of tab and no other, and Workspace's refuse it.
            TabId::Content(_) => view! {
                div(class="tab-body tab-with-button") {
                    p { "This is the only content allowed here." }
                    p { "Workspace doesn't like that and won't accept my children either." }
                    AddTab(label="Add More Content", pane="flexible", tab=TabId::Content)
                }
            },
        }
    }
}

/// The first of `tab(0)`, `tab(1)` and so on that isn't open: Flexible's next content, say.
/// Tracks the layout.
pub fn next_tab(layout: DockLayout<TabId>, tab: fn(u8) -> TabId) -> Option<TabId> {
    (0..MANY).map(tab).find(|&tab| !layout.is_open(tab))
}

/// A button, labelled `label`, adding the first of `tab(0)`, `tab(1)` and so on that
/// isn't open to the tabs of the pane with the id `pane`: a family's children, say, or
/// Flexible's content. Greyed out once they all are.
#[component(inline_props)]
fn AddTab(label: &'static str, pane: &'static str, tab: fn(u8) -> TabId) -> View {
    let layout = use_context::<DockLayout<TabId>>();
    let next = move || next_tab(layout, tab);
    view! {
        button(
            class="add-tab",
            disabled=next().is_none(),
            on:click=move |_| {
                if let Some(tab) = next() {
                    layout.add_tab(pane, tab);
                }
            },
        ) { (label) }
    }
}

/// The panes the View menu lists, as (`Pane::id`, menu label), in order.
pub const PANES: [(&str, &str); 9] = [
    ("stuff", "Stuff"),
    ("workspace", "Workspace"),
    ("info", "Info"),
    ("right", "Right Pane"),
    ("test", "Test"),
    ("stubborn", "Stubborn"),
    ("family", "Stubborn Family"),
    ("deadbeat", "Deadbeat"),
    ("flexible", "Flexible"),
];

/// A family pane's toolbar: its Add Child button, and Stubborn's Add Soulless Child. Each
/// family's is on a different side.
fn add_child_bar(family: Family) -> View {
    let soulless = (family == Family::Stubborn).then(|| {
        view! { AddTab(label="Add Soulless Child", pane=family.pane(), tab=TabId::SoullessChild) }
    });
    view! {
        AddTab(label="Add Child", pane=family.pane(), tab=family.child())
        (soulless)
    }
}

/// A family's tabs: empty, showing `texts` in the middle and no tab strip, staying when
/// empty. Their children can become panes of their own, and are
/// marked moved out ([`AwayChildren`]) when they leave, and home when they join.
fn family_tabs(family: Family, name: &'static str, texts: &'static [&'static str]) -> Tabs<TabId> {
    let AwayChildren(away) = use_context::<AwayChildren>();
    Tabs::new([])
        .name(name)
        .description(texts[0])
        .empty_view(move || {
            let texts = texts.iter().map(|&text| view! { p { (text) } }).collect::<Vec<_>>();
            view! { div(class="empty-with-button") { (texts) } }
        })
        .tabs_become_panes(true)
        .on_tab_left(move |tab, went| {
            if let TabId::Child(of, n) = tab {
                if of == family {
                    away.update(|away| {
                        away.retain(|&child| child != (of, n));
                        if went != Went::Closed {
                            away.push((of, n));
                        }
                    });
                }
            }
        })
        .on_tab_joined(move |tab| {
            if let TabId::Child(of, n) = tab {
                away.update(|away| away.retain(|&child| child != (of, n)));
            }
        })
        .close_when_empty(false)
}

/// The starting layout: Stuff | (Workspace over Info) | (Tools over Test) | (Stubborn over
/// Stubborn Family over Deadbeat) | Flexible. Workspace holds Doc 1, Doc 2 and the
/// Immovable Tab (Doc 3) in its tabs, Info the Log and Information tabs; Stuff, Tools and
/// Test start with empty tabs, each showing its description or name in the middle, with
/// tooltips describing them. The three families start with no children, each with an Add
/// Child button in a toolbar, each on a different side; Flexible's tabs start empty too,
/// taking only its own content, with an Add Content button in a toolbar on the fourth.
/// The View menu shows and hides the panes. Call it where the View menu's switches and the
/// [`ActionLog`] are in context: the panes read them.
pub fn default_layout() -> DockTree<TabId> {
    let WorkspaceDocking(workspace_docking) = use_context::<WorkspaceDocking>();
    let RightPaneLoneTab(right_lone_tab) = use_context::<RightPaneLoneTab>();
    let LayoutSlot(layout) = use_context::<LayoutSlot>();
    let FlexibleMenu(flexible_menu) = use_context::<FlexibleMenu>();
    let log = use_context::<ActionLog>();
    // Its tabs start empty, showing their description in the middle, and take any tab.
    // While empty, its tooltip explains its rule, with the code below.
    let stuff_tip = format!(
        "How I keep my place against the window:\n\n{}\n\n\
         Each closure is asked about each of my sides (beside == Beside::Pane) and each window \
         edge I touch (beside == Beside::Window), with the window edges I touch where I am now \
         (at), and refuses a drop where it returns true: refuse_panes for panes dragged by their \
         name bars, refuse_tabs for tabs.\n\n\
         - Left and right: no pane may come between me and the window, so both my side and the \
         window's edge are refused, but only while I touch that edge. Move me into the middle and \
         panes can go either side.\n\
         - Bottom: while I'm anchored to the window's bottom, nothing goes just below me, pane or \
         tab, but the window's own bottom edge is left open (Beside::Window isn't refused), so \
         something can still go along it, under everything.\n\
         - Top: anything goes.\n\n\
         To apply it to another pane, give it the same closures. Drop the at.touches(edge) test \
         to refuse a side wherever the pane is, or the beside == Beside::Pane test to refuse the \
         window's edge too.",
        example(SOURCE, "stuff-edges"),
    );
    let stuff = Pane::new()
        .id("stuff")
        .name("Stuff")
        .name_tooltip("Stuff: a pane for anything. Its name hides while tabs are docked here.")
        // Panes moved by their name bars can't come between it and the window's left or
        // right edge, wherever it's moved to. While it's against the window's bottom,
        // nothing goes just below it, pane or tab, though either can go along the
        // window's bottom edge, under everything.
        // example:start stuff-edges
        .refuse_panes(|edge, at, beside| match edge {
            Edge::Left | Edge::Right => at.touches(edge),
            Edge::Bottom => at.touches(edge) && beside == Beside::Pane,
            Edge::Top => false,
        })
        .refuse_tabs(|edge, at, beside| edge == Edge::Bottom && at.touches(edge) && beside == Beside::Pane)
        // example:end stuff-edges
        .hide_name_when_filled(true);
    let tabbed_stuff = Tabs::new([])
        .name("Tabbed Stuff")
        .description(
            "You can drag a pane above me, you can drag a pane to the right of me, but you can't drag any pane \
             between me and the window's left or right edge. You can't dock anything below me if I'm anchored to \
             the bottom, unless you dock it to the bottom edge of the window and not me. You can drag me anywhere \
             and I might be a little more flexible, and you can drag my children where you like.",
        )
        .empty_tooltip(stuff_tip)
        .close_when_empty(false);
    let workspace = Pane::new()
        .id("workspace")
        .name("Workspace")
        .name_tooltip(
            "Workspace: for documents. Its tabs take any kind of tab except tools and Flexible's content, and are \
             smaller. Drop .txt files on it to open them.",
        )
        // Text files dragged in from outside the window open in Doc panes of their own
        // beside it, in place of the window's refusal. Files that can't be text, by their
        // types while they're dragged, it refuses; others dropped with text files it skips.
        .file_drop(
            FileDrop::new(move |files| open_text_files(files, layout, log))
                .accepts(|dragged| dragged.any(|mime| mime == "text/plain"))
                .hint("Drop to open each .txt file in a Doc pane of its own")
                .refusal("The Workspace only opens .txt files."),
        );
    // Smaller tabs come from `.compact-tabs` in styles.css.
    // example:start workspace-tabs
    // No .tabs_become_panes(true), so tabs that inherit
    // can't become panes of their own here.
    let documents = Tabs::new([TabId::Doc1, TabId::Doc2, TabId::Doc3])
        .name("Documents")
        .class("compact-tabs")
        .docks_with(Docking::Except(&["tool", "content"]))
        .allow_docking(move || workspace_docking.get())
        .close_when_empty(false);
    // example:end workspace-tabs
    // Its name bar shows its tabs' name, "Info Tabs in the Info Pane", in place of
    // "Info", or the title of a lone tab, such as "Log" if Information were closed.
    // example:start info-pane
    let info = Pane::new()
        .id("info")
        .name("Info")
        .name_tooltip("Where the app's actions are shown, newest at the bottom.")
        .show_component_name(true);
    let info_tabs = Tabs::new([TabId::Log, TabId::Information])
        .name("Info Tabs in the Info Pane")
        .name_from_lone_tab(true)
        .hide_lone_tab(true)
        .close_when_empty(false);
    // example:end info-pane
    // Empty tabs, so the pane keeps its settings while it has no tabs.
    // No name of its own, and it doesn't show its tabs', so it has no name bar.
    let right = Pane::new().id("right").tooltip("A pane with no name of its own. It takes any kind of tab.");
    let tools = Tabs::new([])
        .name("Tools")
        .description("You can dock anything here and I don't care for my title bar.")
        .hide_lone_tab(move || !right_lone_tab.get())
        .close_when_empty(false);
    // Its tabs take only its children, though tabs and panes can still go beside it, on its
    // edges, except above it, and it can't be moved. While empty, its tooltip explains
    // the rule, with the code below.
    let stubborn_tip = format!(
        "Nothing can go above me, neither a pane nor a tab:\n\n{}\n\n\
         Each closure is asked about each of my sides, and each window edge I touch, and refuses \
         a drop where it returns true: refuse_panes for panes dragged by their name bars, \
         refuse_tabs for tabs. It's also told which window edges I touch, and whether it's asked \
         about my side or the window's edge; mine ignore both, as _. So my top arrow shows for \
         neither.\n\n\
         I touch the top of the window, so the window's top arrow goes too: anything put along \
         there would be above me. Adding && beside == Beside::Pane would keep the window's.",
        example(SOURCE, "stubborn-top"),
    );
    let stubborn = Pane::new()
        .id("stubborn")
        .name("Stubborn")
        .name_tooltip("Stubborn: it takes only its own children, and it won't move.")
        .empty_tooltip(stubborn_tip)
        // example:start stubborn-top
        .refuse_panes(|edge, _, _| edge == Edge::Top)
        .refuse_tabs(|edge, _, _| edge == Edge::Top)
        // example:end stubborn-top
        .toolbar(Edge::Top, || add_child_bar(Family::Stubborn))
        .movable(false);
    // Its children, at home or moved out, are the only tabs it takes. Moved out, they can go
    // anywhere that takes them, back home included, and their own panes take any tab, going
    // by "Moved Out" once another joins. With none, it shows its text, and no tab strip. Its
    // toolbar, on top, adds them.
    let stubborn_tabs = family_tabs(Family::Stubborn, "Stubborn Tabs", &[
        STUBBORN_TEXT,
        "I will let my children flock the nest and become new panes. Once they've moved out they can go \
         anywhere, including back home with me, and they'll let any tab dock with them.",
    ])
    .docks_with(Docking::Only(Family::Stubborn.kinds()))
    .new_panes(|_, tabs| tabs.name("Moved Out").docks_with(Docking::Any));
    // Its children can only ever be among its tabs, or in panes of their own: no other tabs
    // name their kinds, which only tabs naming them take. Their panes take only siblings,
    // going by "Moved Out" once one joins.
    let family = Pane::new()
        .id("family")
        .name("Stubborn Family")
        .name_tooltip("Stubborn Family: its children can leave, but only ever come back home.")
        .toolbar(Edge::Left, || add_child_bar(Family::StubbornFamily));
    let stubborn_family_tabs = family_tabs(Family::StubbornFamily, "Stubborn Family Tabs", &[
        "My children can leave and become panes of their own, but they can only come back home, and they won't \
         let anything dock with them unless it's their own sibling.",
    ])
    .docks_with(Docking::Only(Family::StubbornFamily.kinds()))
    .new_panes(|_, tabs| tabs.name("Moved Out"));
    // Its tabs take nothing: its children become abandoned children as they leave, and can
    // never come back.
    let deadbeat = Pane::new()
        .id("deadbeat")
        .name("Deadbeat")
        .name_tooltip("Deadbeat: its children can leave, but never come back.")
        .toolbar(Edge::Bottom, || add_child_bar(Family::Deadbeat));
    let deadbeat_tabs = family_tabs(Family::Deadbeat, "Deadbeat Tabs", &[
        "My children can leave, but when they do they become a kind I won't take. They can never come back.",
    ])
    .allow_docking(false)
    .refusal("Deadbeat won't take that, least of all an abandoned child.");
    // At the bottom of the right-hand column. Its tabs start empty, showing their name in the
    // middle, and take any tab.
    let test = Pane::new().id("test").name("Test").name_tooltip("Test: a pane for trying things out.");
    // Its tabs hide the pane's name bar while they hold a tab.
    let test_tabs = Tabs::new([])
        .name("You can dock any tab here, and when you do so the Title Bar will disappear.")
        .hide_pane_name(|tabs: &[TabId]| !tabs.is_empty())
        .close_when_empty(false);
    // Down the whole right side. It can be moved anywhere and anything can go beside it,
    // but its tabs take only its own content, added by the Add Content button in its toolbar.
    // With none, it shows its text, and no tab strip.
    let flexible = Pane::new()
        .id("flexible")
        .name("Flexible, but not on Content")
        .name_tooltip("Flexible: move it anywhere, put anything beside it, but it takes only its own content.")
        // A toolbar down its right side, with its Add Content button.
        .toolbar(Edge::Right, || view! { AddTab(label="Add Content", pane="flexible", tab=TabId::Content) })
        // Right-clicked, it opens its context menu (in app.rs) where the pointer is.
        .on_context_menu(move |x, y| flexible_menu.set(Some((x, y))));
    let flexible_tabs = Tabs::new([])
        .name("Flexible Content")
        .description("Only my own content goes here.")
        .empty_view(|| {
            view! {
                div(class="empty-with-button") {
                    p { "Only my own content goes here." }
                }
            }
        })
        .docks_with(Docking::Only(&["content"]))
        // Any other tab dragged over its middle is told so, with a "no" pointer.
        .refusal("Flexible won't take that: only its own content goes here.")
        .close_when_empty(false);
    DockTree::row([
        (1.0, DockTree::tabs(stuff, tabbed_stuff)),
        (
            3.0,
            DockTree::column([(3.0, DockTree::tabs(workspace, documents)), (1.0, DockTree::tabs(info, info_tabs))]),
        ),
        (1.2, DockTree::column([(1.0, DockTree::tabs(right, tools)), (1.0, DockTree::tabs(test, test_tabs))])),
        (
            1.2,
            DockTree::column([
                (1.0, DockTree::tabs(stubborn, stubborn_tabs)),
                (1.0, DockTree::tabs(family, stubborn_family_tabs)),
                (1.0, DockTree::tabs(deadbeat, deadbeat_tabs)),
            ]),
        ),
        (1.0, DockTree::tabs(flexible, flexible_tabs)),
    ])
}
