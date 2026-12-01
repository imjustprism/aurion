//! The states that take a light's page instead of its controls.
//!
//! No device, a device waiting for its LED counts, one not driven now and one Aurion cannot
//! drive. Each is a short block in the middle of the card: a title, one quiet line on what is
//! true, and the one action there is, if any.

use aurion_proto::{Device, Status};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, Window, div,
    img, px,
};

use crate::app::Lights;
use crate::art;
use crate::centre::{centred, head};
use crate::kit::button::{Height, Variant, button};
use crate::model;
use crate::palette::pal;
use crate::service::Link;
use crate::setup;
use crate::theme::{self, Face};

/// The width of a state's block, so its line wraps as the design sets it.
const BLOCK: f32 = 400.;
/// The side the empty card's picture is shown at, as the board draws it.
const PICTURE: f32 = 200.;

/// Returns the quiet button `id` that searches for devices again.
pub(crate) fn look_again(id: &'static str, cx: &Context<'_, Lights>) -> Button {
    button(
        id,
        "Look again",
        (Variant::Secondary, Height::Form),
        Some(IconName::RefreshCw),
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.look_again(win, cx)))
}

/// What the empty card says for the link's state `link`: its title, its line and its button.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Empty {
    /// The title.
    title: &'static str,
    /// The line under it.
    line: String,
    /// The one action, if there is one.
    action: Option<Act>,
}

/// The action an empty card offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Link to the service again, which starts it when none runs.
    StartService,
    /// Look for devices again.
    LookAgain,
}

/// Returns what the empty card says while the link is `link`.
fn empty_words(link: &Link) -> Empty {
    match link {
        Link::Samples | Link::Connected => Empty {
            title: "No supported device is connected",
            line: "Aurion looks for its devices when it starts and when you ask.".to_owned(),
            action: Some(Act::LookAgain),
        },
        Link::Connecting => Empty {
            title: "Connecting to the lighting service",
            line: "Aurion reaches your devices through it.".to_owned(),
            action: None,
        },
        Link::Failed(why) => Empty {
            title: "The lighting service isn't reachable",
            line: format!("Aurion reaches your devices through it. It said: {why}."),
            action: Some(Act::StartService),
        },
    }
}

/// Returns the card with no devices: the picture of a scan, what is true and the one action
/// there is, in the middle.
pub(crate) fn empty(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let words = empty_words(screen.service.link());
    let action = words.action.map(|act| match act {
        Act::LookAgain => look_again("look-again", cx),
        Act::StartService => button(
            "start-service",
            "Start the service",
            (Variant::Attention, Height::Form),
            None,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.look_again(win, cx))),
    });
    let block = div()
        .flex()
        .flex_col()
        .items_center()
        .w(px(BLOCK))
        .child(img(art::empty()).size(px(PICTURE)).opacity(0.85))
        .child(
            Face::Display
                .apply(div(), cx)
                .mt(theme::SPACE_24)
                .text_center()
                .child(words.title),
        )
        .child(
            Face::Ui
                .apply(div(), cx)
                .mt(theme::SPACE_4)
                .text_center()
                .text_color(pal(cx).text_2)
                .child(words.line),
        )
        .children(action.map(|action| div().mt(theme::SPACE_24).child(action)));
    centred(block).into_any_element()
}

/// Returns `content` in a state's block under the title block of `device`, saying `line`.
fn block(
    device: &Device,
    line: String,
    content: Option<AnyElement>,
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> AnyElement {
    let block = div()
        .flex()
        .flex_col()
        .w(px(BLOCK))
        .child(head(model::friendly_name(device), Some(line), screen, cx))
        .children(content.map(|content| div().flex().mt(theme::SPACE_24).child(content)));
    centred(block).into_any_element()
}

/// Returns the page of `device` while it is not ready to light, or while its LED count form is
/// open; `None` while it is ready and no form is open, when its controls show.
pub(crate) fn of_device(
    device: &Device,
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Option<AnyElement> {
    let form = screen
        .setup
        .as_ref()
        .filter(|form| form.device() == device.id());
    let status = device.status();
    if let Some(form) = form {
        let (line, save) = match status {
            Status::NeedsSetup => (
                format!("Needs its LED counts. {}", setup::WHAT_TO_COUNT),
                Variant::Attention,
            ),
            Status::Ready | Status::Unsupported | Status::Faulted(_) => {
                (setup::WHAT_TO_COUNT.to_owned(), Variant::Primary)
            }
        };
        let content = setup::form((form, screen.model.read(cx)), save, window, cx);
        return Some(block(
            device,
            line,
            Some(content.into_any_element()),
            screen,
            cx,
        ));
    }
    match status {
        Status::Ready => None,
        Status::NeedsSetup => Some(block(
            device,
            "Needs its LED counts.".to_owned(),
            None,
            screen,
            cx,
        )),
        Status::Faulted(_) => {
            let line = model::not_driven(device).unwrap_or_default();
            let again = look_again("device-look-again", cx).into_any_element();
            Some(block(device, format!("{line}."), Some(again), screen, cx))
        }
        Status::Unsupported => {
            let line = model::not_driven(device).unwrap_or_default();
            Some(block(device, format!("{line}."), None, screen, cx))
        }
    }
}

/// Returns a block saying that no device is ready to light, for All lights while every device
/// waits or is not driven.
pub(crate) fn none_ready(screen: &Lights, cx: &Context<'_, Lights>) -> AnyElement {
    let count = screen.model.read(cx).devices().len();
    let sub = format!(
        "{}; none is ready to light yet.",
        model::counted(count, "device", "devices")
    );
    centred(
        div()
            .w(px(BLOCK))
            .child(head("All lights", Some(sub), screen, cx)),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks what the empty card says for each state of the link.
    ///
    /// The service not reachable offers to start it and says why, connecting offers nothing,
    /// and with the link up or the samples it offers to look again.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_empty_card_says_what_is_true() {
        let failed = empty_words(&Link::Failed("the pipe is busy".to_owned()));
        assert_eq!(failed.title, "The lighting service isn't reachable");
        assert_eq!(
            failed.line,
            "Aurion reaches your devices through it. It said: the pipe is busy."
        );
        assert_eq!(failed.action, Some(Act::StartService));
        assert_eq!(empty_words(&Link::Connecting).action, None);
        assert_eq!(empty_words(&Link::Connected).action, Some(Act::LookAgain));
        assert_eq!(empty_words(&Link::Samples).action, Some(Act::LookAgain));
    }
}
