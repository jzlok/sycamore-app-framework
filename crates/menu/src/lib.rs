//! A menu bar of drop-down menus. The app describes the menus and what each item
//! does:
//!
//! ```ignore
//! view! {
//!     MenuBar(menus=vec![
//!         Menu::new("File", [
//!             MenuItem::disabled("Open"),
//!             MenuItem::separator(),
//!             MenuItem::new("Quit", quit),
//!         ]),
//!     ])
//! }
//! ```
//!
//! An open menu closes when an item is picked, when its button in the bar is
//! clicked again, or when anything outside the menu bar is clicked. To keep it
//! open on outside clicks, enable this crate's `sticky-menus` feature:
//!
//! ```toml
//! menu = { path = "crates/menu", features = ["sticky-menus"] }
//! ```
//!
//! Styles are in `menu.css`, next to this crate's `Cargo.toml`.

use std::rc::Rc;

use sycamore::prelude::*;

/// One drop-down menu: a label in the bar and the items under it.
#[derive(Clone)]
pub struct Menu {
    label: &'static str,
    items: Vec<MenuItem>,
}

impl Menu {
    pub fn new(label: &'static str, items: impl IntoIterator<Item = MenuItem>) -> Self {
        Self {
            label,
            items: items.into_iter().collect(),
        }
    }
}

/// One entry in a drop-down menu: an item, a divider line between items, or free-form
/// content.
///
/// An item shows text, or any view you build for it (an icon and a label, two lines,
/// a colour swatch…), passed as a closure since the drop-down is rebuilt each time
/// it opens:
///
/// ```ignore
/// MenuItem::new("Save", save)
/// MenuItem::new(move || view! { span(class="icon") { "💾" } "Save" }, save)
/// ```
///
/// Items can carry a tooltip, and a different one for while they're greyed out:
///
/// ```ignore
/// MenuItem::new("Save", save)
///     .enabled_when(move || has_changes.get())
///     .tooltip("Save your changes")
///     .disabled_tooltip(move || format!("Nothing to save in {}", file_name.get_clone()))
/// ```
#[derive(Clone)]
pub struct MenuItem(Entry);

#[derive(Clone)]
enum Entry {
    Item(Item),
    Separator,
    Custom(Content),
}

#[derive(Clone)]
struct Item {
    content: Content,
    /// Items without an action are always greyed out.
    action: Option<Rc<dyn Fn()>>,
    enabled: Option<Rc<dyn Fn() -> bool>>,
    checked: Option<Rc<dyn Fn() -> bool>>,
    tooltip: Option<Text>,
    disabled_tooltip: Option<Text>,
}

impl Item {
    fn is_enabled(&self) -> bool {
        self.action.is_some() && self.enabled.as_ref().map_or(true, |enabled| enabled())
    }

    /// The tooltip to show now: the greyed-out one while greyed out (if there is one).
    fn current_tooltip(&self) -> String {
        let text = if self.is_enabled() {
            self.tooltip.as_ref()
        } else {
            self.disabled_tooltip.as_ref().or(self.tooltip.as_ref())
        };
        text.map(|text| text()).unwrap_or_default()
    }
}

/// What a menu entry shows, built each time the menu opens.
type Content = Rc<dyn Fn() -> View>;

/// What a menu item shows: a `&'static str` or `String`, or a closure that builds any
/// view (it can read signals, and the item follows them).
pub trait IntoContent {
    fn into_content(self) -> Content;
}

impl IntoContent for &'static str {
    fn into_content(self) -> Content {
        Rc::new(move || view! { (self) })
    }
}

impl IntoContent for String {
    fn into_content(self) -> Content {
        Rc::new(move || {
            let text = self.clone();
            view! { (text) }
        })
    }
}

impl<F: Fn() -> View + 'static> IntoContent for F {
    fn into_content(self) -> Content {
        Rc::new(self)
    }
}

/// Tooltip text, worked out each time it's shown, so it can change as the app runs.
type Text = Rc<dyn Fn() -> String>;

/// Text for a tooltip: a fixed `&'static str` or `String`, or a closure returning a
/// `String` for text that changes (it can read signals).
pub trait IntoText {
    fn into_text(self) -> Text;
}

impl IntoText for &'static str {
    fn into_text(self) -> Text {
        Rc::new(move || self.to_string())
    }
}

impl IntoText for String {
    fn into_text(self) -> Text {
        Rc::new(move || self.clone())
    }
}

impl<F: Fn() -> String + 'static> IntoText for F {
    fn into_text(self) -> Text {
        Rc::new(self)
    }
}

impl MenuItem {
    pub fn new(content: impl IntoContent, action: impl Fn() + 'static) -> Self {
        Self::item(content.into_content(), Some(Rc::new(action)))
    }

    /// An item that's always greyed out.
    pub fn disabled(content: impl IntoContent) -> Self {
        Self::item(content.into_content(), None)
    }

    /// A horizontal line, to divide a menu's items into groups.
    pub fn separator() -> Self {
        Self(Entry::Separator)
    }

    /// Free-form content that isn't an item: a heading, a note, or controls of its own
    /// (an input, a slider…). It isn't clickable as a whole, and clicking inside it
    /// leaves the menu open. Item settings such as tooltips don't apply to it.
    pub fn custom(content: impl Fn() -> View + 'static) -> Self {
        Self(Entry::Custom(Rc::new(content)))
    }

    fn item(content: Content, action: Option<Rc<dyn Fn()>>) -> Self {
        Self(Entry::Item(Item {
            content,
            action,
            enabled: None,
            checked: None,
            tooltip: None,
            disabled_tooltip: None,
        }))
    }

    /// Greys the item out whenever `enabled` returns false. It's checked while the
    /// menu is open, so it can read signals and the item follows them.
    pub fn enabled_when(mut self, enabled: impl Fn() -> bool + 'static) -> Self {
        if let Entry::Item(item) = &mut self.0 {
            item.enabled = Some(Rc::new(enabled));
        }
        self
    }

    /// Gives the item a checkmark, shown whenever `checked` returns true. It's checked
    /// while the menu is open, so it can read signals and the mark follows them.
    /// Clicking the item runs its action as usual: that's where to flip the state.
    pub fn checked_when(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        if let Entry::Item(item) = &mut self.0 {
            item.checked = Some(Rc::new(checked));
        }
        self
    }

    /// What the item does, shown when the pointer rests on it.
    pub fn tooltip(mut self, text: impl IntoText) -> Self {
        if let Entry::Item(item) = &mut self.0 {
            item.tooltip = Some(text.into_text());
        }
        self
    }

    /// Shown instead of [`tooltip`](Self::tooltip) while the item is greyed out, say to
    /// explain why.
    pub fn disabled_tooltip(mut self, text: impl IntoText) -> Self {
        if let Entry::Item(item) = &mut self.0 {
            item.disabled_tooltip = Some(text.into_text());
        }
        self
    }
}

#[component(inline_props)]
pub fn MenuBar(menus: Vec<Menu>) -> View {
    let open_menu = create_signal(None::<usize>);
    let bar_ref = create_node_ref();
    #[cfg(not(feature = "sticky-menus"))]
    dismiss_on_outside_click(bar_ref, open_menu);

    let menus: Vec<View> = menus
        .into_iter()
        .enumerate()
        .map(|(id, m)| menu(open_menu, id, m))
        .collect();

    view! {
        nav(class="menu-bar", r#ref=bar_ref) { (menus) }
    }
}

/// Closes the open menu whenever the pointer goes down outside the menu bar.
#[cfg(not(feature = "sticky-menus"))]
fn dismiss_on_outside_click(bar_ref: NodeRef, open_menu: Signal<Option<usize>>) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let listener = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
        if open_menu.get_untracked().is_none() {
            return;
        }
        let target = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
        let inside = bar_ref.try_get().is_some_and(|bar| bar.contains(target.as_ref()));
        if !inside {
            open_menu.set(None);
        }
    });

    // Listen in the capture phase, so it still fires for elements that stop the
    // event propagating (such as a dock tab's close button).
    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(true);
    let document = document();
    let _ = document.add_event_listener_with_callback_and_add_event_listener_options(
        "pointerdown",
        listener.as_ref().unchecked_ref(),
        &options,
    );
    on_cleanup(move || {
        let _ = document.remove_event_listener_with_callback_and_bool(
            "pointerdown",
            listener.as_ref().unchecked_ref(),
            true,
        );
    });
}

fn menu(open_menu: Signal<Option<usize>>, id: usize, menu: Menu) -> View {
    let is_open = move || open_menu.get() == Some(id);
    let items = menu.items;

    view! {
        div(class="menu") {
            button(
                class=if is_open() { "menu-button open" } else { "menu-button" },
                on:click=move |_| {
                    open_menu.set(if open_menu.get() == Some(id) { None } else { Some(id) });
                },
            ) { (menu.label) }
            (if is_open() {
                // If any item can be checked, every item gets a checkmark column, so
                // the labels line up.
                let check_column = items
                    .iter()
                    .any(|MenuItem(entry)| matches!(entry, Entry::Item(Item { checked: Some(_), .. })));
                let buttons: Vec<View> = items
                    .iter()
                    .cloned()
                    .map(|MenuItem(entry)| match entry {
                        Entry::Item(item) => item_button(item, open_menu, check_column),
                        Entry::Separator => view! { div(class="menu-separator", role="separator") },
                        Entry::Custom(content) => view! { div(class="menu-custom") { (content()) } },
                    })
                    .collect();
                view! {
                    div(class="menu-dropdown") { (buttons) }
                }
            } else {
                View::new()
            })
        }
    }
}

fn item_button(item: Item, open_menu: Signal<Option<usize>>, check_column: bool) -> View {
    let content = item.content.clone();
    let item = Rc::new(item);
    let on_click = {
        let item = item.clone();
        move |_| {
            if !item.is_enabled() {
                return;
            }
            open_menu.set(None);
            if let Some(action) = &item.action {
                action();
            }
        }
    };
    let (for_disabled, for_title) = (item.clone(), item.clone());
    let disabled = move || (!for_disabled.is_enabled()).to_string();
    let title = move || for_title.current_tooltip();

    // Greyed-out items use aria-disabled rather than `disabled`: browsers don't show
    // tooltips on disabled buttons, and here they explain why.
    match item.checked.clone() {
        Some(checked) => {
            let is_checked = checked.clone();
            view! {
                button(
                    role="menuitemcheckbox",
                    aria-checked=move || checked().to_string(),
                    aria-disabled=disabled,
                    title=title,
                    on:click=on_click,
                ) {
                    span(class="menu-check", aria-hidden="true") { (if is_checked() { "\u{2713}" } else { "" }) }
                    (content())
                }
            }
        }
        None => view! {
            button(aria-disabled=disabled, title=title, on:click=on_click) {
                (if check_column { view! { span(class="menu-check", aria-hidden="true") } } else { View::new() })
                (content())
            }
        },
    }
}
