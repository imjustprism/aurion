//! The settings window's About page: the banner, the app's mark and name, and its facts.

use gpui_kit::component::Icon;
use gpui_kit::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, div, px};
use strum::VariantArray as _;

use crate::app::Lights;
use crate::art;
use crate::icons::MARK;
use crate::palette::pal;
use crate::settings::{Category, Setting, fact};
use crate::theme::{self, Face};

/// The width of an About fact's key.
const FACT_KEY: f32 = 112.;
/// The About banner's height: the middle of the banner, cropped, never scaled.
const ABOUT_BANNER: f32 = 214.;
/// Where the ring sits in the About banner's picture, which the banner centres on it.
const ABOUT_RING: (f32, f32) = (640., 160.);
/// The About tile behind the mark, square.
const ABOUT_TILE: f32 = 48.;
/// The mark on the About tile.
const ABOUT_MARK: f32 = 32.;

/// Returns the About page: the banner, the app's mark and name, then each fact as a key and
/// its value, with no line on what it is.
pub(crate) fn page(cx: &Context<'_, Lights>) -> AnyElement {
    let (width, height) = art::ABOUT_SIZE;
    let facts = Setting::VARIANTS.iter().filter_map(|setting| {
        let (category, title, _) = setting.facts();
        let value = fact(*setting).filter(|_| category == Category::About)?;
        Some(
            Face::Ui
                .apply(div(), cx)
                .flex()
                .items_center()
                .h(theme::LIST_ROW)
                .child(
                    div()
                        .w(px(FACT_KEY))
                        .flex_shrink_0()
                        .text_color(pal(cx).text_3)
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
    let tile = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(ABOUT_TILE))
        .rounded(theme::RADIUS_CARD)
        .bg(pal(cx).stage)
        .child(
            Icon::default()
                .path(MARK)
                .size(px(ABOUT_MARK))
                .text_color(pal(cx).text),
        );
    div()
        .flex()
        .flex_col()
        .child(banner)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_12)
                .px(theme::SPACE_24 + theme::SPACE_4)
                .py(theme::SPACE_24)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::GUTTER)
                        .child(tile)
                        .child(Face::Display.apply(div(), cx).child("Aurion")),
                )
                .child(div().flex().flex_col().children(facts)),
        )
        .into_any_element()
}
