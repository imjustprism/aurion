//! The context menu: the popover's rows at the pointer, each one action.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    MouseDownEvent, ParentElement as _, Pixels, Point, StatefulInteractiveElement as _, Window,
    anchored, deferred,
};

use crate::app::Lights;
use crate::kit::popover::popover;
use crate::kit::row::menu_row;
use crate::selection::Selection;
use crate::theme;

/// What a menu item does.
pub(crate) type Action = Box<dyn Fn(&mut Lights, &mut Window, &mut Context<'_, Lights>)>;

/// One action of a menu.
pub(crate) struct Item {
    /// Its icon.
    pub(crate) icon: IconName,
    /// What it says.
    pub(crate) label: &'static str,
    /// What it does.
    pub(crate) run: Action,
}

/// Returns the menu of `items` with its corner at `at`; choosing one, or pressing outside,
/// closes it through `close`.
pub(crate) fn menu(
    at: Point<Pixels>,
    items: Vec<Item>,
    close: fn(&mut Lights),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let rows = items.into_iter().enumerate().map(|(index, item)| {
        let key = ElementId::NamedInteger("menu".into(), u64::try_from(index).unwrap_or(0));
        let states = (Selection::Unselected, Selection::Unselected);
        menu_row(
            &key,
            (Some(item.icon), item.label.into(), None),
            states,
            screen,
            cx,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
            close(this);
            (item.run)(this, win, cx);
            cx.notify();
        }))
    });
    deferred(
        anchored()
            .position(at)
            .snap_to_window_with_margin(theme::SPACE_8)
            .child(
                popover(cx)
                    .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        close(this);
                        cx.notify();
                    }))
                    .children(rows),
            ),
    )
    .with_priority(1)
    .into_any_element()
}
