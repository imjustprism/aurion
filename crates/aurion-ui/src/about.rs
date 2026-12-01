//! The settings window's About page: the banner, a divider under it, the app's mark, name and
//! version, and its facts.

use gpui_kit::component::Icon;
use gpui_kit::{
    AnyElement, Context, IntoElement as _, ParentElement as _, Pixels, Styled as _, div, px,
};
use strum::VariantArray as _;

use crate::app::Lights;
use crate::art;
use crate::icons::MARK;
use crate::kit::section::divider;
use crate::palette::pal;
use crate::settings::{Category, Setting, fact};
use crate::theme::{self, Face};

/// The width of an About fact's key.
const FACT_KEY: f32 = 96.;
/// The About banner's height: the middle of the banner, cropped, never scaled.
const ABOUT_BANNER: f32 = 168.;
/// Where the ring sits in the About banner's picture, which the banner centres on it.
const ABOUT_RING: (f32, f32) = (480., 160.);
/// The room between the name and the facts, as the board draws it.
const FACTS_GAP: Pixels = px(20.);
/// The mark beside the app's name.
const ABOUT_MARK: f32 = 24.;

/// Returns whether About lists `setting` as a fact: every one but the version, which the
/// mark already shows.
const fn listed(setting: Setting) -> bool {
    match setting {
        Setting::Version => false,
        Setting::Theme
        | Setting::Material
        | Setting::Transparency
        | Setting::ReduceMotion
        | Setting::Preferences
        | Setting::Interface
        | Setting::Fonts
        | Setting::Icons
        | Setting::Devices => true,
    }
}

/// Returns the About page of `screen`: the banner over a 1 px divider, the mark with the name
/// and version, then each other fact as a key and its value.
pub(crate) fn page(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let (width, height) = art::ABOUT_SIZE;
    let facts = Setting::VARIANTS
        .iter()
        .filter(|setting| listed(**setting))
        .filter_map(|setting| {
            let (category, title, _) = setting.facts();
            let value =
                fact(*setting, screen.service.link()).filter(|_| category == Category::About)?;
            Some(
                Face::Ui
                    .apply(div(), cx)
                    .flex()
                    .items_center()
                    .h(theme::ROW)
                    .child(
                        div()
                            .w(px(FACT_KEY))
                            .flex_shrink_0()
                            .text_color(pal(cx).text_2)
                            .child(title),
                    )
                    .child(div().min_w_0().truncate().child(value)),
            )
        });
    let banner = div()
        .relative()
        .h(px(ABOUT_BANNER))
        .overflow_hidden()
        .bg(pal(cx).stage)
        .child(
            gpui_kit::img(art::about())
                .absolute()
                .left(gpui_kit::relative(0.5))
                .ml(px(-ABOUT_RING.0))
                .top(px(ABOUT_BANNER / 2. - ABOUT_RING.1))
                .w(px(width))
                .h(px(height)),
        );
    let version = fact(Setting::Version, screen.service.link()).unwrap_or_default();
    let name = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_12)
        .child(
            Icon::default()
                .path(MARK)
                .size(px(ABOUT_MARK))
                .text_color(pal(cx).text),
        )
        .child(Face::Display.apply(div(), cx).child("Aurion"))
        .child(
            Face::Data
                .apply(div(), cx)
                .ml(theme::SPACE_4)
                .text_color(pal(cx).text_2)
                .child(version),
        );
    div()
        .flex()
        .flex_col()
        .child(banner)
        .child(divider(cx))
        .child(
            div()
                .flex()
                .flex_col()
                .px(theme::SPACE_48)
                .py(theme::SPACE_32)
                .child(name)
                .child(div().flex().flex_col().mt(FACTS_GAP).children(facts)),
        )
        .into_any_element()
}
