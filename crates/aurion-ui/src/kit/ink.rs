//! The shared state colours: how bright a control is this frame, and the icon and label
//! colours at that brightness.

use gpui_kit::{App, Context, ElementId, Rgba, StatefulInteractiveElement};

use crate::app::Lights;
use crate::fade::{self, End};
use crate::material;
use crate::palette::{Palette, pal};
use crate::selection::Selection;
use crate::settings::Redraw;

/// Returns `element` telling the fade of `key` when the pointer is over it, and how bright it
/// is this frame, from 0 to 1: bright while hovered or `chosen`.
pub(crate) fn lit<E: StatefulInteractiveElement>(
    element: E,
    key: &ElementId,
    chosen: Selection,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> (E, f32) {
    let level = screen.fades.level(key, End::from(chosen), screen.clock);
    let owned = key.clone();
    let element = element.on_hover(cx.listener(move |this, over: &bool, window, cx| {
        let over = if *over { End::High } else { End::Low };
        this.fades.hover(&owned, over);
        match this.settings.redraw(window.window_handle().window_id()) {
            Redraw::App => cx.notify(),
            Redraw::Window => window.refresh(),
        }
    }));
    (element, level)
}

/// The state of the row or button an icon sits in, which alone decides the icon's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IconState {
    /// At rest: the quiet icon grey.
    Rest,
    /// Under the pointer: the text colour.
    Hover,
    /// The selected row, or the button whose layer is open: the text colour.
    Selected,
    /// A row Aurion cannot act on, such as a device it cannot drive: dimmer than at rest.
    Disabled,
}

/// What an icon is drawn on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ground {
    /// The card or a floating layer: solid.
    Solid,
    /// The window's frame, painted at this alpha over the blurred desktop.
    Glass(f32),
}

/// Returns the colour of an icon in `state` on `ground` under `palette`.
pub(crate) fn icon_colour(palette: &Palette, ground: Ground, state: IconState) -> Rgba {
    match (state, ground) {
        (IconState::Rest, Ground::Solid) => palette.icon,
        (IconState::Rest, Ground::Glass(alpha)) => material::glass_icon(palette, alpha),
        (IconState::Hover | IconState::Selected, _) => palette.text,
        (IconState::Disabled, _) => palette.text_off,
    }
}

/// Returns the colour of an icon on `ground` `level` of the way from rest to hovered or
/// selected, as a row's fade gives it.
pub(crate) fn icon_ink_on(level: f32, ground: Ground, cx: &App) -> Rgba {
    let palette = pal(cx);
    fade::mix(
        icon_colour(palette, ground, IconState::Rest),
        icon_colour(palette, ground, IconState::Hover),
        level,
    )
}

/// Returns the colour of an icon on a solid ground `level` of the way from rest to hovered or
/// selected.
pub(crate) fn icon_ink(level: f32, cx: &App) -> Rgba {
    icon_ink_on(level, Ground::Solid, cx)
}

/// Returns the colour of a label `level` of the way from dim to bright.
pub(crate) fn label_ink(level: f32, cx: &App) -> Rgba {
    fade::mix(pal(cx).text_2, pal(cx).text, level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{DARK, LIGHT};

    /// Returns the opaque grey `0xRRGGBB` for written-out expectations.
    fn grey(value: u32) -> Rgba {
        let [_, r, g, b] = value.to_be_bytes();
        Rgba {
            r: f32::from(r) / 255.,
            g: f32::from(g) / 255.,
            b: f32::from(b) / 255.,
            a: 1.,
        }
    }

    /// Returns whether two colours are the same to within a rounding step.
    fn same(a: Rgba, b: Rgba) -> bool {
        (a.r - b.r).abs() < 1e-4 && (a.g - b.g).abs() < 1e-4 && (a.b - b.b).abs() < 1e-4
    }

    /// Checks an icon at rest: Dark's `#6A6A6A`, Light's `#858585`.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn an_icon_at_rest_is_quiet_grey() {
        assert!(same(
            icon_colour(&DARK, Ground::Solid, IconState::Rest),
            grey(0x6A_6A6A)
        ));
        assert!(same(
            icon_colour(&LIGHT, Ground::Solid, IconState::Rest),
            grey(0x85_8585)
        ));
    }

    /// Checks a hovered icon: the text colour, `#EDEDED` on Dark and `#171717` on Light.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_hovered_icon_is_the_text_colour() {
        assert!(same(
            icon_colour(&DARK, Ground::Solid, IconState::Hover),
            grey(0xED_EDED)
        ));
        assert!(same(
            icon_colour(&LIGHT, Ground::Solid, IconState::Hover),
            grey(0x17_1717)
        ));
    }

    /// Checks a selected icon: the text colour, `#EDEDED` on Dark and `#171717` on Light.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_selected_icon_is_the_text_colour() {
        assert!(same(
            icon_colour(&DARK, Ground::Solid, IconState::Selected),
            grey(0xED_EDED)
        ));
        assert!(same(
            icon_colour(&LIGHT, Ground::Solid, IconState::Selected),
            grey(0x17_1717)
        ));
    }

    /// Checks a disabled icon: the off colour, `#5A5A5A` on Dark and `#A8A8A8` on Light,
    /// dimmer than at rest on each.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_disabled_icon_is_dimmer_than_at_rest() {
        assert!(same(
            icon_colour(&DARK, Ground::Solid, IconState::Disabled),
            grey(0x5A_5A5A)
        ));
        assert!(same(
            icon_colour(&LIGHT, Ground::Solid, IconState::Disabled),
            grey(0xA8_A8A8)
        ));
    }
}
