use crate::look::MAC;
use rune::{El, Titlebar};

pub const DRAWN: bool = MAC;
pub const BAR_HEIGHT: f32 = 2.75;

const BUTTONS_WIDTH: f32 = 3.0 * 14.0 + 2.0 * 6.0;
const BUTTONS_HEIGHT: f32 = 14.0;
const BUTTONS_LEFT: f32 = 16.0;
const AFTER_BUTTONS: f32 = 24.0;

pub fn titlebar(bar_height: f32) -> Titlebar {
    let (x, y) = buttons_at(bar_height);
    Titlebar::new(bar_height).traffic_lights(x, y)
}

pub fn buttons_at(bar_height: f32) -> (f32, f32) {
    (BUTTONS_LEFT, ((bar_height - BUTTONS_HEIGHT) / 2.0).round())
}

pub fn buttons_width(fullscreen: bool) -> Option<f32> {
    (DRAWN && !fullscreen).then_some(BUTTONS_LEFT + BUTTONS_WIDTH + AFTER_BUTTONS)
}

pub fn drag_area() -> El {
    rune::el().window_drag()
}
