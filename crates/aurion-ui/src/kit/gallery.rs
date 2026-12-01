//! The kit's review page, shown with `--kit`: every component in each of its states on one
//! screen.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, Div, ElementId, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

use crate::actions::Action;
use crate::app::{Lights, Motion};
use crate::kit::badge::{Badge, badge};
use crate::kit::button::{Height, Variant, button};
use crate::kit::empty::empty_state;
use crate::kit::icon_button::icon_button;
use crate::kit::input::{Script, text_input};
use crate::kit::kbd::kbd;
use crate::kit::popover::{Popover, popover};
use crate::kit::row::menu_row;
use crate::kit::row::{list_row, row_content, row_icon, row_name};
use crate::kit::section::{divider, key_value, section, section_header};
use crate::kit::segmented::{choices, segmented};
use crate::kit::select::{MIXED, Wiring, select};
use crate::kit::slider::{Slide, slider};
use crate::kit::swatch::{chips, colour_dot, swatch};
use crate::kit::switch::switch;
use crate::kit::tooltip::Tip;
use crate::lists::{LIST_STRIP, effect_strip, live_effect_strip, strip_ink};
use crate::model::Shared;
use crate::nav::Nav;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme;
use aurion_core::{EffectKind, VariantArray as _};

/// The width of one column of the page.
const COLUMN: f32 = 360.;

/// Returns a line of components with the least room between them.
fn line() -> Div {
    div().flex().flex_wrap().items_center().gap(theme::SPACE_8)
}

/// Returns the buttons: each look at both heights, and one led by an icon.
fn buttons(cx: &Context<'_, Lights>) -> Div {
    let row = |height: Height, tag: &'static str| {
        line().children(Variant::VARIANTS.iter().map(|variant| {
            let (label, variant) = (variant.name(), *variant);
            button(
                ElementId::Name(SharedString::from(format!("{tag}-{label}"))),
                label,
                (variant, height),
                None,
                cx,
            )
        }))
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .child(row(Height::Compact, "compact"))
        .child(row(Height::Form, "form"))
        .child(line().child(button(
            "with-icon",
            "Look again",
            (Variant::Secondary, Height::Compact),
            Some(IconName::RefreshCw),
            cx,
        )))
}

/// Returns the icon buttons, key caps and badges.
fn marks(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let badges = Badge::VARIANTS.iter().map(|kind| {
        let text = match kind {
            Badge::Neutral => "Rainbow",
            Badge::Warn => "Needs setup",
            Badge::Code => "D_LED1",
        };
        badge(*kind, text, cx)
    });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .child(
            line()
                .child(icon_button(
                    "kit-off",
                    (IconName::Info, theme::ICON, Tip::new("Off")),
                    Selection::Unselected,
                    screen,
                    cx,
                ))
                .child(icon_button(
                    "kit-on",
                    (
                        IconName::ZapOff,
                        theme::ICON,
                        Tip::new("On").keys(Some("Ctrl+P")),
                    ),
                    Selection::Selected,
                    screen,
                    cx,
                ))
                .children(Action::Sidebar.shortcut().map(|keys| kbd(keys, cx)))
                .children(Action::Go(Nav::Lights).shortcut().map(|keys| kbd(keys, cx))),
        )
        .child(line().children(badges))
}

/// Returns the choosers: segmented controls, a select, a switch both ways and the slider.
fn choosers(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let motion = choices(|motion| match motion {
        Motion::Full => "60 fps",
        Motion::Reduced => "30 fps",
    });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .child(segmented(
            "kit-motion",
            &motion,
            screen.motion,
            |this, motion, _, cx| {
                if this.motion != motion {
                    this.toggle_motion(cx);
                }
            },
            (screen, cx),
        ))
        .child(div().w(px(COLUMN - 96.)).child(effects(screen, cx)))
        .child(
            line()
                .child(text_input(
                    (&screen.hex, screen.hex_entry, Script::Hex),
                    theme::HEX_INPUT_WIDTH,
                    window,
                    cx,
                ))
                .child(switch("kit-switch-on", "On", Selection::Selected, cx))
                .child(switch("kit-switch-off", "Off", Selection::Unselected, cx)),
        )
        .child(slider(
            (&screen.brightness, &screen.focus.brightness),
            "Brightness",
            Slide::Free,
            window,
            cx,
        ))
}

/// Returns the colour swatches, chosen and not, the white one edged where it is close to the
/// panel, the colour dots and the active theme's preview chips.
fn colours(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let swatches = theme::led_presets()
        .into_iter()
        .zip(&screen.focus.swatches)
        .enumerate()
        .map(|(index, ((name, colour), focus))| {
            let chosen = if index == 0 {
                Selection::Selected
            } else {
                Selection::Unselected
            };
            swatch((name.into(), name, colour), focus, chosen, cx)
        });
    line()
        .children(swatches)
        .child(colour_dot(pal(cx).warn, theme::DOT))
        .child(colour_dot(pal(cx).ok, theme::DOT))
        .child(chips(pal(cx), cx))
}

/// Returns the rows: list rows chosen and not, nested, a menu and an empty state.
fn rows(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let row = |key: &'static str, depth: u8, chosen: Selection, name: &'static str| {
        let content = move |level| {
            row_content()
                .child(row_icon(IconName::Wind, level, cx))
                .child(row_name(name, level, cx))
                .child(badge(Badge::Code, "D_LED1", cx))
        };
        list_row(
            (&ElementId::Name(key.into()), depth),
            chosen,
            content,
            screen,
            cx,
        )
        .mx(px(0.))
    };
    let menu_rows = [
        ("Open", IconName::ArrowRight),
        ("Copy USB id", IconName::Copy),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (label, glyph))| {
        let key = ElementId::NamedInteger("kit-menu".into(), u64::try_from(index).unwrap_or(0));
        let chosen = Selection::of(&index, &0);
        menu_row(
            &key,
            (Some(glyph), label.into(), None),
            (chosen, chosen),
            screen,
            cx,
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .child(row("kit-row-chosen", 0, Selection::Selected, "Chosen row"))
        .child(row("kit-row", 0, Selection::Unselected, "Row"))
        .child(row(
            "kit-row-nested",
            1,
            Selection::Unselected,
            "Nested row",
        ))
        .child(
            div()
                .pt(theme::SPACE_8)
                .child(popover(Popover::Kit, screen, cx).children(menu_rows)),
        )
        .child(div().pt(theme::SPACE_8).child(empty_state(
            "No lights found.",
            Some(button(
                "kit-empty",
                "Look again",
                (Variant::Ghost, Height::Compact),
                None,
                cx,
            )),
            cx,
        )))
}

/// Returns a column of sections.
fn column(sections: impl IntoIterator<Item = Div>) -> Div {
    div().flex().flex_col().w(px(COLUMN)).children(sections)
}

/// Returns the review page.
pub(crate) fn page(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let facts: AnyElement = div()
        .flex()
        .flex_col()
        .child(key_value("Key", "Value", cx))
        .child(key_value("USB id", "0CF2:A100", cx))
        .into_any_element();
    let action = button(
        "kit-action",
        "Action",
        (Variant::Ghost, Height::Compact),
        None,
        cx,
    )
    .into_any_element();
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .gap(theme::SPACE_24)
        .p(theme::SPACE_12)
        .bg(pal(cx).panel)
        .child(column([
            section("Buttons", None, buttons(cx), cx),
            section("Marks", None, marks(screen, cx), cx),
            section("Colours", None, colours(screen, cx), cx),
        ]))
        .child(column([
            section("Choosers", None, choosers(screen, window, cx), cx),
            section("Section header", Some(action), facts, cx),
            div().px(theme::SPACE_12).child(divider(cx)),
            div()
                .px(theme::SPACE_12)
                .child(section_header("Header alone", None, cx)),
        ]))
        .child(column([section("Rows", None, rows(screen, cx), cx)]))
}

/// Returns the effect chooser: a select whose trigger shows the chosen effect with its strip
/// running live, and whose menu shows each effect with its strip; "Mixed" while the devices
/// differ.
fn effects(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let chosen = match screen.shown(cx).effect {
        Shared::Same(effect) => Some(effect),
        Shared::None | Shared::Mixed => None,
    };
    let options = EffectKind::VARIANTS
        .iter()
        .map(|effect| (SharedString::from(effect.name()), *effect))
        .collect();
    let wiring = Wiring {
        state: |this| &mut this.selects.effect,
        pick: Lights::apply_effect,
        trails: Some((
            |effect, lights, app| {
                effect_strip(effect, strip_ink(lights.shown(app).colour, app)).into_any_element()
            },
            |effect, lights, app| {
                live_effect_strip(
                    &lights.live,
                    (effect, LIST_STRIP),
                    strip_ink(lights.shown(app).colour, app),
                )
                .into_any_element()
            },
        )),
        none: MIXED,
    };
    select(
        "effect",
        (options, chosen),
        (&screen.selects.effect, wiring),
        screen,
        cx,
    )
}
