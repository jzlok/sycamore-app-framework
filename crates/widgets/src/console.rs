//! [`Console`]: lines of text that you add to and clear, like a console's output.

use sycamore::prelude::*;

use crate::{Orientation, ScrollArea};

/// The text a [`Console`] shows, kept apart from it so it outlives the view (and
/// so anything holding a copy can write to it). Create it in a reactive scope,
/// such as a component, and provide it as context if it's needed far away.
#[derive(Clone, Copy)]
pub struct ConsoleText {
    lines: Signal<Vec<String>>,
    limit: Option<usize>,
}

impl ConsoleText {
    /// Empty, and keeping every line added.
    pub fn new() -> Self {
        Self { lines: create_signal(Vec::new()), limit: None }
    }

    /// Empty, and keeping only the last `limit` lines: older ones go as new ones come.
    pub fn with_limit(limit: usize) -> Self {
        Self { limit: Some(limit), ..Self::new() }
    }

    /// Add a line at the end. Text with line breaks in it is shown on several lines.
    pub fn push(&self, line: impl Into<String>) {
        let line = line.into();
        let limit = self.limit;
        self.lines.update(|lines| {
            lines.push(line);
            if let Some(limit) = limit {
                let over = lines.len().saturating_sub(limit);
                lines.drain(..over);
            }
        });
    }

    /// Remove every line.
    pub fn clear(&self) {
        self.lines.set(Vec::new());
    }

    /// How many lines there are. Reactive: read it in a closure to follow changes.
    pub fn len(&self) -> usize {
        self.lines.with(Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The lines, oldest first. Reactive, like [`len`](Self::len).
    pub fn lines(&self) -> Vec<String> {
        self.lines.get_clone()
    }
}

impl Default for ConsoleText {
    fn default() -> Self {
        Self::new()
    }
}

/// Lines of monospaced text, such as a log: add to them and clear them through
/// its [`ConsoleText`]. It fills the space it's given.
///
/// `scroll` picks how it scrolls: [`Orientation::Vertical`] wraps long lines and
/// scrolls up and down, keeping to the newest line as lines are added (until
/// someone scrolls back to read); [`Orientation::Horizontal`] keeps lines whole and
/// scrolls side to side. Without it, it doesn't scroll: the newest lines show at
/// the bottom and older ones are cut off at the top. `placeholder` is shown while
/// it's empty.
///
/// ```ignore
/// let text = ConsoleText::with_limit(500);
/// text.push("Started");
/// view! { Console(text=text, scroll=Orientation::Vertical) }
/// ```
#[component(inline_props)]
pub fn Console(text: ConsoleText, scroll: Option<Orientation>, placeholder: Option<&'static str>) -> View {
    let lines = view! {
        (if text.is_empty() {
            view! { div(class="console-placeholder") { (placeholder.unwrap_or("")) } }
        } else {
            View::new()
        })
        Indexed(
            list=text.lines,
            view=|line| view! { div(class="console-line") { (line) } },
        )
    };
    match scroll {
        Some(orientation) => {
            let class = match orientation {
                Orientation::Vertical => "console console-wrap",
                Orientation::Horizontal => "console",
            };
            view! {
                div(class=class) {
                    ScrollArea(orientation=orientation, follow=true) { (lines) }
                }
            }
        }
        None => view! {
            div(class="console console-wrap console-fixed") { (lines) }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_and_clearing_lines() {
        let _ = create_root(|| {
            let text = ConsoleText::new();
            assert!(text.is_empty());
            text.push("one");
            text.push(String::from("two"));
            assert_eq!(text.lines(), ["one", "two"]);
            text.clear();
            assert_eq!(text.len(), 0);
        });
    }

    #[test]
    fn keeping_the_last_lines() {
        let _ = create_root(|| {
            let text = ConsoleText::with_limit(2);
            for line in ["one", "two", "three"] {
                text.push(line);
            }
            assert_eq!(text.lines(), ["two", "three"]);
        });
    }
}
