//! The context menu: the popover's rows under the row the pointer pressed, each one action.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    MouseDownEvent, ParentElement as _, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, point,
};

use crate::app::Lights;
use crate::kit::kbd;
use crate::kit::popover::{Popover, popover};
use crate::kit::row::menu_row;
use crate::kit::section::divider;
use crate::selection::Selection;
use crate::theme;

/// What a menu item does.
pub(crate) type Action = Box<dyn Fn(&mut Lights, &mut Window, &mut Context<'_, Lights>)>;

/// One action of a menu.
pub(crate) struct Item {
    /// Its icon.
    pub(crate) icon: IconName,
    /// What it says.
    pub(crate) label: SharedString,
    /// The shortcut that does the same, shown muted at the right, if there is one.
    pub(crate) keys: Option<&'static str>,
    /// What it does.
    pub(crate) run: Action,
}

/// Where a menu opens from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Anchor {
    /// A pointer press at this point, somewhere on the row or button pressed.
    Press(Point<Pixels>),
    /// This point under the button, from the keyboard.
    Under(Point<Pixels>),
}

impl Anchor {
    /// Returns where `event` opens a menu from: the button's bottom-left from the keyboard,
    /// else where the press went down.
    pub(crate) fn of(event: &ClickEvent) -> Self {
        match event {
            ClickEvent::Keyboard(_) => Self::Under(event.position()),
            ClickEvent::Mouse(click) => Self::Press(click.down.position),
            ClickEvent::Touch(_) => Self::Press(event.position()),
        }
    }

    /// Returns whether a click from here opens its menu: not when the same press, which went
    /// down at `dismissed`, just closed it, so a press on an open menu's button closes it.
    pub(crate) fn reopens(self, dismissed: Option<Point<Pixels>>) -> bool {
        match (self, dismissed) {
            (Self::Press(at), Some(closed)) => at != closed,
            (Self::Press(_) | Self::Under(_), _) => true,
        }
    }

    /// Returns the menu's corner: a row's height under a press, so the menu opens below the
    /// row or button pressed, or the point under the button itself. Near the window's bottom
    /// the menu is pushed up to stay in it, and may then cover the row.
    pub(crate) fn corner(self) -> Point<Pixels> {
        match self {
            Self::Press(pointer) => point(pointer.x, pointer.y + theme::ROW),
            Self::Under(corner) => corner,
        }
    }
}

/// Returns the menu `which` of `groups` opened from `at`, its corner [`Anchor::corner`], a
/// hairline between groups; choosing an item, or pressing outside, closes it through `close`.
pub(crate) fn menu(
    (which, at): (Popover, Anchor),
    groups: Vec<Vec<Item>>,
    close: fn(&mut Lights),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut index = 0_u64;
    for (place, group) in groups.into_iter().enumerate() {
        if place > 0 {
            rows.push(divider(cx).my(theme::SPACE_4).into_any_element());
        }
        for item in group {
            let key = ElementId::NamedInteger("menu".into(), index);
            index = index.saturating_add(1);
            let states = (Selection::Unselected, Selection::Unselected);
            let keys = item.keys.map(|keys| kbd::shortcut(keys, cx));
            let run = item.run;
            let row = menu_row(
                &key,
                (Some(item.icon), item.label, keys),
                states,
                screen,
                cx,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
                close(this);
                run(this, win, cx);
                cx.notify();
            }));
            rows.push(row.into_any_element());
        }
    }
    deferred(
        anchored()
            .position(at.corner())
            .snap_to_window_with_margin(theme::SPACE_8)
            .child(
                popover(which, screen, cx)
                    .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        close(this);
                        this.dismissed = Some(event.position);
                        cx.notify();
                    }))
                    .children(rows),
            ),
    )
    .with_priority(1)
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::*;

    /// Checks that a press on an open menu's button, which closed the menu as it went down,
    /// leaves it closed, while another press or the keyboard opens it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_press_on_the_open_menus_button_closes_it() {
        let here = point(px(18.), px(16.));
        assert!(!Anchor::Press(here).reopens(Some(here)));
        assert!(Anchor::Press(here).reopens(Some(point(px(400.), px(300.)))));
        assert!(Anchor::Press(here).reopens(None));
        assert!(Anchor::Under(here).reopens(Some(here)));
    }

    /// Checks that a menu opens a whole row under the press, so a press at a row's very top
    /// still leaves the row's label in view.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_menu_opens_below_the_row_pressed() {
        let press = Anchor::Press(point(px(110.), px(404.)));
        assert_eq!(press.corner(), point(px(110.), px(432.)));
        assert_eq!(
            Anchor::Press(point(px(0.), px(0.))).corner(),
            point(px(0.), px(28.))
        );
        let under = Anchor::Under(point(px(295.), px(28.)));
        assert_eq!(under.corner(), point(px(295.), px(28.)));
        assert!(matches!(
            Anchor::of(&ClickEvent::default()),
            Anchor::Under(_)
        ));
    }
}
