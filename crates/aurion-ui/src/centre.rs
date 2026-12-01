//! The centre of the workspace: the page's header, the page's body and, beside them, the
//! inspector.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled, Window, div, px,
};

use aurion_proto::{DeviceList, Status, Target};

use crate::app::{Fps, Lights};
use crate::model::{self, Pick};
use crate::nav::Nav;
use crate::palette::{on_stage, pal};
use crate::theme::{self, Face};
use crate::workspace::{Doc, Row};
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
                    Status::Unsupported | Status::Faulted(_) => {
                        model::not_driven(device).unwrap_or_default()
                    }
                }
            },
        ),
    }
}

/// Returns what the header says under the title of `doc`, with tree row `row` selected and
/// the Lighting dock's changes going to `target`.
///
/// It says what the title does not, such as how many devices and LEDs it shows, a device's
/// model or whom a click on the Effects page sets.
fn crumb(doc: Doc, (row, target): (Row, Target), list: &DeviceList) -> String {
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
            if let Some(zone) = zone {
                return format!(
                    "{} \u{203a} {} \u{b7} {}",
                    device.name,
                    zone.name(),
                    leds(zone.topology().led_count())
                );
            }
            let zones = model::counted(device.zones().len(), "zone", "zones");
            let said = model::not_driven(device).or_else(|| model::reach(device));
            let detail = said.unwrap_or_else(|| leds(device.led_count()));
            format!("{} \u{b7} {zones} \u{b7} {detail}", device.name)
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
    }
}

/// Returns how far below the top of a [`theme::HEADER`] row a control `tall` sits so its centre
/// line is the page title's: the title and facts lines centred in the header, the control
/// centred on the title line.
pub(crate) fn on_title_line(tall: Pixels) -> Pixels {
    text_top() + (Face::Strong.line() - tall) / 2.
}

/// Returns how far below the top of a [`theme::HEADER`] row the title sits: the title and
/// facts lines centred in it.
fn text_top() -> Pixels {
    (theme::HEADER - Face::Strong.line() - Face::Small.line()) / 2.
}

/// The room the frame rate takes, painted by the live layer while something moves: "999 fps".
const FPS_WIDTH: Pixels = px(56.);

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
/// unanswered) at the left; the frame rate, when asked for, sits at the right.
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
                .child(Face::Strong.apply(div(), cx).truncate().child(title(
                    (screen.doc, screen.row.pick()),
                    screen.model.read(cx),
                )))
                .children(facts)
                .children(refused),
        )
        .child(actions(screen))
}

/// Returns the one refusal the header says: the model's, over the profile chooser's.
fn refusal_line(model: Option<String>, chooser: Option<String>) -> Option<String> {
    model.or(chooser)
}

/// Returns the lights' page's one-line header: a refusal at the left while one is unanswered,
/// the frame rate at the right when asked for; the page has no title, its drawing says it.
///
/// It sits on the stage colour, so it is built with the stage palette.
fn line_header(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    on_stage(cx, || {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(theme::SPACE_8)
            .h(theme::LINE_HEADER)
            .px(theme::GUTTER)
            .bg(pal(cx).stage)
            .child(div().flex_1().min_w_0().children(refusal(screen, cx)))
            .children(frame_rate(screen))
    })
}

/// Returns the frame rate's slot, painted by the live layer, while `--fps` asks for it.
fn frame_rate(screen: &Lights) -> Option<gpui_kit::Canvas<()>> {
    match screen.fps {
        Fps::Shown => Some(
            live::fps_slot(&screen.live)
                .w(FPS_WIDTH)
                .h(Face::Small.line()),
        ),
        Fps::Hidden => None,
    }
}

/// Returns the header's right side, centred on the title's line: the frame rate when asked
/// for. The page's controls live in the strips and the inspector, by their scope.
fn actions(screen: &Lights) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::COMPACT)
        .mt(on_title_line(theme::COMPACT))
        .children(frame_rate(screen))
}

/// Returns the size of the page's body in `window`: the window less the sidebar, the inspector,
/// the titlebar, the frame, the header and the hairline edges between them, as [`body_in`]
/// works out.
pub(crate) fn body(screen: &Lights, window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    body_in(
        (f32::from(viewport.width), f32::from(viewport.height)),
        (
            f32::from(left::width(screen)),
            f32::from(crate::right::room(screen)),
        ),
        f32::from(header_room(screen)),
    )
}

/// Returns the size of the page's body in a window `viewport` wide and tall, with the sidebar
/// `left` wide, the inspector taking `right` (its edge included) and the page's header
/// `header` tall.
///
/// The body runs inside the container (the window less the titlebar, the 4 px frame on the
/// sides and bottom and the container's hairline), from the sidebar's 1 px edge to the
/// inspector and from the header down.
pub(crate) fn body_in(
    (width, height): (f32, f32),
    (left, right): (f32, f32),
    header: f32,
) -> (f32, f32) {
    let line = f32::from(theme::HAIRLINE);
    let frame = f32::from(theme::FRAME);
    let sides = 2_f32.mul_add(frame + line, line);
    let chrome = 2_f32.mul_add(line, f32::from(theme::TITLEBAR) + frame) + header;
    (width - left - right - sides, height - chrome)
}

/// Returns how tall the page's header is: the lights' page has none, so the drawing has the
/// whole page, unless a refusal or the frame rate needs saying; the other pages keep theirs.
fn header_room(screen: &Lights) -> Pixels {
    header_tall(screen.doc, header_needed(screen))
}

/// Whether the lights' page has something its header must say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    /// Nothing: no refusal is waiting and the frame rate is not asked for.
    Nothing,
    /// A refusal or the frame rate.
    Something,
}

/// Returns whether the lights' page of `screen` has something its header must say.
const fn header_needed(screen: &Lights) -> Said {
    match (screen.refusal, &screen.chooser.failed, screen.fps) {
        (None, None, Fps::Hidden) => Said::Nothing,
        (Some(_), _, _) | (_, Some(_), _) | (_, _, Fps::Shown) => Said::Something,
    }
}

/// Which header a page has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Header {
    /// None: the lights' page with nothing to say.
    Absent,
    /// One line: the lights' page saying a refusal or the frame rate.
    Line,
    /// The full header of every other page.
    Full,
}

/// Returns the header of page `doc` while `said` holds.
const fn header_of(doc: Doc, said: Said) -> Header {
    match (doc, said) {
        (Doc::Lights, Said::Nothing) => Header::Absent,
        (Doc::Lights, Said::Something) => Header::Line,
        (Doc::Effects | Doc::Effect(_) | Doc::Layout, _) => Header::Full,
    }
}

/// Returns how tall the header of page `doc` is while `said` holds: none on the lights' page
/// with nothing to say, a line's room with something, a full header on every other page.
const fn header_tall(doc: Doc, said: Said) -> Pixels {
    match header_of(doc, said) {
        Header::Absent => px(0.),
        Header::Line => theme::LINE_HEADER,
        Header::Full => theme::HEADER,
    }
}

/// Returns the page and the inspector beside it, on the window's one surface: no edge, no
/// corner and no tone of their own, so the app reads as one shape.
pub(crate) fn content(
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
        .child(centre(screen, window, cx))
        .children(crate::right::dock(screen, window, cx).into_iter().flatten())
}

/// Returns the centre: the page's header, and under it the page's body, the lights and the
/// layout canvas on the stage colour from edge to edge.
fn centre(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> impl IntoElement {
    let body: AnyElement = match screen.doc {
        Doc::Lights => pages::stage::stage(screen, screen.row.pick(), window, cx),
        Doc::Effects => pages::effects::list(screen, cx),
        Doc::Effect(effect) => pages::effects::doc(screen, effect, cx),
        Doc::Layout => pages::layout::doc(screen, window, cx),
    };
    let ground = match screen.doc {
        Doc::Lights | Doc::Layout => {
            Some(crate::material::at(pal(cx).stage, screen.alphas().stage))
        }
        Doc::Effects | Doc::Effect(_) => None,
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .children(match header_of(screen.doc, header_needed(screen)) {
            Header::Absent => None,
            Header::Line => Some(line_header(screen, cx)),
            Header::Full => Some(header(screen, cx)),
        })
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

    /// Checks the page body's size: the window less the panels, the titlebar, the frame, the
    /// container's hairline, the header and the sidebar's hairline edge.
    ///
    /// That is at the opening size with both panels open on the lights' page, which has no
    /// header, and at the smallest with the sidebar on its rail, the inspector hidden and a
    /// 64 px header; the header's own height follows the page and what it must say.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_body_is_the_window_less_the_chrome() {
        assert_eq!(body_in((1180., 760.), (256., 281.), 0.), (632., 714.));
        assert_eq!(body_in((1040., 680.), (48., 0.), 64.), (981., 570.));
        assert_eq!(header_tall(Doc::Lights, Said::Nothing), px(0.));
        assert_eq!(header_tall(Doc::Lights, Said::Something), px(32.));
        assert_eq!(header_tall(Doc::Layout, Said::Nothing), px(64.));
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
        let line = |row, target| crumb(Doc::Effects, (row, target), &list);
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
            crumb(Doc::Effects, (Row::All, Target::AllDevices), &none),
            "No device is ready to light yet"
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
        let at = |doc, row: Row| {
            let target = match row.pick() {
                Pick::All => Target::AllDevices,
                Pick::Device(id) => Target::Device(id),
            };
            crumb(doc, (row, target), &list)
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
