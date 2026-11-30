//! The Settings page: labelled rows under section headers, left-aligned and at most 560 px wide.

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, IntoElement, ParentElement as _, SharedString,
    Styled as _, div, px,
};
use strum::VariantArray as _;

use crate::app::{Choice, Lights, Motion};
use crate::kit::section::{key_value, section};
use crate::kit::select::{MIXED, Wiring, select};
use crate::kit::swatch::chips;
use crate::kit::switch::switch;
use crate::palette::SYSTEM;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// The width of a setting's control column.
const CONTROL_WIDTH: f32 = 200.;

/// A group of settings, a section of the Settings page and a row of its list in the sidebar;
/// [`strum::VariantArray::VARIANTS`] lists them in the page's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
pub(crate) enum Section {
    /// The theme.
    Appearance,
    /// Reduced LED animation.
    General,
    /// The version and what the app is built with.
    About,
}

impl Section {
    /// Returns the section's title.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::General => "General",
            Self::About => "About",
        }
    }
}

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

/// Returns the preview chips of theme `choice`; System's are those of the theme the system's
/// setting gives now.
fn preview(choice: Choice, screen: &Lights, cx: &App) -> AnyElement {
    chips(&screen.palette_of(choice, cx.window_appearance()), cx).into_any_element()
}

/// Returns the Appearance section: the theme select, System first, each with its chips.
fn appearance(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let options: Vec<(SharedString, Choice)> = std::iter::once((SYSTEM.into(), Choice::System))
        .chain(
            screen
                .themes
                .iter()
                .map(|(id, theme)| (theme.name.clone(), Choice::Theme(id))),
        )
        .collect();
    let wiring = Wiring {
        state: |this| &mut this.selects.theme,
        pick: Lights::choose_theme,
        trails: Some((preview, preview)),
        none: MIXED,
    };
    let theme = select(
        "theme",
        (options, Some(screen.choice)),
        (&screen.selects.theme, wiring),
        screen,
        cx,
    );
    section(
        Section::Appearance.name(),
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
        Section::General.name(),
        None,
        setting("Reduce LED animation to 30 fps", toggle, cx),
        cx,
    )
}

/// Returns the About section: the version, what the app is built with, where its devices
/// come from, and the file its preferences are kept in, the account's folders shown by name.
fn about(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    section(
        Section::About.name(),
        None,
        div()
            .flex()
            .flex_col()
            .child(key_value("Version", env!("CARGO_PKG_VERSION"), cx))
            .child(key_value("Interface", "GPUI through gpui-kit 0.11.0", cx))
            .child(key_value("Fonts", "IBM Plex, SIL OFL 1.1", cx))
            .child(key_value("Icons", "Lucide, ISC", cx))
            .child(key_value("Devices", "Samples", cx))
            .child(key_value(
                "Preferences",
                screen
                    .saver
                    .shown()
                    .unwrap_or("Not kept: no config folder")
                    .to_owned(),
                cx,
            )),
        cx,
    )
}

/// Returns the Settings page.
pub(crate) fn doc(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let sections = Section::VARIANTS
        .iter()
        .copied()
        .map(|section| match section {
            Section::Appearance => appearance(screen, cx),
            Section::General => general(screen, cx),
            Section::About => about(screen, cx),
        });
    div()
        .flex()
        .flex_col()
        .p(theme::SPACE_12)
        .max_w(theme::SETTINGS_WIDTH)
        .children(sections)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that every section is listed, in the order the page shows them.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn every_section_is_listed_once() {
        let position = |section: Section| match section {
            Section::Appearance => 0,
            Section::General => 1,
            Section::About => 2,
        };
        for (index, section) in Section::VARIANTS.iter().copied().enumerate() {
            assert_eq!(position(section), index);
        }
    }
}
