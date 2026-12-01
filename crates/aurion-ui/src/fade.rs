//! Timed transitions of our own: the hover, focus and selection colour fade of icons, labels
//! and rows, a popover's fade in as it opens, and the sidebar's open and close.
//!
//! GPUI's `with_animation`, its springs and gpui-base's motion all stand still while the app's
//! reduce-motion flag is set, and the app sets it so popovers and tooltips do not slide. These
//! fades read the frame time the root view passes down instead, so they run regardless, and
//! a fade that has ended asks for no more frames. While the system asks for reduced motion
//! ([`Transitions::Skip`]) every one ends at once.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::base::animation::ease_out_cubic;
use gpui_kit::{ElementId, Rgba};

use crate::colour;
use crate::selection::Selection;

/// How long a hover, focus or selection colour change takes, and a popover's fade in.
pub(crate) const COLOUR_FADE: Duration = Duration::from_millis(140);
/// How long the sidebar takes to open or close.
pub(crate) const SIDEBAR_FADE: Duration = Duration::from_millis(160);

/// Whether the interface's own transitions run, as the system's reduced-motion setting said
/// when the theme was installed, which hands it to the app's view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transitions {
    /// They run for their whole length.
    Run,
    /// They end at once: the system asks for reduced motion.
    Skip,
}

impl Transitions {
    /// Returns how long a transition `full` long takes.
    pub(crate) const fn length(self, full: Duration) -> Duration {
        match self {
            Self::Run => full,
            Self::Skip => Duration::ZERO,
        }
    }
}

/// The end of the 0 to 1 range a fade heads for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// 0: dim, or the sidebar folded away.
    Low,
    /// 1: bright, or the sidebar at its full width.
    High,
}

impl End {
    /// Returns the level of this end.
    pub(crate) const fn level(self) -> f32 {
        match self {
            Self::Low => 0.,
            Self::High => 1.,
        }
    }
}

impl From<Selection> for End {
    fn from(chosen: Selection) -> Self {
        match chosen {
            Selection::Selected => Self::High,
            Selection::Unselected => Self::Low,
        }
    }
}

/// One transition between the two ends, eased out, which can turn back part way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fade {
    /// The end it heads for.
    toward: End,
    /// The level it started from.
    from: f32,
    /// When it started, as time since the preview clock's start; `None` once settled.
    since: Option<Duration>,
}

impl Fade {
    /// Returns a fade resting at `end`.
    pub(crate) const fn settled(end: End) -> Self {
        Self {
            toward: end,
            from: end.level(),
            since: None,
        }
    }

    /// Returns its level at `now` for a transition `length` long, from 0 to 1.
    pub(crate) fn level(self, now: Duration, length: Duration) -> f32 {
        let end = self.toward.level();
        let Some(since) = self.since else {
            return end;
        };
        let elapsed = now.saturating_sub(since);
        if elapsed >= length {
            return end;
        }
        let part = elapsed.as_secs_f32() / length.as_secs_f32();
        (end - self.from).mul_add(ease_out_cubic(part), self.from)
    }

    /// Returns whether it is still moving at `now`.
    pub(crate) fn moving(self, now: Duration, length: Duration) -> bool {
        self.since
            .is_some_and(|since| now.saturating_sub(since) < length)
    }

    /// Turns it toward `end` at `now`, from wherever it is; nothing changes if it already
    /// heads there.
    pub(crate) fn turn(&mut self, end: End, now: Duration, length: Duration) {
        if self.toward != end {
            self.from = self.level(now, length);
            self.toward = end;
            self.since = Some(now);
        }
    }
}

/// A window the fades are drawn in, each asking for its own frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    /// The main window.
    Main,
    /// The settings window.
    Settings,
}

/// One window's render count and whether a fade drawn in it still moves.
#[derive(Debug, Default)]
struct PerWindow {
    /// How many of its renders have ended, counting the popovers drawn.
    render: Cell<u64>,
    /// Whether any fade drawn in it still moved since its last render ended.
    moving: Cell<bool>,
}

/// The proof that a window's render began with [`Fades::draw_on`].
///
/// The render's end hands it to [`Fades::take_moving`]; it is neither copied nor made
/// elsewhere, so a render cannot take its fades without having started on its window.
#[derive(Debug)]
#[must_use = "a render ends by handing this to Fades::take_moving"]
pub(crate) struct Drawing(Surface);

/// An open popover's fade in, the window that draws it and the render that last drew it.
type Opened = (Fade, Surface, u64);

/// The colour fades of the controls on screen, keyed by element id, with whether each is
/// hovered, and the fade in of each open popover.
///
/// Held behind a [`RefCell`] so the views, which borrow the root view shared, can
/// turn them while they render; an entry is made once per control, or once each time a
/// popover opens, and never per frame.
#[derive(Debug)]
pub(crate) struct Fades {
    /// Whether the transitions run, as the system's reduced-motion setting says.
    transitions: Transitions,
    /// How long each fade takes: [`COLOUR_FADE`], or nothing under reduced motion.
    length: Duration,
    /// Each control's hover and fade.
    each: RefCell<HashMap<ElementId, (End, Fade)>>,
    /// Each open popover's fade in, with the window and the render that last drew it.
    opened: RefCell<HashMap<ElementId, Opened>>,
    /// The window being drawn now, whose frames the fades it draws ask for.
    drawing: Cell<Surface>,
    /// The main window's renders and moving fades.
    main: PerWindow,
    /// The settings window's renders and moving fades.
    settings: PerWindow,
}

impl Fades {
    /// Returns no fades yet, each [`COLOUR_FADE`] long while `transitions` run.
    pub(crate) fn new(transitions: Transitions) -> Self {
        Self {
            transitions,
            length: transitions.length(COLOUR_FADE),
            each: RefCell::default(),
            opened: RefCell::default(),
            drawing: Cell::new(Surface::Main),
            main: PerWindow::default(),
            settings: PerWindow::default(),
        }
    }

    /// Starts drawing `surface`: the fades drawn until the next call ask for its frames. The
    /// render hands the returned proof to [`Fades::take_moving`] when it ends.
    pub(crate) fn draw_on(&self, surface: Surface) -> Drawing {
        self.drawing.set(surface);
        Drawing(surface)
    }

    /// Returns the render count and moving flag of `surface`.
    const fn of(&self, surface: Surface) -> &PerWindow {
        match surface {
            Surface::Main => &self.main,
            Surface::Settings => &self.settings,
        }
    }

    /// Marks the window being drawn as having a fade that still moves.
    fn mark_moving(&self) {
        self.of(self.drawing.get()).moving.set(true);
    }

    /// Returns whether the interface's transitions run.
    pub(crate) const fn transitions(&self) -> Transitions {
        self.transitions
    }

    /// Records whether the pointer is over the control `key`.
    pub(crate) fn hover(&self, key: &ElementId, over: End) {
        if let Ok(mut each) = self.each.try_borrow_mut()
            && let Some((hover, _)) = each.get_mut(key)
        {
            *hover = over;
        }
    }

    /// Returns how bright control `key` is at `now`, from 0 to 1: it heads for bright while
    /// it is hovered or `chosen` is [`End::High`], and starts there unfaded.
    pub(crate) fn level(&self, key: &ElementId, chosen: End, now: Duration) -> f32 {
        let Ok(mut each) = self.each.try_borrow_mut() else {
            return chosen.level();
        };
        let (hover, fade) = match each.get_mut(key) {
            Some(entry) => entry,
            None => each
                .entry(key.clone())
                .or_insert_with(|| (End::Low, Fade::settled(chosen))),
        };
        let want = match hover {
            End::High => End::High,
            End::Low => chosen,
        };
        fade.turn(want, now, self.length);
        if fade.moving(now, self.length) {
            self.mark_moving();
        }
        fade.level(now, self.length)
    }

    /// Returns how far popover `key`, drawn in this render, has faded in at `now`, from 0 to
    /// 1: from nothing when the last render did not draw it, so it fades in each time it opens.
    pub(crate) fn opening(&self, key: &ElementId, now: Duration) -> f32 {
        let Ok(mut opened) = self.opened.try_borrow_mut() else {
            return End::High.level();
        };
        let surface = self.drawing.get();
        let render = self.renders(surface);
        let (fade, on, drawn) = opened.entry(key.clone()).or_insert_with(|| {
            let mut fade = Fade::settled(End::Low);
            fade.turn(End::High, now, self.length);
            (fade, surface, render)
        });
        *on = surface;
        *drawn = render;
        if fade.moving(now, self.length) {
            self.mark_moving();
        }
        fade.level(now, self.length)
    }

    /// Returns how many renders of `surface` have ended.
    fn renders(&self, surface: Surface) -> u64 {
        self.of(surface).render.get()
    }

    /// Ends the render `drawing` began: returns whether a fade drawn in its window moved since
    /// its last render ended, forgets the popovers of that window this render did not draw,
    /// and starts its next render's count; the other window's fades and popovers are left as
    /// they are.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the proof is taken so each render ends once"
    )]
    pub(crate) fn take_moving(&self, drawing: Drawing) -> bool {
        let Drawing(surface) = drawing;
        let render = self.renders(surface);
        if let Ok(mut opened) = self.opened.try_borrow_mut() {
            opened.retain(|_, (_, on, drawn)| *on != surface || *drawn == render);
        }
        let window = self.of(surface);
        window.render.set(render.wrapping_add(1));
        window.moving.replace(false)
    }
}

/// Returns the colour `level` of the way from `low` to `high`, mixed in linear light so the
/// middle neither darkens nor turns a hue.
pub(crate) fn mix(low: Rgba, high: Rgba, level: f32) -> Rgba {
    let level = level.clamp(0., 1.);
    let channel = |from: f32, to: f32| {
        let from = colour::linear(from);
        colour::encoded((colour::linear(to) - from).mul_add(level, from))
    };
    Rgba {
        r: channel(low.r, high.r),
        g: channel(low.g, high.g),
        b: channel(low.b, high.b),
        a: (high.a - low.a).mul_add(level, low.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns `ms` milliseconds.
    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// Checks that a fade eases out, turns back from where it is, and then stops.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_fade_eases_and_turns_back() {
        let mut fade = Fade::settled(End::Low);
        assert_eq!(fade.level(ms(0), COLOUR_FADE), 0.);
        assert!(!fade.moving(ms(0), COLOUR_FADE));
        fade.turn(End::High, ms(1000), COLOUR_FADE);
        assert!((fade.level(ms(1070), COLOUR_FADE) - 0.875).abs() < 1e-6);
        fade.turn(End::Low, ms(1070), COLOUR_FADE);
        assert!((fade.level(ms(1140), COLOUR_FADE) - 0.109_375).abs() < 1e-6);
        assert!(fade.moving(ms(1209), COLOUR_FADE));
        assert!(!fade.moving(ms(1210), COLOUR_FADE));
        assert_eq!(fade.level(ms(1300), COLOUR_FADE), 0.);
    }

    /// Checks that turning toward the end a fade already heads for changes nothing.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn turning_the_same_way_keeps_the_start() {
        let mut fade = Fade::settled(End::Low);
        fade.turn(End::High, ms(0), SIDEBAR_FADE);
        fade.turn(End::High, ms(80), SIDEBAR_FADE);
        assert!((fade.level(ms(80), SIDEBAR_FADE) - 0.875).abs() < 1e-6);
    }

    /// Checks that a control starts at its chosen end, heads for bright while hovered, and
    /// counts as moving only while it fades.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn hover_brightens_a_control() {
        let fades = Fades::new(Transitions::Run);
        let key = ElementId::Name("row".into());
        assert_eq!(fades.level(&key, End::High, ms(0)), 1.);
        assert_eq!(fades.level(&key, End::Low, ms(0)), 1.);
        assert!(fades.take_moving(fades.draw_on(Surface::Main)));
        assert!((fades.level(&key, End::Low, ms(70)) - 0.125).abs() < 1e-6);
        assert_eq!(fades.level(&key, End::Low, ms(200)), 0.);
        assert!(fades.take_moving(fades.draw_on(Surface::Main)));
        assert_eq!(fades.level(&key, End::Low, ms(300)), 0.);
        assert!(!fades.take_moving(fades.draw_on(Surface::Main)));
        fades.hover(&key, End::High);
        assert_eq!(fades.level(&key, End::Low, ms(370)), 0.);
        assert!((fades.level(&key, End::Low, ms(440)) - 0.875).abs() < 1e-6);
    }

    /// Checks a popover's fade in: from nothing when it opens, settled after the fade, and
    /// from nothing again when it opens after a render that did not draw it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_popover_fades_in_each_time_it_opens() {
        let fades = Fades::new(Transitions::Run);
        let key = ElementId::Name("menu".into());
        assert_eq!(fades.opening(&key, ms(1000)), 0.);
        assert!(fades.take_moving(fades.draw_on(Surface::Main)));
        assert!((fades.opening(&key, ms(1070)) - 0.875).abs() < 1e-6);
        assert!(fades.take_moving(fades.draw_on(Surface::Main)));
        assert_eq!(fades.opening(&key, ms(1200)), 1.);
        assert!(!fades.take_moving(fades.draw_on(Surface::Main)));
        assert!(!fades.take_moving(fades.draw_on(Surface::Main)));
        assert_eq!(fades.opening(&key, ms(2000)), 0.);
    }

    /// Checks that each window asks for its own frames.
    ///
    /// A fade drawn in the settings window leaves the main window's flag clear, and the main
    /// window's render forgets neither the settings window's flag nor its open popover.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn each_window_asks_for_its_own_frames() {
        let fades = Fades::new(Transitions::Run);
        let row = ElementId::Name("settings-row".into());
        let menu = ElementId::Name("theme-menu".into());
        let _first = fades.draw_on(Surface::Settings);
        assert_eq!(fades.level(&row, End::Low, ms(0)), 0.);
        fades.hover(&row, End::High);
        assert_eq!(fades.level(&row, End::Low, ms(10)), 0.);
        assert_eq!(fades.opening(&menu, ms(10)), 0.);
        let main = fades.draw_on(Surface::Main);
        assert!(!fades.take_moving(main));
        assert!(!fades.take_moving(fades.draw_on(Surface::Main)));
        let settings = fades.draw_on(Surface::Settings);
        assert!((fades.opening(&menu, ms(80)) - 0.875).abs() < 1e-6);
        assert!(fades.take_moving(settings));
        let again = fades.draw_on(Surface::Settings);
        assert_eq!(fades.level(&row, End::Low, ms(500)), 1.);
        assert_eq!(fades.opening(&menu, ms(500)), 1.);
        assert!(!fades.take_moving(again));
    }

    /// Checks that under reduced motion every fade ends at once and asks for no frames.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn reduced_motion_skips_every_fade() {
        assert_eq!(Transitions::Run.length(SIDEBAR_FADE), SIDEBAR_FADE);
        let fades = Fades::new(Transitions::Skip);
        let key = ElementId::Name("row".into());
        assert_eq!(fades.level(&key, End::Low, ms(0)), 0.);
        fades.hover(&key, End::High);
        assert_eq!(fades.level(&key, End::Low, ms(10)), 1.);
        assert_eq!(fades.opening(&ElementId::Name("menu".into()), ms(10)), 1.);
        assert!(!fades.take_moving(fades.draw_on(Surface::Main)));
        let mut sidebar = Fade::settled(End::High);
        sidebar.turn(End::Low, ms(20), Duration::ZERO);
        assert_eq!(sidebar.level(ms(20), Duration::ZERO), 0.);
        assert!(!sidebar.moving(ms(20), Duration::ZERO));
    }

    /// Checks that colours mix in linear light: black and white meet at sRGB 0.735, not 0.5.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn colours_mix_in_linear_light() {
        let black = Rgba {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 1.,
        };
        let white = Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        };
        let middle = mix(black, white, 0.5);
        assert!((middle.r - 0.735_357).abs() < 1e-4);
        assert!((middle.b - 0.735_357).abs() < 1e-4);
        assert_eq!(mix(black, white, 0.).r, 0.);
        assert!((mix(black, white, 1.).g - 1.).abs() < 1e-5);
        let grey = Rgba {
            r: 143. / 255.,
            g: 143. / 255.,
            b: 143. / 255.,
            a: 1.,
        };
        let light = Rgba {
            r: 237. / 255.,
            g: 237. / 255.,
            b: 237. / 255.,
            a: 1.,
        };
        assert!((mix(grey, light, 0.875).g - 227.938 / 255.).abs() < 1e-4);
        assert!((mix(Rgba { a: 0., ..white }, white, 0.25).a - 0.25).abs() < 1e-6);
    }
}
