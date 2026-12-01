//! The button: a sentence-case label, optionally led by an icon, in one of four looks, filled
//! and borderless.

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::icons::icon;
use crate::palette::{Fill, fill, pal};
use crate::theme::{self, Face};

/// How a button looks, by how much it matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::VariantArray)]
pub(crate) enum Variant {
    /// The one main action of a view, in the theme's primary colours.
    Primary,
    /// The single action of a state that needs the user, such as Save counts, in the
    /// attention colour.
    Attention,
    /// Another action, on the selected fill.
    Secondary,
    /// A quiet action: no outline, a fill under the pointer.
    Ghost,
}

impl Variant {
    /// Returns the look's name, as the kit page labels it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Primary => "Primary",
            Self::Attention => "Attention",
            Self::Secondary => "Secondary",
            Self::Ghost => "Ghost",
        }
    }
}

/// How tall a button is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Height {
    /// 24 px, inside a floating layer.
    Compact,
    /// 32 px, on a page and in forms.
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
    let button = Face::Strong
        .apply(Button::new(id), cx)
        .accessibility_label(label.clone())
        .flex_shrink_0()
        .gap(theme::SPACE_8)
        .h(match height {
            Height::Compact => theme::COMPACT,
            Height::Form => theme::FORM,
        })
        .px(theme::SPACE_12)
        .rounded(theme::RADIUS)
        .border(theme::HAIRLINE)
        .border_color(gpui_kit::transparent_black())
        .cursor_pointer()
        .focus_visible(|style| style.border_color(palette.border_strong));
    let button = match variant {
        Variant::Primary => button
            .bg(palette.primary)
            .text_color(palette.on_primary)
            .hover(|style| style.opacity(0.88))
            .active(|style| style.opacity(0.76)),
        Variant::Attention => button
            .bg(palette.attention)
            .text_color(palette.on_attention)
            .hover(|style| style.opacity(0.88))
            .active(|style| style.opacity(0.76)),
        Variant::Secondary => button
            .bg(fill(palette, Fill::Selected))
            .text_color(palette.text)
            .hover(|style| style.bg(fill(palette, Fill::Track)))
            .active(|style| style.opacity(0.76)),
        Variant::Ghost => button
            .text_color(palette.text)
            .hover(|style| style.bg(fill(palette, Fill::Control)))
            .active(|style| style.bg(fill(palette, Fill::Selected))),
    };
    button
        .children(leading.map(|glyph| icon(glyph, theme::ICON)))
        .child(label)
}
