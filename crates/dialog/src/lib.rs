//! A modal dialog. While it is open, a backdrop covers (and blocks) the rest of the
//! page. The content is whatever you put inside it, buttons included: give a row
//! of buttons the `dialog-buttons` class, and the main one `primary`.
//!
//! ```ignore
//! let open = create_signal(false);
//! view! {
//!     Dialog(open=open, title="Delete", close_button=true, on_close=Rc::new(move || cancelled())) {
//!         p { "Delete this file?" }
//!         div(class="dialog-buttons") {
//!             button(on:click=move |_| { open.set(false); cancelled() }) { "Cancel" }
//!             button(class="primary", on:click=move |_| { open.set(false); delete() }) { "Delete" }
//!         }
//!     }
//! }
//! // Somewhere else: open.set(true);
//! ```
//!
//! Options, all of which can be left out:
//!
//! - `title`: the title bar's text. Without one there is no title bar.
//! - `close_button`: a × that closes the dialog, in the title bar (or the top-right
//!   corner without one).
//! - `close_on_outside_click`: clicking the backdrop around the dialog closes it.
//! - `on_close`: called after the dialog closes itself, by the × or an outside
//!   click. Your own buttons close it by setting `open` to `false`, and do anything
//!   else they need themselves.
//!
//! Styles are in `dialog.css`, next to this crate's `Cargo.toml`.

use std::rc::Rc;

use sycamore::prelude::*;
use web_sys::{MouseEvent, PointerEvent};

#[component(inline_props)]
pub fn Dialog(
    open: Signal<bool>,
    title: Option<&'static str>,
    #[prop(default)] close_button: bool,
    #[prop(default)] close_on_outside_click: bool,
    on_close: Option<Rc<dyn Fn()>>,
    children: Children,
) -> View {
    let content = children.call();

    // Closing by the × or an outside click: like a Cancel button the dialog provides.
    let dismiss = Rc::new(move || {
        open.set(false);
        if let Some(on_close) = &on_close {
            on_close();
        }
    });

    // Only a click that both starts and ends on the backdrop counts as outside: one
    // that starts inside the dialog (say, selecting text) and is released outside
    // shouldn't close it.
    let pressed_outside = create_signal(false);
    let on_backdrop_click = {
        let dismiss = dismiss.clone();
        move |e: MouseEvent| {
            let outside = e.target() == e.current_target();
            if close_on_outside_click && outside && pressed_outside.get() {
                dismiss();
            }
        }
    };

    let close = move || {
        let dismiss = dismiss.clone();
        view! {
            button(class="dialog-close", title="Close", aria-label="Close", on:click=move |_| dismiss()) {
                "\u{d7}"
            }
        }
    };

    let title_bar = match title {
        Some(title) => view! {
            div(class="dialog-title") {
                span { (title) }
                (if close_button { close() } else { View::new() })
            }
        },
        None if close_button => view! {
            div(class="dialog-corner") { (close()) }
        },
        None => View::new(),
    };

    view! {
        div(
            class="dialog-backdrop",
            hidden=move || !open.get(),
            on:pointerdown=move |e: PointerEvent| pressed_outside.set(e.target() == e.current_target()),
            on:click=on_backdrop_click,
        ) {
            div(class="dialog", role="dialog", aria-modal="true", aria-label=title.unwrap_or("Dialog")) {
                (title_bar)
                div(class="dialog-body") { (content) }
            }
        }
    }
}
