//! The mouse pointer for the whole page, set from anywhere: [`set_cursor`] shows a
//! [`Cursor`] over everything, whatever the CSS under the pointer says, until
//! [`clear_cursor`]; [`cursor_while`] does both as a condition comes and goes.
//!
//! ```ignore
//! // While dragging over something that won't take it
//! set_cursor(Cursor::NotAllowed);
//! // ... and once off it, or dropped
//! clear_cursor();
//! // Or, reactively
//! cursor_while(Cursor::Wait, move || loading.get());
//! ```
//!
//! There's one pointer, so the last one set shows, and clearing clears it whoever set it.
//! It works by a `<style>` element in the page's head, so needs no CSS file.

use sycamore::prelude::*;

/// A mouse pointer: the CSS `cursor` values, by name, or [`Custom`](Cursor::Custom)
/// for any other (such as `url(hand.png), pointer`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    Wait,
    Progress,
    Help,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    ColResize,
    RowResize,
    /// A CSS `cursor` value, as written in a style sheet.
    Custom(&'static str),
}

impl Cursor {
    /// Its CSS `cursor` value.
    pub fn css(self) -> &'static str {
        match self {
            Cursor::Default => "default",
            Cursor::Pointer => "pointer",
            Cursor::Text => "text",
            Cursor::Wait => "wait",
            Cursor::Progress => "progress",
            Cursor::Help => "help",
            Cursor::Crosshair => "crosshair",
            Cursor::Move => "move",
            Cursor::Grab => "grab",
            Cursor::Grabbing => "grabbing",
            Cursor::NotAllowed => "not-allowed",
            Cursor::ColResize => "col-resize",
            Cursor::RowResize => "row-resize",
            Cursor::Custom(css) => css,
        }
    }
}

/// The id of the `<style>` element holding the pointer.
const STYLE_ID: &str = "cursor-override";

/// The style sheet showing `cursor` over everything.
fn rule(cursor: Cursor) -> String {
    format!("*, *::before, *::after {{ cursor: {} !important; }}", cursor.css())
}

/// Shows `cursor` over the whole page, in place of whatever the CSS under the pointer
/// says, until [`clear_cursor`] (or another [`set_cursor`]).
pub fn set_cursor(cursor: Cursor) {
    write(&rule(cursor));
}

/// Goes back to the pointers the page's CSS gives.
pub fn clear_cursor() {
    write("");
}

/// Shows `cursor` while `when` is true, clearing it when it turns false, or when the
/// reactive scope it's called in goes. `when` is tracked, so it can read signals.
pub fn cursor_while(cursor: Cursor, when: impl Fn() -> bool + 'static) {
    // Only clear a pointer this set, so one that was never on doesn't clear another's.
    let shown = create_signal(false);
    create_effect(move || {
        let on = when();
        if on {
            set_cursor(cursor);
        } else if shown.get_untracked() {
            clear_cursor();
        }
        shown.set(on);
    });
    on_cleanup(move || {
        if shown.get_untracked() {
            clear_cursor();
        }
    });
}

/// Puts `css` in the `<style>` element, making it the first time.
fn write(css: &str) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
    let style = match document.get_element_by_id(STYLE_ID) {
        Some(style) => style,
        None => {
            let Ok(style) = document.create_element("style") else { return };
            style.set_id(STYLE_ID);
            let Some(head) = document.head() else { return };
            if head.append_child(&style).is_err() {
                return;
            }
            style
        }
    };
    style.set_text_content(Some(css));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_as_css() {
        assert_eq!(Cursor::NotAllowed.css(), "not-allowed");
        assert_eq!(Cursor::Custom("url(hand.png), pointer").css(), "url(hand.png), pointer");
        assert_eq!(rule(Cursor::Wait), "*, *::before, *::after { cursor: wait !important; }");
    }
}
