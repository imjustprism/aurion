//! The Settings tab: labelled rows under section headers, left-aligned and at most 560 px wide.

use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, IntoElement, ParentElement as _, SharedString,
    Styled as _, div, px,
};

use crate::app::{Choice, Lights, Motion};
use crate::kit::section::{divider, key_value, section};
use crate::kit::select::{Wiring, select};
use crate::kit::switch::switch;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The width of a setting's control column.
const CONTROL_WIDTH: f32 = 200.;

/// Returns one setting: `label` on the left, `control` on the right.
fn setting(label: &'static str, control: impl IntoElement, cx: &Context<'_, Lights>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_12)
        .h(theme::FORM)
        .child(Face::Ui.apply(div(), cx).child(label))
        .child(control)
}

/// Returns the Appearance section: the theme select, System first.
fn appearance(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let options: Vec<(SharedString, Choice)> = std::iter::once(("System".into(), Choice::System))
        .chain(
            screen
                .themes
                .iter()
                .enumerate()
                .map(|(index, theme)| (theme.name.clone(), Choice::Theme(index))),
        )
        .collect();
    let wiring = Wiring {
        state: |this| &mut this.selects.theme,
        pick: Lights::choose_theme,
        trails: None,
    };
    let theme = select(
        "theme",
        (options, Some(screen.choice)),
        (&screen.selects.theme, wiring),
        screen,
        cx,
    );
    section(
        "Appearance",
        None,
        setting("Theme", div().w(px(CONTROL_WIDTH)).child(theme), cx),
        cx,
    )
}

/// Returns the General section: reduced LED animation.
fn general(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let reduced = Selection::of(&screen.motion, &Motion::Reduced);
    let toggle = switch(
        "reduce-motion",
        "Reduce LED animation",
        reduced,
        screen.accent,
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_motion(cx)));
    section(
        "General",
        None,
        setting("Reduce LED animation to 30 fps", toggle, cx),
        cx,
    )
}

/// Returns the About section: the version, what the app is built with, and where its devices
/// come from.
fn about(cx: &Context<'_, Lights>) -> Div {
    section(
        "About",
        None,
        div()
            .flex()
            .flex_col()
            .child(key_value("Version", env!("CARGO_PKG_VERSION"), cx))
            .child(key_value("Interface", "GPUI through gpui-kit 0.11.0", cx))
            .child(key_value("Fonts", "IBM Plex, SIL OFL 1.1", cx))
            .child(key_value("Icons", "Lucide, ISC", cx))
            .child(key_value("Devices", "Samples", cx)),
        cx,
    )
}

/// Returns the Settings tab.
pub(crate) fn doc(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .p(theme::SPACE_12)
        .max_w(theme::SETTINGS_WIDTH)
        .child(appearance(screen, cx))
        .child(divider(cx))
        .child(general(screen, cx))
        .child(divider(cx))
        .child(about(cx))
        .into_any_element()
}
