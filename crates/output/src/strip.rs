//! The strip over a plain output window (Send to › Window, user 2026-12-05): the screen's name,
//! then Fit window, On top and Full screen, as the floating monitors' strip in the UI has its own.
//! The render thread draws it over the window's picture while the pointer moves there, fading
//! `STAYS` after it stops; `Output::window_event` keeps the pointer (`Hover`) and takes the
//! presses. Only a window that fills no display has one, so it never shows on an output that
//! fills a projector. No egui reaches these windows: it is the overlay's triangles and 5 × 7 font.
use crate::overlay::{Draw, INK, VIOLET, Vertex, WHITE};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The strip's height, in points, as the floating monitors' and a panel's.
const HEIGHT: f64 = 24.0;
/// A button's height inside it, the gap between buttons, and the room either side of a label.
const BUTTON: f64 = 18.0;
const GAP: f64 = 4.0;
const PAD: f64 = 8.0;
/// How long the strip stays after the pointer stops, then how long it takes to fade.
const STAYS: Duration = Duration::from_millis(1500);
const FADES: Duration = Duration::from_millis(300);
/// `style::on()` in the default accent: the fill of a toggle that is on.
const ON: [f32; 4] = [0.278, 0.059, 0.957, 1.0];
const QUIET: [f32; 4] = [0.15, 0.16, 0.19, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripButton {
    /// The window's height to the composition's shape at its width.
    Fit,
    OnTop,
    /// Send to the display the window is on.
    FullScreen,
}

impl StripButton {
    /// Right to left, as they sit from the window's right edge.
    const ALL: [StripButton; 3] = [StripButton::FullScreen, StripButton::OnTop, StripButton::Fit];

    fn label(self) -> &'static str {
        match self {
            StripButton::Fit => "Fit window",
            StripButton::OnTop => "On top",
            StripButton::FullScreen => "Full screen",
        }
    }
}

/// What a strip asks of the setup, which only the UI writes (`Output::take_asks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripAsk {
    /// Switch screen `.0`'s Always on top.
    OnTop(usize),
    /// Send screen `.0` to display `.1` (an index into `Output::display_names`).
    FullScreen(usize, usize),
    /// Make screen `.0` a window again: Esc on it while it fills a display.
    Window(usize),
}

/// The pointer over a plain output window: where (window pixels), when it last moved, and the
/// window's scale.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hover {
    pub at: (f64, f64),
    pub moved: Instant,
    pub scale: f64,
}

/// By screen index; only windows the pointer is over.
pub(crate) type SharedHovers = Arc<Mutex<HashMap<usize, Hover>>>;

impl Hover {
    /// How much of the strip shows at `now`: whole until `STAYS` after the pointer stopped, then fading.
    fn alpha(&self, now: Instant) -> f32 {
        let since = now.saturating_duration_since(self.moved);
        1.0 - (since.saturating_sub(STAYS).as_secs_f32() / FADES.as_secs_f32()).min(1.0)
    }

    /// The button under the pointer while the strip shows, in a window `width` pixels wide.
    pub(crate) fn button(&self, width: f64, now: Instant) -> Option<StripButton> {
        if self.alpha(now) <= 0.0 || self.at.1 > HEIGHT * self.scale {
            return None;
        }
        buttons(width, self.scale).into_iter().find(|(_, left, right)| (*left..*right).contains(&self.at.0)).map(|(button, ..)| button)
    }
}

/// The 5 × 7 font's pixel size in window pixels: whole, so its edges stay sharp.
fn font(scale: f64) -> f64 {
    scale.round().max(1.0)
}

/// Each button with its left and right edge in pixels, right to left from the window's right edge.
fn buttons(width: f64, scale: f64) -> Vec<(StripButton, f64, f64)> {
    let mut right = width - GAP * scale;
    StripButton::ALL
        .into_iter()
        .map(|button| {
            let wide = button.label().chars().count() as f64 * 6.0 * font(scale) + 2.0 * PAD * scale;
            let place = (button, right - wide, right);
            right -= wide + GAP * scale;
            place
        })
        .collect()
}

/// The strip's triangles over a window of `size` pixels, faded by the time since the pointer
/// stopped; empty once faded.
pub(crate) fn strip(name: &str, on_top: bool, hover: &Hover, size: (u32, u32), now: Instant) -> Vec<Vertex> {
    let alpha = hover.alpha(now);
    if alpha <= 0.0 {
        return Vec::new();
    }
    let faded = |[r, g, b, a]: [f32; 4]| [r, g, b, a * alpha];
    let (scale, font) = (hover.scale as f32, font(hover.scale) as f32);
    let mut draw = Draw { size: (size.0.max(1) as f32, size.1.max(1) as f32), vertices: Vec::new() };
    let height = HEIGHT as f32 * scale;
    draw.box_px([0.0, 0.0], draw.size.0, height, faded([INK[0], INK[1], INK[2], 0.85]));
    let text_top = (height - 7.0 * font) / 2.0;
    let name_at = draw.px(PAD as f32 * scale, text_top);
    draw.text(name_at, name, font, faded(WHITE));
    let button_top = (height - BUTTON as f32 * scale) / 2.0;
    for (button, left, right) in buttons(size.0 as f64, hover.scale) {
        let lit = button == StripButton::OnTop && on_top;
        let at = draw.px(left as f32, button_top);
        draw.box_px(at, (right - left) as f32, BUTTON as f32 * scale, faded(if lit { ON } else { QUIET }));
        if lit {
            // a toggle's lamp inside its left edge, as `Button::toggle` draws it
            let lamp = draw.px(left as f32 + 3.0 * scale, button_top + 4.0 * scale);
            draw.box_px(lamp, 2.0 * scale, (BUTTON as f32 - 8.0) * scale, faded(VIOLET));
        }
        let text = draw.px(left as f32 + PAD as f32 * scale, text_top);
        draw.text(text, button.label(), font, faded(WHITE));
    }
    draw.vertices
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press on a button finds it while the strip shows, and nothing once it faded or below it.
    #[test]
    fn the_strip_finds_its_buttons_while_it_shows() {
        let now = Instant::now();
        let at = |x: f64, y: f64, ago: u64| Hover { at: (x, y), moved: now - Duration::from_millis(ago), scale: 2.0 };
        let width = 1600.0;
        let [(first, left, right), ..] = buttons(width, 2.0)[..] else { panic!("no buttons") };
        assert_eq!(first, StripButton::FullScreen);
        assert!(right < width && left < right);
        assert_eq!(at((left + right) / 2.0, 20.0, 0).button(width, now), Some(StripButton::FullScreen));
        assert_eq!(at((left + right) / 2.0, 20.0, 5000).button(width, now), None, "faded");
        assert_eq!(at((left + right) / 2.0, 100.0, 0).button(width, now), None, "under the strip");
        assert!(at(10.0, 20.0, 0).button(width, now).is_none(), "the name is no button: a press there moves the window");
        assert!(strip("Screen 1", true, &at(10.0, 20.0, 5000), (1600, 900), now).is_empty());
        assert!(!strip("Screen 1", true, &at(10.0, 20.0, 0), (1600, 900), now).is_empty());
    }
}
