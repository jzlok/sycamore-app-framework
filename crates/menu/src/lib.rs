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
//! A [`ContextMenu`] holds the same items, opened where the pointer is, say on a right
//! click:
//!
//! ```ignore
//! let at = create_signal(None);
//! view! {
//!     div(on:contextmenu=move |e: MouseEvent| {
//!         e.prevent_default();
//!         at.set(Some((e.client_x() as f64, e.client_y() as f64)));
//!     })
//!     ContextMenu(at=at, items=vec![MenuItem::new("Copy", copy)])
//! }
//! ```
//!
//! Menus stay inside the window: a drop-down that would go past its right edge lines
//! up with its button's right instead, and one too tall scrolls; a context menu that
//! would go past an edge opens on the other side of the pointer.
//!
//! Styles are in `menu.css`, next to this crate's `Cargo.toml`.

use std::rc::Rc;

use sycamore::prelude::*;
use wasm_bindgen::JsCast;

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
                let buttons = item_views(&items, Rc::new(move || open_menu.set(None)));
                view! { Dropdown(buttons=buttons) }
            } else {
                View::new()
            })
        }
    }
}

/// A menu's items, drawn, each picked item calling `close` before its action.
fn item_views(items: &[MenuItem], close: Rc<dyn Fn()>) -> Vec<View> {
    // If any item can be checked, every item gets a checkmark column, so the labels
    // line up.
    let check_column =
        items.iter().any(|MenuItem(entry)| matches!(entry, Entry::Item(Item { checked: Some(_), .. })));
    items
        .iter()
        .cloned()
        .map(|MenuItem(entry)| match entry {
            Entry::Item(item) => item_button(item, close.clone(), check_column),
            Entry::Separator => view! { div(class="menu-separator", role="separator") },
            Entry::Custom(content) => view! { div(class="menu-custom") { (content()) } },
        })
        .collect()
}

/// A menu bar's drop-down, under its button: once shown, it's moved to stay inside the
/// window.
#[component(inline_props)]
fn Dropdown(buttons: Vec<View>) -> View {
    let node = create_node_ref();
    on_mount(move || fit_dropdown(node));
    view! { div(class="menu-dropdown", r#ref=node) { (buttons) } }
}

/// A menu opened where the pointer was, at `at` (in window coordinates), with `items`;
/// closed again (`at` set to `None`) when an item is picked, the pointer goes down
/// outside it, or Escape is pressed. It opens on the other side of the pointer from
/// any window edge it would otherwise go past.
#[component(inline_props)]
pub fn ContextMenu(at: Signal<Option<(f64, f64)>>, items: Vec<MenuItem>) -> View {
    view! {
        (match at.get() {
            Some((x, y)) => {
                let buttons = item_views(&items, Rc::new(move || at.set(None)));
                view! { ContextMenuAt(x=x, y=y, at=at, buttons=buttons) }
            }
            None => View::new(),
        })
    }
}

#[component(inline_props)]
fn ContextMenuAt(x: f64, y: f64, at: Signal<Option<(f64, f64)>>, buttons: Vec<View>) -> View {
    let node = create_node_ref();
    on_mount(move || fit_context_menu(node, x, y));
    dismiss_outside(node, move || at.set(None));
    // Hidden until it's placed, so it never shows where it doesn't fit.
    view! {
        div(class="menu-dropdown context-menu", role="menu", r#ref=node, style="visibility: hidden;") { (buttons) }
    }
}

/// Calls `close` when the pointer goes down outside `node`, or Escape is pressed, while
/// the current component lives.
fn dismiss_outside(node: NodeRef, close: impl Fn() + 'static) {
    use wasm_bindgen::closure::Closure;

    let close = Rc::new(close);
    let on_close = close.clone();
    let pointer = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
        let target = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
        if !node.try_get().is_some_and(|menu| menu.contains(target.as_ref())) {
            on_close();
        }
    });
    let key = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" {
            close();
        }
    });
    let document = document();
    // In the capture phase, so it fires for elements that stop the event propagating.
    let _ = document.add_event_listener_with_callback_and_bool("pointerdown", pointer.as_ref().unchecked_ref(), true);
    let _ = document.add_event_listener_with_callback("keydown", key.as_ref().unchecked_ref());
    on_cleanup(move || {
        let _ =
            document.remove_event_listener_with_callback_and_bool("pointerdown", pointer.as_ref().unchecked_ref(), true);
        let _ = document.remove_event_listener_with_callback("keydown", key.as_ref().unchecked_ref());
    });
}

/// The window's size, in CSS pixels.
fn window_size() -> (f64, f64) {
    let window = web_sys::window().expect("no window");
    let size = |value: Result<wasm_bindgen::JsValue, _>| value.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    (size(window.inner_width()), size(window.inner_height()))
}

/// Where a menu `size` long starts, opened from `at` along a side of the window `room`
/// long: at `at`, or ending there if it would go past the far end, kept inside the
/// window either way as far as it fits.
fn place(at: f64, size: f64, room: f64) -> f64 {
    let start = if at + size <= room { at } else { at - size };
    start.min(room - size).max(0.0)
}

/// Keeps a menu bar's drop-down inside the window: lined up with its button's right if it
/// would go past the window's right edge (and no further left than the window's), and
/// scrolling if it's too tall to fit below the bar.
fn fit_dropdown(node: NodeRef) {
    let Some(menu) = node.try_get().and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
    let (width, height) = window_size();
    let rect = menu.get_bounding_client_rect();
    let style = menu.style();
    if let Some(button) = menu.parent_element().filter(|_| rect.right() > width) {
        // The drop-down's left is measured from its button's: it ends at the button's right.
        let button = button.get_bounding_client_rect();
        let left = place(button.right(), rect.width(), width);
        let _ = style.set_property("left", &format!("{}px", left - button.left()));
    }
    if rect.bottom() > height {
        let _ = style.set_property("max-height", &format!("{}px", (height - rect.top() - 4.0).max(40.0)));
        let _ = style.set_property("overflow-y", "auto");
    }
}

/// Puts a context menu at the pointer, `(x, y)`, or on the other side of it from any
/// window edge it would go past, scrolling if it's taller than the window; then shows
/// it.
fn fit_context_menu(node: NodeRef, x: f64, y: f64) {
    let Some(menu) = node.try_get().and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
    let (width, height) = window_size();
    let rect = menu.get_bounding_client_rect();
    let style = menu.style();
    if rect.height() > height {
        let _ = style.set_property("max-height", &format!("{height}px"));
        let _ = style.set_property("overflow-y", "auto");
    }
    let _ = style.set_property("left", &format!("{}px", place(x, rect.width(), width)));
    let _ = style.set_property("top", &format!("{}px", place(y, rect.height().min(height), height)));
    let _ = style.set_property("visibility", "visible");
}

fn item_button(item: Item, close: Rc<dyn Fn()>, check_column: bool) -> View {
    let content = item.content.clone();
    let item = Rc::new(item);
    let on_click = {
        let item = item.clone();
        move |_| {
            if !item.is_enabled() {
                return;
            }
            close();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_stay_in_the_window() {
        // Room after the pointer: it opens there
        assert_eq!(place(100.0, 50.0, 400.0), 100.0);
        // None: it opens before the pointer, ending at it
        assert_eq!(place(380.0, 50.0, 400.0), 330.0);
        // None either side: inside the window, over the pointer
        assert_eq!(place(30.0, 50.0, 60.0), 0.0);
        assert_eq!(place(50.0, 20.0, 60.0), 30.0);
        // Too big for the window: from its start
        assert_eq!(place(30.0, 80.0, 60.0), 0.0);
    }
}
