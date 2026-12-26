//! [`ScrollArea`]: a box that scrolls its content one way.

use sycamore::prelude::*;
use wasm_bindgen::prelude::*;
use web_sys::{Element, MutationObserver, MutationObserverInit};

use crate::Orientation;

/// A box that fills the space it's given and scrolls its content one way:
/// [`Orientation::Vertical`] (the default) up and down, [`Orientation::Horizontal`]
/// side to side. Content too big the other way is cut off.
///
/// With `follow`, it keeps to the end (the bottom, or the right) as content is
/// added, like a console. Scroll back to read and it stays put; scroll to the end
/// again and it follows again.
///
/// ```ignore
/// view! {
///     ScrollArea(follow=true) {
///         Indexed(list=lines, view=|line| view! { p { (line) } })
///     }
/// }
/// ```
#[component(inline_props)]
pub fn ScrollArea(
    #[prop(default)] orientation: Orientation,
    #[prop(default)] follow: bool,
    children: Children,
) -> View {
    let node = create_node_ref();
    // Whether it's scrolled to the end, so follows what's added.
    let at_end = create_signal(true);
    let vertical = orientation == Orientation::Vertical;

    let to_end = move |el: &Element| {
        if vertical {
            el.set_scroll_top(el.scroll_height());
        } else {
            el.set_scroll_left(el.scroll_width());
        }
    };

    if follow {
        on_mount(move || {
            let el: Element = node.get().unchecked_into();
            to_end(&el);
            let watched = el.clone();
            let on_change = Closure::<dyn Fn()>::new(move || {
                if at_end.get_untracked() {
                    to_end(&watched);
                }
            });
            let Ok(observer) = MutationObserver::new(on_change.as_ref().unchecked_ref()) else {
                return;
            };
            let options = MutationObserverInit::new();
            options.set_child_list(true);
            options.set_subtree(true);
            options.set_character_data(true);
            let _ = observer.observe_with_options(&el, &options);
            on_cleanup(move || {
                observer.disconnect();
                drop(on_change);
            });
        });
    }

    let on_scroll = move |_| {
        let el: Element = node.get().unchecked_into();
        let left = if vertical {
            el.scroll_height() - el.scroll_top() - el.client_height()
        } else {
            el.scroll_width() - el.scroll_left() - el.client_width()
        };
        // A pixel or two of slack: zoomed pages scroll in fractions.
        at_end.set(left <= 2);
    };

    let children = children.call();
    let class = if vertical { "scroll-area scroll-vertical" } else { "scroll-area scroll-horizontal" };
    view! {
        div(r#ref=node, class=class, on:scroll=on_scroll) {
            (children)
        }
    }
}
