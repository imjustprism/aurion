//! The centre of the workspace: the sheet, holding the page's header with its actions, the
//! page's body and the inspector.

use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, StatefulInteractiveElement as _, Styled, Window, div, px,
};

use aurion_proto::{DeviceList, Status, Target};

use crate::actions::Action;
use crate::app::{Fps, Lights, Motion, RightTab, Shown, Side};
use crate::kit::icon_button::icon_button;
use crate::kit::tooltip::Tip;
use crate::model::{self, Pick};
use crate::nav::Nav;
use crate::palette::pal;
use crate::prefs::Saving;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::{Doc, PageAction, Row};
use crate::{left, live, pages};

/// Returns a page's title, the lights' page named for the lights `pick` picks.
fn title((doc, pick): (Doc, Pick), list: &DeviceList) -> String {
    match doc {
        Doc::Lights => match pick {
            Pick::All => "All lights".to_owned(),
            Pick::Device(id) => list
                .get(id)
                .map_or_else(|| "Device".to_owned(), model::friendly_name),
        },
        Doc::Effects => Nav::Effects.name().to_owned(),
        Doc::Effect(effect) => effect.name().to_owned(),
        Doc::Layout => Nav::Layout.name().to_owned(),
        Doc::Settings => Nav::Settings.name().to_owned(),
    }
}

/// Returns `count` LEDs in words, or that they are not set when unknown.
fn leds(count: Option<usize>) -> String {
    count.map_or_else(
        || "LEDs not set".to_owned(),
        |count| model::counted(count, "LED", "LEDs"),
    )
}

/// Returns the Effects page's line: whom a click on an effect sets, the lights the Lighting
/// dock's `target` names, or why the click would be refused.
fn effects_line(target: Target, list: &DeviceList) -> String {
    let set_on = |whom: String| format!("Click an effect to set it on {whom}");
    match target {
        Target::AllDevices => match model::driven(list).count() {
            0 => "No device is ready to light yet".to_owned(),
            ready => set_on(model::counted(ready, "ready device", "ready devices")),
        },
        Target::Device(id) => list.get(id).map_or_else(
            || "The selected device is gone".to_owned(),
            |device| {
                let name = model::friendly_name(device);
                match device.status() {
                    Status::Ready => set_on(name),
                    Status::NeedsSetup => format!("{name} needs its LED counts before an effect"),
                    Status::Unsupported => format!("Aurion can't set the {name}'s lights yet"),
                }
            },
        ),
    }
}

/// Returns what the header says under the title of `doc`, with tree row `row` selected and
/// the Lighting dock's changes going to `target`.
///
/// It says what the title does not, such as how many devices and LEDs it shows, a device's
/// model, whom a click on the Effects page sets, or where the preferences are `saved`.
fn crumb(doc: Doc, (row, target): (Row, Target), list: &DeviceList, saved: Saving<'_>) -> String {
    let devices = || model::counted(list.devices().len(), "device", "devices");
    match (doc, row.pick()) {
        (Doc::Lights, Pick::All) => {
            let lights = leds(Some(model::lit_leds(list)));
            match model::needing_counts(list) {
                0 => format!("{} \u{b7} {lights}", devices()),
                waiting => format!(
                    "{} \u{b7} {lights} \u{b7} {} {} LED counts",
                    devices(),
                    model::counted(waiting, "device", "devices"),
                    if waiting == 1 { "needs" } else { "need" }
                ),
            }
        }
        (Doc::Lights, Pick::Device(id)) => list.get(id).map_or_else(String::new, |device| {
            let zone = match row {
                Row::Zone(of, index) if of == id => device.zones().get(index),
                Row::All | Row::Device(_) | Row::Zone(..) => None,
            };
            match zone {
                Some(zone) => format!(
                    "{} \u{203a} {} \u{b7} {}",
                    device.name,
                    zone.name(),
                    leds(zone.topology().led_count())
                ),
                None => format!(
                    "{} \u{b7} {} \u{b7} {}",
                    device.name,
                    model::counted(device.zones().len(), "zone", "zones"),
                    leds(device.led_count())
                ),
            }
        }),
        (Doc::Effects, _) => effects_line(target, list),
        (Doc::Effect(effect), _) => {
            let mut line = "Effects \u{203a} ".to_owned();
            for (index, spec) in effect.params().iter().enumerate() {
                line.push_str(if index == 0 { "sets " } else { ", " });
                line.push_str(spec.label);
            }
            if effect.params().is_empty() {
                line.push_str("no options");
            }
            line
        }
        (Doc::Layout, _) => format!("{} on the layout", devices()),
        (Doc::Settings, _) => match saved {
            Saving::Off => "Not saved: no config folder".to_owned(),
            Saving::NotWritten => "Preferences not written yet".to_owned(),
            Saving::Saved => "Preferences saved".to_owned(),
            Saving::Failed(cause) => format!("Not saved: {cause}"),
        },
    }
}

/// Returns how far below the top of a [`theme::HEADER`] row a control `tall` sits so its centre
/// line is the page title's: the title and facts lines centred in the header, the control
/// centred on the title line.
pub(crate) fn on_title_line(tall: Pixels) -> Pixels {
    text_top() + (Face::Page.line() - tall) / 2.
}

/// Returns how far below the top of a [`theme::HEADER`] row the title sits: the title and
/// facts lines centred in it.
fn text_top() -> Pixels {
    (theme::HEADER - Face::Page.line() - Face::Small.line()) / 2.
}

/// The room the frame rate takes, painted by the live layer while something moves: "999 fps".
const FPS_WIDTH: Pixels = px(56.);

/// Returns the one refusal the header says: the model's when it refused the last change, else
/// the profile chooser's, so the header never needs a second line.
fn refusal_line(model: Option<String>, chooser: Option<String>) -> Option<String> {
    model.or(chooser)
}

/// Returns the last change the model or the profile chooser refused, in red, while one is
/// unanswered: the user would not otherwise see that nothing changed.
fn refusal(screen: &Lights, cx: &Context<'_, Lights>) -> Option<Div> {
    let model = screen.refusal.map(|refusal| {
        let said = model::refusal(screen.model.read(cx), &refusal);
        format!("Not changed: {said}.")
    });
    let chooser = screen.chooser.failed.as_ref().map(ToString::to_string);
    refusal_line(model, chooser).map(|text| {
        Face::Small
            .apply(div(), cx)
            .min_w_0()
            .truncate()
            .text_color(pal(cx).red)
            .child(text)
    })
}

/// Returns the page's header, with no line under it.
///
/// Its title sits over what the title does not say (or a refusal, in red, while one is
/// unanswered) at the left; the frame rate when asked for and the page's actions (details,
/// animation, the inspector's toggle) sit at the right.
fn header(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let refused = refusal(screen, cx);
    let facts = refused.is_none().then(|| {
        Face::Small
            .apply(div(), cx)
            .text_color(pal(cx).text_3)
            .truncate()
            .child(crumb(
                screen.doc,
                (screen.row, screen.target()),
                screen.model.read(cx),
                screen.saver.saving(),
            ))
    });
    div()
        .flex()
        .flex_shrink_0()
        .items_start()
        .gap(theme::SPACE_8)
        .h(theme::HEADER)
        .px(theme::GUTTER)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .pt(text_top())
                .child(Face::Page.apply(div(), cx).truncate().child(title(
                    (screen.doc, screen.row.pick()),
                    screen.model.read(cx),
                )))
                .children(facts)
                .children(refused),
        )
        .child(actions(screen, cx))
}

/// Returns the button of header action `action`.
fn action_button(action: PageAction, screen: &Lights, cx: &Context<'_, Lights>) -> Button {
    match action {
        PageAction::Details => icon_button(
            "details",
            (IconName::Info, theme::ICON, Tip::new("Show details")),
            Selection::of(
                &(screen.right.shown(), screen.right_tab),
                &(Shown::Open, RightTab::Details),
            ),
            screen,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.show_right_tab(RightTab::Details, cx);
        })),
        PageAction::Pause => icon_button(
            "motion",
            (
                IconName::Pause,
                theme::ICON,
                Tip::new("Reduce LED animation"),
            ),
            Selection::of(&screen.motion, &Motion::Reduced),
            screen,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_motion(cx))),
        PageAction::Inspector => {
            let toggle = Action::Toggle(Side::Right);
            let tip =
                Tip::new(toggle.label(screen, cx).unwrap_or_default()).keys(toggle.shortcut());
            icon_button(
                "toggle-right",
                (toggle.icon(), theme::ICON, tip),
                Selection::of(&screen.right.shown(), &Shown::Open),
                screen,
                cx,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| toggle.run(this, win, cx)))
        }
    }
}

/// Returns the header's actions, centred on the title's line: the frame rate when asked for,
/// then the actions the page offers ([`Doc::actions`]).
fn actions(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::COMPACT)
        .mt(on_title_line(theme::COMPACT))
        .children(match screen.fps {
            Fps::Shown => Some(
                live::fps_slot(&screen.live)
                    .w(FPS_WIDTH)
                    .h(Face::Small.line()),
            ),
            Fps::Hidden => None,
        })
        .children(
            screen
                .doc
                .actions()
                .iter()
                .map(|action| action_button(*action, screen, cx)),
        )
}

/// Returns the size of the page's body in `window`: the window less the sidebar, the inspector,
/// the titlebar, the header and the hairline edges between them, as [`body_in`] works out.
pub(crate) fn body(screen: &Lights, window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    body_in(
        (f32::from(viewport.width), f32::from(viewport.height)),
        (
            f32::from(left::width(screen)),
            f32::from(crate::right::room(screen)),
        ),
    )
}

/// Returns the size of the page's body in a window `viewport` wide and tall, with the sidebar
/// `left` wide and the inspector taking `right` (its edge included).
///
/// The body runs from the sheet's left edge to the inspector and from the header to the
/// window's bottom; the sidebar's edge and the sheet's own hairlines on its top and left are
/// not in it.
fn body_in((width, height): (f32, f32), (left, right): (f32, f32)) -> (f32, f32) {
    let edges = 2. * f32::from(theme::HAIRLINE);
    let chrome = theme::TITLEBAR + theme::HAIRLINE + theme::HEADER;
    (width - left - right - edges, height - f32::from(chrome))
}

/// Returns the sheet the page and the inspector sit on, in the centre colour.
///
/// It lies on the window's tone with its top-left corner rounded where it meets the titlebar
/// and the sidebar and a hairline on its top and left; its other sides run to the window's
/// edges.
pub(crate) fn sheet(
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .bg(pal(cx).center)
        .border_t(theme::HAIRLINE)
        .border_l(theme::HAIRLINE)
        .border_color(pal(cx).border)
        .rounded_tl(theme::RADIUS_CARD)
        .child(centre(screen, window, cx))
        .children(crate::right::dock(screen, window, cx).into_iter().flatten())
}

/// Returns the centre: the page's header, and under it the page's body on the sheet, the
/// lights and the layout canvas on the stage colour from edge to edge.
fn centre(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> impl IntoElement {
    let body: AnyElement = match screen.doc {
        Doc::Lights => pages::stage::stage(screen, screen.row.pick(), window, cx),
        Doc::Effects => pages::effects::list(screen, cx),
        Doc::Effect(effect) => pages::effects::doc(screen, effect, cx),
        Doc::Layout => pages::layout::doc(screen, window, cx),
        Doc::Settings => pages::settings::doc(screen, cx),
    };
    let ground = match screen.doc {
        Doc::Lights | Doc::Layout => Some(pal(cx).stage),
        Doc::Effects | Doc::Effect(_) | Doc::Settings => None,
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(header(screen, cx))
        .child(
            div()
                .id("centre-body")
                .flex_1()
                .min_h_0()
                .when_some(ground, Styled::bg)
                .overflow_y_scroll()
                .child(body),
        )
}

#[cfg(test)]
mod tests {
    use aurion_core::{EffectKind, VariantArray as _};
    use aurion_proto::DeviceId;

    use super::*;

    /// Checks the page body's size: the window less the panels, the titlebar, the header and
    /// the two hairline edges.
    ///
    /// That is at the opening size with both panels open, and at the smallest with the
    /// sidebar on its rail and the inspector hidden.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_body_is_the_sheet_less_its_edges() {
        assert_eq!(body_in((1180., 760.), (248., 289.)), (641., 663.));
        assert_eq!(body_in((1040., 680.), (48., 0.)), (990., 583.));
    }

    /// Checks that the header says one refusal: the model's over the chooser's, either alone,
    /// or none.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn one_refusal_is_said() {
        let said = |text: &str| Some(text.to_owned());
        assert_eq!(refusal_line(said("model"), said("chooser")), said("model"));
        assert_eq!(refusal_line(None, said("chooser")), said("chooser"));
        assert_eq!(refusal_line(None, None), None);
    }

    /// Checks the inspector's control against the title line: a 28 px control 10 px down,
    /// a 24 px one 12 px down, so both centre where the 18/24 title does.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn controls_centre_on_the_title_line() {
        assert_eq!(on_title_line(px(28.)), px(10.));
        assert_eq!(on_title_line(px(24.)), px(12.));
    }

    /// Checks the Effects page's line against where a click really goes.
    ///
    /// That is every ready device while "Apply to" says all devices though the hub is
    /// selected, and the refusal a device that is not ready or a list with none ready gives.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_effects_line_names_the_real_target() {
        let list = crate::sample::devices().unwrap();
        let ids: Vec<_> = list
            .devices()
            .iter()
            .map(aurion_proto::Device::id)
            .collect();
        let (hub, board, card) = (ids[0], ids[1], ids[2]);
        let line = |row, target| crumb(Doc::Effects, (row, target), &list, Saving::Off);
        assert_eq!(
            line(Row::Device(hub), Target::AllDevices),
            "Click an effect to set it on 1 ready device"
        );
        assert_eq!(
            line(Row::Device(board), Target::Device(board)),
            "Gigabyte motherboard needs its LED counts before an effect"
        );
        assert_eq!(
            line(Row::Device(card), Target::Device(card)),
            "Aurion can't set the Sapphire graphics card's lights yet"
        );
        let none = DeviceList::default();
        assert_eq!(
            crumb(
                Doc::Effects,
                (Row::All, Target::AllDevices),
                &none,
                Saving::Off
            ),
            "No device is ready to light yet"
        );
    }

    /// Checks the Settings line: short whether saving works, the file itself left to About.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_settings_line_says_whether_saving_works() {
        let list = crate::sample::devices().unwrap();
        assert_eq!(
            crumb(
                Doc::Settings,
                (Row::All, Target::AllDevices),
                &list,
                Saving::Off
            ),
            "Not saved: no config folder"
        );
        assert_eq!(
            crumb(
                Doc::Settings,
                (Row::All, Target::AllDevices),
                &list,
                Saving::Saved
            ),
            "Preferences saved"
        );
        assert_eq!(
            crumb(
                Doc::Settings,
                (Row::All, Target::AllDevices),
                &list,
                Saving::NotWritten
            ),
            "Preferences not written yet"
        );
        assert_eq!(
            crumb(
                Doc::Settings,
                (Row::All, Target::AllDevices),
                &list,
                Saving::Failed("disk full")
            ),
            "Not saved: disk full"
        );
    }

    /// Checks the header's facts line on the sample devices: it says counts and models, never
    /// the page's own title, for every kind of page.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_facts_line_never_repeats_the_title() {
        let list = crate::sample::devices().unwrap();
        let hub = list.devices().first().unwrap().id();
        let saved = Saving::Saved;
        let at = |doc, row: Row| {
            let target = match row.pick() {
                Pick::All => Target::AllDevices,
                Pick::Device(id) => Target::Device(id),
            };
            crumb(doc, (row, target), &list, saved)
        };
        assert_eq!(
            at(Doc::Lights, Row::All),
            "3 devices \u{b7} 240 LEDs \u{b7} 1 device needs LED counts"
        );
        assert_eq!(
            at(Doc::Lights, Row::Device(hub)),
            "UNI HUB SL-Infinity \u{b7} 4 zones \u{b7} 240 LEDs"
        );
        assert_eq!(
            at(Doc::Lights, Row::Zone(hub, 1)),
            "UNI HUB SL-Infinity \u{203a} Port 2 \u{b7} 60 LEDs"
        );
        assert_eq!(
            at(Doc::Effects, Row::Device(hub)),
            "Click an effect to set it on Lian Li fan hub"
        );
        assert_eq!(
            at(Doc::Effect(EffectKind::Rainbow), Row::All),
            "Effects \u{203a} sets Speed, Direction, Spread"
        );
        let mut places = vec![
            (Doc::Lights, Row::All),
            (Doc::Effects, Row::All),
            (Doc::Layout, Row::All),
            (Doc::Settings, Row::All),
        ];
        places.extend(
            list.devices()
                .iter()
                .map(|device| (Doc::Lights, Row::Device(device.id()))),
        );
        places.extend(
            EffectKind::VARIANTS
                .iter()
                .map(|effect| (Doc::Effect(*effect), Row::All)),
        );
        for (doc, row) in places {
            let title = title((doc, row.pick()), &list);
            assert!(!at(doc, row).starts_with(&title), "{title}");
        }
        assert_eq!(at(Doc::Lights, Row::Device(DeviceId::new(99))), "");
    }
}
