//! The segmented control: two to four exclusive options in a tray, the chosen one raised.

use gpui_kit::base::Button;
use gpui_kit::{
    ClickEvent, Context, Div, ElementId, InteractiveElement as _, ParentElement as _, Styled as _,
    Window, div,
};

use crate::app::Lights;
use crate::kit::ink::{label_ink, lit};
use crate::palette::pal;
use crate::selection::Selection;
use crate::theme::{self, Face};

/// Returns every value of `T` with its words from `name`, in declaration order, as a
/// segmented control or a select lists them.
pub(crate) fn choices<T: strum::VariantArray + Copy>(
    name: fn(T) -> &'static str,
) -> Vec<(&'static str, T)> {
    T::VARIANTS
        .iter()
        .map(|value| (name(*value), *value))
        .collect()
}

/// Returns the segmented control `id` over `options`, each a label and its value, with
/// `chosen` raised; clicking an option calls `pick` with its value.
pub(crate) fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(&'static str, T)],
    chosen: T,
    pick: impl Fn(&mut Lights, T, &mut Window, &mut Context<'_, Lights>) + Copy + 'static,
    (screen, cx): (&Lights, &Context<'_, Lights>),
) -> Div {
    let segments = options.iter().enumerate().map(|(index, (label, value))| {
        let value = *value;
        let state = Selection::of(&value, &chosen);
        let key = ElementId::NamedInteger(id.into(), u64::try_from(index).unwrap_or(0));
        let (button, level) = lit(Button::new(key.clone()), &key, state, screen, cx);
        let button = Face::Small
            .apply(button, cx)
            .accessibility_label(*label)
            .flex_1()
            .h_full()
            .px(theme::SPACE_8)
            .rounded(theme::RADIUS_SMALL)
            .border(theme::HAIRLINE)
            .border_color(gpui_kit::transparent_black())
            .text_color(label_ink(level, cx))
            .cursor_pointer()
            .focus_visible(|style| style.border_color(pal(cx).border_strong))
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| pick(this, value, win, cx)))
            .child(*label);
        if state.is_selected() {
            button.bg(pal(cx).elevated)
        } else {
            button
        }
    });
    div()
        .flex()
        .flex_shrink_0()
        .h(theme::FIELD)
        .p(theme::SPACE_2)
        .gap(theme::SPACE_2)
        .rounded(theme::RADIUS)
        .bg(pal(cx).field)
        .border(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .children(segments)
}
