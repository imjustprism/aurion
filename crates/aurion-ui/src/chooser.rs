//! The profile chooser in the titlebar: a select of the profiles with a mark while the lights
//! differ from the one shown, and a menu to save, save as, rename, duplicate and delete.
//!
//! Naming a profile and confirming a delete open small popovers under the chooser. Every change
//! goes through [`crate::profiles::Shelf`], which writes the files; applying a profile goes
//! through the model's commands.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseDownEvent, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, anchored, deferred, div, px,
};

use crate::app::Lights;
use crate::kit::button::{Height, Variant, button};
use crate::kit::icon_button::icon_button;
use crate::kit::input::{Entry, Script, text_input};
use crate::kit::menu::{Anchor, Item, menu};
use crate::kit::popover::{Popover, popover};
use crate::kit::select::{Wiring, select};
use crate::kit::swatch::colour_dot;
use crate::kit::tooltip::{Show, Tip};
use crate::palette::pal;
use crate::profiles::{ProfileId, ShelfError};
use crate::selection::Selection;
use crate::theme::{self, Face};

/// What the chooser's select shows while no profile is shown.
const NO_PROFILE: &str = "No profile";
/// The chooser's width.
const WIDTH: f32 = 184.;
/// A naming or confirming popover's width.
const POPOVER_WIDTH: f32 = 264.;

/// What a name typed in the naming popover is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// A new profile holding the lights as they are.
    SaveAs,
    /// A new name for a profile.
    Rename(ProfileId),
}

/// The naming popover while it is open.
pub(crate) struct Naming {
    /// What the name is for.
    ask: Ask,
    /// The input holding the name.
    input: Entity<InputState>,
    /// Why the last name was refused, if it was.
    refusal: Option<String>,
    /// The input's Enter and Escape subscription, held while the popover is open.
    _subscription: Subscription,
}

/// The chooser's open popovers and its last refusal.
#[derive(Default)]
pub(crate) struct Chooser {
    /// The actions menu while it is open, and where.
    pub(crate) menu: Option<Anchor>,
    /// The naming popover while it is open.
    pub(crate) naming: Option<Naming>,
    /// The profile whose delete waits for a yes.
    pub(crate) confirm: Option<ProfileId>,
    /// The last change to the profiles that failed, said in the page header until the next.
    pub(crate) failed: Option<SharedString>,
}

impl Lights {
    /// Shows profile `id`: applies its lighting and places to the devices here, reporting once
    /// the devices it names that are not.
    pub(crate) fn pick_profile(
        &mut self,
        id: ProfileId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(profile) = self.shelf.get(id) else {
            return;
        };
        let (commands, absent) = profile.commands(self.model.read(cx));
        let name = profile.name.clone();
        self.refusal = None;
        for command in &commands {
            if let Err(refusal) = self.apply(command, cx) {
                self.refusal = Some(refusal);
            }
        }
        if !absent.is_empty() {
            let ids: Vec<String> = absent.iter().map(|gone| gone.get().to_string()).collect();
            crate::report(&format!(
                "profile \"{}\": devices {} are not connected; applied to the rest",
                name.escape_debug(),
                ids.join(", ")
            ));
        }
        self.shelf.active = Some(id);
        self.sync_controls(window, cx);
        cx.notify();
    }

    /// Records the outcome of a change to the profiles for the page header.
    fn kept<T>(&mut self, outcome: Result<T, ShelfError>, cx: &mut Context<'_, Self>) {
        self.chooser.failed = outcome
            .err()
            .map(|error| format!("Profile not saved: {error}.").into());
        cx.notify();
    }

    /// Saves the lights over the profile shown.
    fn save_profile(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.shelf.active {
            let saved = self.shelf.save(id, self.model.read(cx));
            self.kept(saved, cx);
        }
    }

    /// Copies the profile shown under a free name, and shows the copy.
    fn duplicate_profile(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.shelf.active {
            let copied = self.shelf.duplicate(id);
            self.kept(copied, cx);
        }
    }

    /// Deletes the profile waiting for a yes.
    fn delete_profile(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.chooser.confirm.take() {
            let deleted = self.shelf.delete(id);
            self.kept(deleted, cx);
        }
    }

    /// Opens the naming popover for `ask`, holding the profile's name when renaming, focused.
    fn start_naming(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<'_, Self>) {
        let held = match ask {
            Ask::SaveAs => String::new(),
            Ask::Rename(id) => self
                .shelf
                .get(id)
                .map(|profile| profile.name.clone())
                .unwrap_or_default(),
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Profile name")
                .default_value(held)
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, win, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.commit_naming(win, cx);
                }
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.chooser.naming = Some(Naming {
            ask,
            input,
            refusal: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Takes the typed name: saves a new profile or renames one, or says why not and keeps
    /// the popover open.
    fn commit_naming(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(naming) = self.chooser.naming.as_ref() else {
            return;
        };
        let name = naming.input.read(cx).value().to_string();
        let outcome = match naming.ask {
            Ask::SaveAs => self.shelf.save_as(&name, self.model.read(cx)),
            Ask::Rename(id) => self.shelf.rename(id, &name),
        };
        match outcome {
            Ok(_) => self.chooser.naming = None,
            Err(error) => {
                if let Some(open) = self.chooser.naming.as_mut() {
                    open.refusal = Some(format!("{error}."));
                }
            }
        }
        cx.notify();
    }

    /// Closes the chooser's popovers without changing anything.
    fn close_chooser(&mut self, cx: &mut Context<'_, Self>) {
        self.chooser.naming = None;
        self.chooser.confirm = None;
        self.chooser.menu = None;
        cx.notify();
    }
}

/// Returns the mark the trigger shows after profile `id`'s name while the lights differ from it.
fn modified(id: ProfileId, screen: &Lights, cx: &App) -> AnyElement {
    let differs = screen
        .shelf
        .get(id)
        .is_some_and(|profile| profile.differs(screen.model.read(cx)));
    div()
        .flex_shrink_0()
        .children(differs.then(|| colour_dot(pal(cx).text_2, theme::DOT)))
        .into_any_element()
}

/// Returns the menu of actions on the profiles, opened from `at`.
fn actions(at: Anchor, screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let mut items = vec![Item {
        icon: IconName::Plus,
        label: "Save as new profile".into(),
        keys: None,
        run: Box::new(|this, win, app| this.start_naming(Ask::SaveAs, win, app)),
    }];
    if let Some(id) = screen.shelf.active {
        items.extend([
            Item {
                icon: IconName::Save,
                label: "Save".into(),
                keys: None,
                run: Box::new(|this, _, app| this.save_profile(app)),
            },
            Item {
                icon: IconName::Pencil,
                label: "Rename".into(),
                keys: None,
                run: Box::new(move |this, win, app| this.start_naming(Ask::Rename(id), win, app)),
            },
            Item {
                icon: IconName::Copy,
                label: "Duplicate".into(),
                keys: None,
                run: Box::new(|this, _, app| this.duplicate_profile(app)),
            },
            Item {
                icon: IconName::Trash,
                label: "Delete".into(),
                keys: None,
                run: Box::new(move |this, _, app| {
                    this.chooser.confirm = Some(id);
                    app.notify();
                }),
            },
        ]);
    }
    menu(
        (Popover::ProfileMenu, at),
        vec![items],
        |this| this.chooser.menu = None,
        screen,
        cx,
    )
}

/// Returns a popover under the chooser holding `content`, closed by a press outside it.
fn under(content: Div, screen: &Lights, cx: &Context<'_, Lights>) -> impl IntoElement {
    deferred(
        anchored().snap_to_window_with_margin(theme::SPACE_8).child(
            popover(Popover::ProfileForm, screen, cx)
                .mt(theme::SPACE_4)
                .w(px(POPOVER_WIDTH))
                .p(theme::SPACE_12)
                .gap(theme::SPACE_8)
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.close_chooser(cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_chooser(cx);
                        cx.stop_propagation();
                    }
                }))
                .child(content),
        ),
    )
    .with_priority(2)
}

/// Returns a row of a primary and a cancel button, the primary saying `yes` and doing `run`.
fn answers(
    yes: &'static str,
    run: fn(&mut Lights, &mut Window, &mut Context<'_, Lights>),
    cx: &Context<'_, Lights>,
) -> Div {
    div()
        .flex()
        .justify_end()
        .gap(theme::SPACE_6)
        .child(
            button(
                "chooser-cancel",
                "Cancel",
                (Variant::Ghost, Height::Compact),
                None,
                cx,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_chooser(cx))),
        )
        .child(
            button(
                "chooser-yes",
                yes,
                (Variant::Primary, Height::Compact),
                None,
                cx,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| run(this, win, cx))),
        )
}

/// Returns the naming popover's content.
fn naming(open: &Naming, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let (title, yes) = match open.ask {
        Ask::SaveAs => ("Save the lights as a new profile", "Save"),
        Ask::Rename(_) => ("Rename the profile", "Rename"),
    };
    let entry = if open.refusal.is_some() {
        Entry::Refused
    } else {
        Entry::Fine
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .child(Face::Small.apply(div(), cx).child(title))
        .child(text_input(
            (&open.input, entry, Script::Words),
            px(POPOVER_WIDTH - 26.),
            window,
            cx,
        ))
        .children(open.refusal.clone().map(|why| {
            Face::Small
                .apply(div(), cx)
                .text_color(pal(cx).red)
                .child(why)
        }))
        .child(answers(yes, Lights::commit_naming, cx))
}

/// Returns the delete confirmation's content for profile `id`.
fn confirm(id: ProfileId, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let name = screen
        .shelf
        .get(id)
        .map_or_else(String::new, |profile| profile.name.clone());
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_8)
        .child(
            Face::Ui
                .apply(div(), cx)
                .child(format!("Delete \u{201c}{name}\u{201d}?")),
        )
        .child(
            Face::Small
                .apply(div(), cx)
                .child("Its file is removed; the lights stay as they are."),
        )
        .child(answers("Delete", |this, _, cx| this.delete_profile(cx), cx))
}

/// Returns the tooltip of the profile actions button: hidden while its menu is open, so it
/// never sits over the menu.
fn actions_tip(menu: Option<Anchor>) -> Tip {
    Tip::new("Profile actions").show(match menu {
        Some(_) => Show::Hidden,
        None => Show::Always,
    })
}

/// Returns the chooser: the profile select, the actions button, and whichever of its popovers
/// is open.
pub(crate) fn chooser(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let options = screen
        .shelf
        .iter()
        .map(|(id, profile)| (SharedString::from(profile.name.clone()), id))
        .collect();
    let wiring = Wiring {
        state: |this| &mut this.selects.profile,
        pick: Lights::pick_profile,
        trails: Some((|_, _, _| div().into_any_element(), modified)),
        none: NO_PROFILE,
    };
    let picker = select(
        "profile",
        (options, screen.shelf.active),
        (&screen.selects.profile, wiring),
        screen,
        cx,
    );
    let more = icon_button(
        "profile-actions",
        (
            IconName::Ellipsis,
            theme::ICON,
            actions_tip(screen.chooser.menu),
        ),
        Selection::of(&screen.chooser.menu.is_some(), &true),
        screen,
        cx,
    )
    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
        this.chooser.menu = Some(Anchor::of(event));
        cx.notify();
    }));
    let popup = match (&screen.chooser.naming, screen.chooser.confirm) {
        (Some(open), _) => Some(under(naming(open, window, cx), screen, cx).into_any_element()),
        (None, Some(id)) => Some(under(confirm(id, screen, cx), screen, cx).into_any_element()),
        (None, None) => None,
    };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
        .child(
            div()
                .flex()
                .flex_col()
                .w(px(WIDTH))
                .child(picker)
                .children(popup.map(|open| div().child(open))),
        )
        .child(more)
        .children(screen.chooser.menu.map(|at| actions(at, screen, cx)))
}

#[cfg(test)]
mod tests {
    use gpui_kit::point;

    use super::*;

    /// Checks the profile actions tooltip: shown while the menu is closed, hidden while it is
    /// open, still naming the button either way.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_actions_tip_hides_while_its_menu_is_open() {
        let attach = |count: u8, _: Tip| count + 1;
        assert_eq!(actions_tip(None).when_shown(0, attach), 1);
        let open = actions_tip(Some(Anchor::Press(point(px(295.), px(15.)))));
        assert_eq!(open.text(), "Profile actions");
        assert_eq!(open.when_shown(0, attach), 0);
    }
}
