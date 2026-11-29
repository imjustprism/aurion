//! The button: a sentence-case label, optionally led by an icon, in one of four looks.

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::icons::icon;
use crate::palette::pal;
use crate::theme::{self, Face};

/// How a button looks, by how much it matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Variant {
    /// The one main action of a view, in the theme's primary colours.
    Primary,
    /// Another action, outlined.
    Secondary,
    /// A quiet action: no outline, a fill under the pointer.
    Ghost,
    /// A quiet action that removes or resets something, in red.
    DangerGhost,
}

/// How tall a button is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Height {
    /// 24 px, the default in docks, toolbars and pages.
    Compact,
    /// 28 px, in forms.
    Form,
}

/// Returns a `variant` button `height` tall labelled `label`, led by `leading` when given; the
/// caller adds what it does.
pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    (variant, height): (Variant, Height),
    leading: Option<IconName>,
    cx: &App,
) -> Button {
    let label = label.into();
    let palette = pal(cx);
    let button = Face::Label
        .apply(Button::new(id), cx)
        .accessibility_label(label.clone())
        .flex_shrink_0()
        .gap(theme::SPACE_6)
        .h(match height {
            Height::Compact => theme::COMPACT,
            Height::Form => theme::FORM,
        })
        .px(theme::SPACE_8 + theme::SPACE_2)
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .cursor_pointer()
        .focus_visible(|style| style.border_color(palette.border_strong));
    let button = match variant {
        Variant::Primary => button
            .bg(palette.primary)
            .border_color(palette.primary)
            .text_color(palette.on_primary)
            .hover(|style| style.opacity(0.88))
            .active(|style| style.opacity(0.76)),
        Variant::Secondary => button
            .border_color(palette.border_strong)
            .hover(|style| style.bg(palette.elevated))
            .active(|style| style.bg(palette.selected)),
        Variant::Ghost | Variant::DangerGhost => button
            .border_color(gpui_kit::transparent_black())
            .text_color(match variant {
                Variant::DangerGhost => palette.red,
                Variant::Primary | Variant::Secondary | Variant::Ghost => palette.text,
            })
            .hover(|style| style.bg(palette.elevated))
            .active(|style| style.bg(palette.selected)),
    };
    button
        .children(leading.map(|glyph| icon(glyph, theme::SMALL_ICON)))
        .child(label)
}
