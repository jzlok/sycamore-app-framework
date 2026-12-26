//! Small widgets: [`Slider`], horizontal or vertical; [`ScrollArea`], a box that
//! scrolls either way; and [`Console`], lines of text you add to and clear.
//!
//! ```ignore
//! let volume = create_signal(50.0);
//! view! {
//!     Slider(value=volume, label="Volume")
//!     Slider(
//!         value=volume,
//!         orientation=Orientation::Vertical,
//!         min=0.0, max=10.0, step=0.5,
//!         on_change=Rc::new(move |v| log(&format!("Volume: {v}"))),
//!     )
//! }
//! ```
//!
//! Styles are in `widgets.css`, next to this crate's `Cargo.toml`.

mod console;
mod scroll;

pub use console::{Console, ConsoleText};
pub use scroll::ScrollArea;

use std::rc::Rc;

use sycamore::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, KeyboardEvent, PointerEvent};

/// Which way a widget runs. Each widget's default is in its docs.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Orientation {
    /// Side to side. A slider has its minimum on the left, maximum on the right.
    #[default]
    Horizontal,
    /// Up and down. A slider has its minimum at the bottom, maximum at the top.
    Vertical,
}

/// Picks a number between `min` and `max` (in multiples of `step` from `min`) by
/// dragging or clicking along a track, or from the keyboard once focused: arrow keys
/// move one step, Page Up/Down ten, Home/End to either end.
///
/// `value` holds the number; the slider shows whatever it's set to. `on_change` is
/// called with the new value whenever someone moves the slider (not when `value`
/// is set from elsewhere). `label` names it for screen readers.
#[component(inline_props)]
pub fn Slider(
    value: Signal<f64>,
    #[prop(default = 0.0)] min: f64,
    #[prop(default = 100.0)] max: f64,
    #[prop(default = 1.0)] step: f64,
    #[prop(default)] orientation: Orientation,
    label: Option<&'static str>,
    on_change: Option<Rc<dyn Fn(f64)>>,
) -> View {
    let range = Range { min, max, step };
    let dragging = create_signal(false);

    let set = Rc::new(move |v: f64| {
        let v = range.snap(v);
        if v != value.get_untracked() {
            value.set(v);
            if let Some(on_change) = &on_change {
                on_change(v);
            }
        }
    });

    // Where along the track the pointer is, from 0 (min) to 1 (max).
    let fraction_at = move |e: &PointerEvent| -> Option<f64> {
        let track: Element = e.current_target()?.dyn_into().ok()?;
        let rect = track.get_bounding_client_rect();
        let f = match orientation {
            Orientation::Horizontal => (e.client_x() as f64 - rect.left()) / rect.width(),
            Orientation::Vertical => (rect.bottom() - e.client_y() as f64) / rect.height(),
        };
        f.is_finite().then_some(f)
    };

    let on_pointerdown = {
        let set = set.clone();
        move |e: PointerEvent| {
            if let Some(target) = e.current_target().and_then(|t| t.dyn_into::<Element>().ok()) {
                let _ = target.set_pointer_capture(e.pointer_id());
            }
            dragging.set(true);
            if let Some(f) = fraction_at(&e) {
                set(range.at(f));
            }
        }
    };
    let on_pointermove = {
        let set = set.clone();
        move |e: PointerEvent| {
            if dragging.get() {
                if let Some(f) = fraction_at(&e) {
                    set(range.at(f));
                }
            }
        }
    };
    let on_keydown = move |e: KeyboardEvent| {
        let now = value.get_untracked();
        let next = match e.key().as_str() {
            "ArrowRight" | "ArrowUp" => now + step,
            "ArrowLeft" | "ArrowDown" => now - step,
            "PageUp" => now + step * 10.0,
            "PageDown" => now - step * 10.0,
            "Home" => min,
            "End" => max,
            _ => return,
        };
        e.prevent_default();
        set(next);
    };

    let percent = move || range.fraction(value.get()) * 100.0;
    let (class, fill_style, thumb_style, aria_orientation) = match orientation {
        Orientation::Horizontal => ("slider slider-horizontal", "width", "left", "horizontal"),
        Orientation::Vertical => ("slider slider-vertical", "height", "bottom", "vertical"),
    };

    view! {
        div(
            class=class,
            role="slider",
            tabindex="0",
            aria-label=label.unwrap_or(""),
            aria-orientation=aria_orientation,
            aria-valuemin=min.to_string(),
            aria-valuemax=max.to_string(),
            aria-valuenow=move || value.get().to_string(),
            on:pointerdown=on_pointerdown,
            on:pointermove=on_pointermove,
            on:pointerup=move |_| dragging.set(false),
            on:pointercancel=move |_| dragging.set(false),
            on:keydown=on_keydown,
        ) {
            div(class="slider-track") {
                div(class="slider-fill", style=move || format!("{fill_style}: {}%;", percent()))
            }
            div(class="slider-thumb", style=move || format!("{thumb_style}: {}%;", percent()))
        }
    }
}

#[derive(Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
    step: f64,
}

impl Range {
    /// The value a fraction (0 to 1) of the way along the track.
    fn at(self, fraction: f64) -> f64 {
        self.min + fraction * (self.max - self.min)
    }

    /// How far along the track a value is, from 0 to 1.
    fn fraction(self, value: f64) -> f64 {
        if self.max > self.min {
            ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The nearest allowed value: a whole number of steps from `min`, within range.
    fn snap(self, value: f64) -> f64 {
        let (low, high) = (self.min.min(self.max), self.min.max(self.max));
        let value = value.clamp(low, high);
        if self.step > 0.0 {
            let steps = ((value - self.min) / self.step).round();
            // Round off floating-point noise, so 0.1 steps give 0.3, not 0.30000000000000004.
            let snapped = ((self.min + steps * self.step) * 1e9).round() / 1e9;
            snapped.clamp(low, high)
        } else {
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_to_steps_within_range() {
        let range = Range { min: 0.0, max: 10.0, step: 0.5 };
        assert_eq!(range.snap(3.3), 3.5);
        assert_eq!(range.snap(-4.0), 0.0);
        assert_eq!(range.snap(12.0), 10.0);
        // Steps count from min, not from zero
        let range = Range { min: 1.0, max: 9.0, step: 2.0 };
        assert_eq!(range.snap(4.2), 5.0);
        // A step that doesn't divide the range still can't pass max
        let range = Range { min: 0.0, max: 10.0, step: 3.0 };
        assert_eq!(range.snap(10.0), 9.0);
        // No floating-point noise
        assert_eq!(Range { min: 0.0, max: 1.0, step: 0.1 }.snap(0.29), 0.3);
    }

    #[test]
    fn track_positions() {
        let range = Range { min: 20.0, max: 40.0, step: 1.0 };
        assert_eq!(range.at(0.25), 25.0);
        assert_eq!(range.fraction(30.0), 0.5);
        assert_eq!(range.fraction(100.0), 1.0);
        // An empty range doesn't divide by zero
        assert_eq!(Range { min: 5.0, max: 5.0, step: 1.0 }.fraction(5.0), 0.0);
    }
}
