//! The device menu, the effect strips the kit page draws, and the preview lighting the Effects
//! page runs.

use std::time::Duration;

use aurion_core::{EffectKind, EffectParams, Lighting, Millis, Rgb8};
use aurion_engine::render;
use gpui_kit::{
    AnyElement, App, Bounds, Context, IntoElement, Pixels, Styled, Window, canvas, point, px,
};

use crate::actions;
use crate::app::Lights;
use crate::colour;
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::Popover;
use crate::leds;
use crate::live::{self, Board};
use crate::model::Shared;
use crate::palette::pal;
use crate::theme::{self};

/// The size of an effect strip on the chrome: how many LEDs, each dot's size and the distance
/// from one dot to the next, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StripSize {
    /// The LEDs, at most [`MOST_STRIP_LEDS`].
    count: usize,
    /// Each dot's size.
    dot: f32,
    /// From one dot to the next.
    pitch: f32,
}

impl StripSize {
    /// Returns the strip's width: its last dot's far edge.
    pub(crate) fn width(self) -> f32 {
        f32::mul_add(
            self.pitch,
            leds::count_f32(self.count.saturating_sub(1)),
            self.dot,
        )
    }
}

/// The most LEDs an effect strip on the chrome shows.
const MOST_STRIP_LEDS: usize = 16;
/// The strip of an effect row in a list or a select: eight small dots.
pub(crate) const LIST_STRIP: StripSize = StripSize {
    count: 8,
    dot: 5.,
    pitch: 7.,
};
/// The moment of an effect the static strips in the list show.
const SNAPSHOT: Duration = Duration::from_millis(1200);
/// The colour the effect strips use when the selected lights share none.
pub(crate) const STRIP_COLOUR: Rgb8 = Rgb8::new(255, 122, 26);

/// Returns the device menu while one is open: open the device, set its LED counts when it
/// has strips, and copy its USB id when it has one.
pub(crate) fn device_menu(screen: &Lights, cx: &Context<'_, Lights>) -> Option<AnyElement> {
    let (id, at) = screen.menu?;
    let device = screen.model.read(cx).get(id)?;
    let items = actions::of_device(device)
        .map(|(label, action)| Item {
            icon: action.icon(),
            label: label.into(),
            keys: None,
            run: Box::new(move |this, win, app| action.run(this, win, app)),
        })
        .collect();
    let anchor = (Popover::DeviceMenu(id), Anchor::Press(at));
    Some(menu(anchor, vec![items], close_menu, screen, cx))
}

/// Closes the device menu.
fn close_menu(screen: &mut Lights) {
    screen.menu = None;
}

/// Returns `effect` with its own defaults in `colour`, for previews.
pub(crate) fn preview_lighting(effect: EffectKind, colour: Rgb8) -> Lighting {
    Lighting {
        params: EffectParams {
            colour,
            ..EffectParams::for_effect(effect)
        },
        ..Lighting::of(effect)
    }
}

/// The colours an effect strip in the chrome is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StripInk {
    /// The colour the effect is shown in.
    pub(crate) colour: Rgb8,
    /// The colour of a dot whose LED is off: a neutral track from the theme, so a dark dot
    /// never reads as a broken one on a light panel.
    pub(crate) track: Rgb8,
}

/// Returns the colour a preview shows: the selected lights' one colour `shared`, or
/// [`STRIP_COLOUR`] when they share none.
pub(crate) const fn preview_colour(shared: Shared<Rgb8>) -> Rgb8 {
    match shared {
        Shared::Same(colour) => colour,
        Shared::None | Shared::Mixed => STRIP_COLOUR,
    }
}

/// Returns the colours the effect strips show: the selected lights' one colour `shared`, or
/// [`STRIP_COLOUR`] when they share none, and the theme's track for dots that are off.
pub(crate) fn strip_ink(shared: Shared<Rgb8>, cx: &App) -> StripInk {
    StripInk {
        colour: preview_colour(shared),
        track: colour::from_rgba(pal(cx).border_strong),
    }
}

/// Returns the colour a strip dot of `led` is drawn in on the chrome: `track` while the LED
/// is too dark to show, as it is otherwise.
pub(crate) fn on_chrome(led: Rgb8, track: Rgb8) -> Rgb8 {
    if leds::displayed(led) == theme::LED_OFF {
        track
    } else {
        led
    }
}

/// Fills `out` with `lighting` at time `at`, each LED too dark to show on the chrome given
/// `track`'s colour, so an off LED never reads as a broken one.
fn strip_colours((lighting, track): (&Lighting, Rgb8), at: Millis, out: &mut [Rgb8]) {
    render::preview(out, lighting, at, 0);
    for led in out.iter_mut() {
        *led = on_chrome(*led, track);
    }
}

/// Paints the dots of a `size` strip of `lighting` at time `at`, from the left middle of
/// `bounds`.
fn paint_effect_strip(
    (lighting, track): (&Lighting, Rgb8),
    (size, at): (StripSize, Millis),
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let mut room = [Rgb8::BLACK; MOST_STRIP_LEDS];
    let leds = room
        .get_mut(..size.count.min(MOST_STRIP_LEDS))
        .unwrap_or_default();
    strip_colours((lighting, track), at, leds);
    for (index, led) in leds.iter().enumerate() {
        let x = f32::mul_add(size.pitch, leds::count_f32(index), size.dot / 2.);
        leds::paint_led(
            point(bounds.origin.x + px(x), bounds.center().y),
            size.dot,
            Some(*led),
            window,
        );
    }
}

/// Returns `strip` sized for a `size` strip.
fn strip_sized<E: Styled>(strip: E, size: StripSize) -> E {
    strip.flex_shrink_0().w(px(size.width())).h(px(size.dot))
}

/// Returns a [`LIST_STRIP`] showing `effect` in `ink` at a fixed moment.
pub(crate) fn effect_strip(effect: EffectKind, ink: StripInk) -> impl IntoElement {
    let lighting = preview_lighting(effect, ink.colour);
    strip_sized(
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = render::millis(SNAPSHOT);
                paint_effect_strip((&lighting, ink.track), (LIST_STRIP, at), bounds, window);
            },
        ),
        LIST_STRIP,
    )
}

/// Returns a `size` strip showing `effect` in `ink` as it runs, a slot on `live`.
pub(crate) fn live_effect_strip(
    live: &Board,
    (effect, size): (EffectKind, StripSize),
    ink: StripInk,
) -> impl IntoElement {
    let lighting = preview_lighting(effect, ink.colour);
    strip_sized(
        live::preview_slot(live, lighting, move |lighting, at, bounds, window| {
            paint_effect_strip((lighting, ink.track), (size, at), bounds, window);
        }),
        size,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the preview colour: the lights' one colour, or orange when they share none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn previews_fall_back_to_orange() {
        let teal = Rgb8::new(0, 200, 180);
        assert_eq!(preview_colour(Shared::Same(teal)), teal);
        assert_eq!(preview_colour(Shared::Mixed), Rgb8::new(255, 122, 26));
        assert_eq!(preview_colour(Shared::None), Rgb8::new(255, 122, 26));
    }

    /// Checks strip dots on the chrome: an LED that is off takes the track, a lit one keeps
    /// its colour, and one just bright enough to show is kept.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn dark_strip_dots_take_the_track() {
        let track = Rgb8::new(212, 212, 212);
        assert_eq!(on_chrome(Rgb8::BLACK, track), track);
        assert_eq!(on_chrome(Rgb8::new(25, 3, 0), track), track);
        assert_eq!(
            on_chrome(Rgb8::new(200, 30, 90), track),
            Rgb8::new(200, 30, 90)
        );
        assert_eq!(on_chrome(Rgb8::new(26, 0, 0), track), Rgb8::new(26, 0, 0));
    }

    /// Checks the strip's size, written out: eight dots.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn strips_are_as_wide_as_their_dots() {
        assert!((LIST_STRIP.width() - 54.).abs() < f32::EPSILON);
    }

    /// Checks a strip's colours on the chrome: every LED of a black solid takes the track, and
    /// a lit one keeps its colour.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_strip_shows_dark_leds_on_the_track() {
        let track = Rgb8::new(212, 212, 212);
        let mut out = [Rgb8::new(1, 2, 3); 4];
        let dark = preview_lighting(EffectKind::Solid, Rgb8::BLACK);
        strip_colours((&dark, track), render::millis(SNAPSHOT), &mut out);
        assert_eq!(out, [track; 4]);
        let lit = preview_lighting(EffectKind::Solid, Rgb8::new(200, 30, 90));
        strip_colours((&lit, track), render::millis(SNAPSHOT), &mut out);
        assert_eq!(out, [Rgb8::new(200, 30, 90); 4]);
    }
}
