//! The status bar: the dock toggles, where the devices come from and the last change the model
//! refused on the left; the frame rate while something moves, the LED total and the version on
//! the right.

use gpui_kit::assets::IconName;
use gpui_kit::{
    ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::app::{Lights, Shown, Side};
use crate::kit::badge::{Badge, Dot, badge};
use crate::kit::icon_button::icon_button;
use crate::kit::tooltip::Tip;
use crate::live;
use crate::model;
use crate::nav::FOLD_KEYS;
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The room the frame rate takes, painted by the live layer while something moves: "999 fps".
const FPS_WIDTH: Pixels = px(56.);

/// Returns the toggle for the dock on `side`, bright while the dock is open.
fn toggle(screen: &Lights, side: Side, cx: &Context<'_, Lights>) -> impl IntoElement {
    let (id, glyph, tip, shown) = match side {
        Side::Left => (
            "toggle-left",
            IconName::PanelLeft,
            Tip::new("Toggle sidebar").keys(FOLD_KEYS),
            screen.left.shown,
        ),
        Side::Right => (
            "toggle-right",
            IconName::PanelRight,
            Tip::new("Toggle lighting dock"),
            screen.right.shown,
        ),
    };
    icon_button(
        id,
        (glyph, theme::SMALL_ICON, tip),
        Selection::of(&shown, &Shown::Open),
        screen,
        cx,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_dock(side, cx)))
}

/// Returns the status bar of `screen`.
pub(crate) fn bar(screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    let leds = model::counted(model::known_leds(screen.model.read(cx)), "LED", "LEDs");
    let fps = live::fps_slot(&screen.live)
        .w(FPS_WIDTH)
        .h(Face::Data.line());
    let data = |text: String| {
        Face::Data
            .apply(div(), cx)
            .text_color(pal(cx).text_3)
            .child(text)
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(theme::SPACE_12)
        .h(theme::STATUS_BAR)
        .pr(theme::SPACE_12)
        .bg(pal(cx).panel)
        .border_t(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .child(
            div()
                .flex()
                .child(toggle(screen, Side::Left, cx))
                .child(toggle(screen, Side::Right, cx)),
        )
        .child(
            div()
                .id("sample")
                .tooltip(Tip::new("Sample devices: nothing reaches your PC's lights yet").build())
                .child(badge(Badge::Info, "Sample", Dot::Shown, cx)),
        )
        .children(screen.refusal.map(|refusal| {
            let said = model::refusal(screen.model.read(cx), &refusal);
            Face::Small
                .apply(div(), cx)
                .min_w_0()
                .truncate()
                .text_color(pal(cx).red)
                .child(format!("Not changed: {said}."))
        }))
        .children(screen.chooser.failed.clone().map(|failed| {
            Face::Small
                .apply(div(), cx)
                .min_w_0()
                .truncate()
                .text_color(pal(cx).red)
                .child(failed)
        }))
        .child(div().flex_1())
        .child(fps)
        .child(data(leds))
        .child(data(env!("CARGO_PKG_VERSION").to_owned()))
}
