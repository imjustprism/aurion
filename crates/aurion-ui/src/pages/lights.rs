//! The lights page of the lights the sidebar picks.
//!
//! Its title block, then the effect list at the left and, at its right, the units' live
//! colours, the chosen effect's name and one line on it, and its control rows; brightness
//! last, apart.
//!
//! All lights lists each device in place of the units; a unit picked alone shows the colour
//! ring when its effect takes a colour. A light that is not ready shows its state instead
//! ([`crate::pages::states`]).

use aurion_core::{EffectKind, EffectParams, ParamId, RunAcross, VariantArray as _};
use aurion_proto::{Device, DeviceList, Status};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::app::Lights;
use crate::centre::{self, centred, head};
use crate::icons::icon;
use crate::kit::ink::{Ground, IconState, icon_colour, lit};
use crate::kit::ring::ring;
use crate::left::unit_dot;
use crate::model::{self, Pick, Readiness, Shared, Together, kind_icon};
use crate::pages::states;
use crate::palette::{Fill, fill, pal};
use crate::params;
use crate::selection::Selection;
use crate::theme::{self, Face};
use crate::workspace::Row;

/// The widths of a page's effect list, the gap after it and the controls' column, at full
/// size and in a narrow card, as the design draws them.
const COLUMNS: [(f32, f32, f32); 2] = [(200., 48., 520.), (184., 32., 468.)];
/// The least height of the effect list and the controls beside it, so a page's title stays
/// where it is whatever the chosen effect sets.
///
/// It is the tallest column, a device of several units running Chase, which still fits the
/// card of the smallest window.
const ZONES: f32 = 436.;
/// The room under the column's top (the bars or the devices) before the effect's name.
const TOP_GAP: Pixels = theme::SPACE_16;
/// The room above the brightness row under the effect's own rows.
const BRIGHTNESS_GAP: Pixels = theme::SPACE_8;
/// The width of a device's name in All lights' list of devices.
const DEVICE_NAME: f32 = 200.;

/// What a click on an effect in the list does.
pub(crate) type Choose = fn(&mut Lights, EffectKind, &mut Window, &mut Context<'_, Lights>);

/// Returns the columns that fit a card `width` across with the design's room round them.
pub(crate) fn columns(width: f32) -> (f32, f32, f32) {
    let [full, narrow] = COLUMNS;
    let room = |(list, gap, detail): (f32, f32, f32)| {
        2_f32.mul_add(f32::from(theme::SPACE_48), list + gap + detail)
    };
    if room(full) <= width { full } else { narrow }
}

/// Returns the effect list `width` wide: one 36 px row per effect, `chosen` on the selected
/// fill, each running `choose` when clicked.
pub(crate) fn effect_list(
    (chosen, choose, width): (Option<EffectKind>, Choose, f32),
    screen: &Lights,
    cx: &Context<'_, Lights>,
) -> Div {
    let rows = EffectKind::VARIANTS
        .iter()
        .zip(0_u64..)
        .map(|(&effect, index)| {
            let key = ElementId::NamedInteger("effect-list".into(), index);
            let on = Selection::of(&Some(effect), &chosen);
            let (row, level) = lit(div().id(key.clone()), &key, on, screen, cx);
            Face::Ui
                .apply(row, cx)
                .flex()
                .items_center()
                .h(theme::EFFECT_ROW)
                .px(theme::SPACE_12)
                .rounded(theme::RADIUS)
                .cursor_pointer()
                .text_color(crate::fade::mix(pal(cx).text_2, pal(cx).text, level))
                .when(on.is_selected(), |row| {
                    row.bg(fill(pal(cx), Fill::Selected))
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, win, cx| {
                    choose(this, effect, win, cx);
                }))
                .child(effect.name())
        });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(width))
        .children(rows)
}

/// Returns an effect's name over the one line on what it looks like.
pub(crate) fn about(effect: EffectKind, cx: &Context<'_, Lights>) -> Div {
    div()
        .flex()
        .flex_col()
        .child(Face::Strong.apply(div(), cx).child(effect.name()))
        .child(
            Face::Small
                .apply(div(), cx)
                .mt(theme::SPACE_2)
                .child(effect.hint()),
        )
}

/// Returns the two-zone block every page with effects uses: the title block, then under it
/// the effect list and, to its right, `detail`, sized for a card `width` across.
pub(crate) fn editor(
    (title, list): (Div, (Option<EffectKind>, Choose)),
    detail: Div,
    width: f32,
    (screen, cx): (&Lights, &Context<'_, Lights>),
) -> AnyElement {
    let (list_width, gap, detail_width) = columns(width);
    let block = div()
        .flex()
        .flex_col()
        .w(px(list_width + gap + detail_width))
        .child(title)
        .child(
            div()
                .flex()
                .min_h(px(ZONES))
                .mt(theme::SPACE_32)
                .child(effect_list((list.0, list.1, list_width), screen, cx))
                .child(div().ml(px(gap)).w(px(detail_width)).child(detail)),
        );
    centred(block).into_any_element()
}

/// Returns the colour bars of `device`'s units, live: one per unit with its name under it, or
/// one bar alone for a device that is one unit.
fn bars(device: &Device, screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let one = device.zones().len() == 1;
    let bar = |index: usize| {
        let across = f32::from(theme::RADIUS);
        crate::leds::painter(&screen.live, device, move |device, bounds, window, _| {
            let led = crate::leds::unit_colour(device, index);
            let shown = crate::colour::to_hsla(crate::leds::displayed(led));
            window.paint_quad(gpui_kit::fill(bounds, shown).corner_radii(px(across)));
        })
        .w_full()
        .h(theme::BAR)
    };
    div()
        .flex()
        .gap(theme::SPACE_8)
        .children(device.zones().iter().enumerate().map(|(index, zone)| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(bar(index))
                .when(!one, |unit| {
                    unit.child(
                        Face::Small
                            .apply(div(), cx)
                            .mt(theme::SPACE_8)
                            .truncate()
                            .child(zone.name().to_owned()),
                    )
                })
        }))
}

/// Returns what All lights' list says of `device` after its name: its effect while it lights,
/// else what it waits for, and for a device not driven now, why, in the fault's own words.
fn device_state(device: &Device) -> String {
    match device.status() {
        Status::Ready => device
            .ready_lighting()
            .map_or_else(String::new, |lighting| lighting.effect.name().to_owned()),
        Status::NeedsSetup => "Needs its LED counts".to_owned(),
        Status::Faulted(fault) => format!("Not driven: {fault}"),
        Status::Unsupported => "Not supported yet".to_owned(),
    }
}

/// Returns All lights' list of devices: each one's icon, name and state, its units' live
/// colours while it lights, and a chevron to its page while it waits for the user.
fn devices(screen: &Lights, cx: &Context<'_, Lights>) -> Div {
    let list = screen.model.read(cx);
    div()
        .flex()
        .flex_col()
        .children(list.devices().iter().map(|device| {
            let id = device.id();
            let (ready, waits, glyph) = match device.status() {
                Status::Ready => (true, false, IconState::Rest),
                Status::NeedsSetup => (false, true, IconState::Rest),
                Status::Unsupported | Status::Faulted(_) => (false, false, IconState::Disabled),
            };
            let dots = ready.then(|| {
                div()
                    .flex()
                    .gap(theme::SPACE_4)
                    .ml(theme::SPACE_12)
                    .children(
                        (0..device.zones().len()).map(|index| unit_dot(device, index, screen)),
                    )
            });
            let chevron = waits.then(|| {
                div()
                    .ml(theme::SPACE_4)
                    .text_color(icon_colour(pal(cx), Ground::Solid, IconState::Rest))
                    .child(icon(IconName::ChevronRight, theme::ICON))
            });
            Face::Ui
                .apply(
                    div().id(ElementId::NamedInteger(
                        "all-device".into(),
                        u64::from(id.get()),
                    )),
                    cx,
                )
                .flex()
                .items_center()
                .gap(theme::SPACE_12)
                .h(theme::PARAM_ROW)
                .when(waits, |line| {
                    line.cursor_pointer().on_click(cx.listener(
                        move |this, _: &ClickEvent, win, cx| {
                            this.select(Row::Device(id), win, cx);
                        },
                    ))
                })
                .child(
                    div()
                        .text_color(icon_colour(pal(cx), Ground::Solid, glyph))
                        .child(icon(kind_icon(device.kind), theme::ICON)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .w(px(DEVICE_NAME))
                        .truncate()
                        .child(model::friendly_name(device)),
                )
                .child(div().text_color(pal(cx).text_2).child(device_state(device)))
                .children(dots)
                .children(chevron)
        }))
}

/// Where the detail column sets the chosen effect's main colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColourAt {
    /// In a colour row among the controls, or nowhere when the effect takes none.
    Row,
    /// On the ring at the head of a unit's column.
    Ring,
}

impl ColourAt {
    /// Returns where the column for `row` sets the main colour of `effect`: on the ring for a
    /// unit whose effect takes one, in a row otherwise.
    fn of(row: Row, effect: EffectKind) -> Self {
        match row {
            Row::Zone(..) if effect.uses(ParamId::Colour) => Self::Ring,
            Row::All | Row::Device(_) | Row::Zone(..) => Self::Row,
        }
    }
}

/// Returns the control rows of the chosen `effect` with `params` under its name: the main
/// colour's row first when it takes one and `at` sets it in a row.
fn controls(
    (effect, params, at, run): (EffectKind, &EffectParams, ColourAt, Shared<RunAcross>),
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Div {
    let colour = match at {
        ColourAt::Row => effect.uses(ParamId::Colour),
        ColourAt::Ring => false,
    }
    .then(|| params::colour_row((screen, params.colour), window, cx));
    div()
        .flex()
        .flex_col()
        .children(colour)
        .children(params::options((screen, effect, params, run), window, cx))
}

/// Returns a unit's ring block: the ring, and beside it the effect's name and line, the
/// presets and the hex field.
fn ring_block(
    (effect, params): (EffectKind, &EffectParams),
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_32)
        .child(ring(cx.entity(), params.colour))
        .child(
            div()
                .flex()
                .flex_col()
                .child(about(effect, cx))
                .child(div().mt(theme::SPACE_24).child(params::presets(
                    ("colour", params.colour, &screen.focus.swatches),
                    Lights::apply_colour,
                    cx,
                )))
                .child(
                    div()
                        .mt(theme::SPACE_16)
                        .child(params::hex_field(screen, window, cx)),
                )
                .children(params::hex_refusal(screen, cx)),
        )
}

/// Returns the column right of the effect list for `row` showing `shown`: `top` (the bars or
/// the devices), then the chosen effect's name, line and rows, then brightness.
fn detail(
    (top, row, shown): (Option<Div>, Row, &Together),
    screen: &Lights,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> Div {
    let chosen = match (shown.effect, shown.params) {
        (Shared::Same(effect), Shared::Same(params)) => Some((effect, params)),
        (Shared::None | Shared::Mixed | Shared::Same(_), _) => None,
    };
    let at = chosen.map_or(ColourAt::Row, |(effect, _)| ColourAt::of(row, effect));
    let body =
        chosen.map(|(effect, params)| match at {
            ColourAt::Ring => div()
                .flex()
                .flex_col()
                .child(ring_block((effect, &params), screen, window, cx))
                .child(controls(
                    (effect, &params, at, shown.run),
                    screen,
                    window,
                    cx,
                )),
            ColourAt::Row => div().flex().flex_col().child(about(effect, cx)).child(
                div().mt(theme::SPACE_16).child(controls(
                    (effect, &params, at, shown.run),
                    screen,
                    window,
                    cx,
                )),
            ),
        });
    let gap = match at {
        ColourAt::Ring => theme::SPACE_32,
        ColourAt::Row => BRIGHTNESS_GAP,
    };
    div()
        .flex()
        .flex_col()
        .children(top.map(|top| top.mb(TOP_GAP)))
        .children(body)
        .child(
            div()
                .mt(gap)
                .child(params::brightness((screen, shown.brightness), window, cx)),
        )
}

/// Returns the row the page shows for the selected `row`: a unit `list` no longer holds falls
/// back to its device, and a device it no longer holds to All lights.
fn shown_row(row: Row, list: &DeviceList) -> Row {
    match row {
        Row::All => Row::All,
        Row::Device(id) => list.get(id).map_or(Row::All, |_| row),
        Row::Zone(id, index) => list.get(id).map_or(Row::All, |device| {
            device.zones().get(index).map_or(Row::Device(id), |_| row)
        }),
    }
}

/// Returns the title, the line under it and the top of the controls' column for `row`, as
/// [`shown_row`] gives it: All lights with its devices, a device with its bars, a unit with its
/// device's name.
fn titled(row: Row, screen: &Lights, cx: &Context<'_, Lights>) -> (String, String, Option<Div>) {
    let list = screen.model.read(cx);
    match row {
        Row::All => (
            "All lights".to_owned(),
            model::counted(list.devices().len(), "device", "devices"),
            Some(devices(screen, cx)),
        ),
        Row::Device(id) => list.get(id).map_or_else(
            || (String::new(), String::new(), None),
            |device| {
                (
                    model::friendly_name(device),
                    model::units_line(device),
                    Some(bars(device, screen, cx)),
                )
            },
        ),
        Row::Zone(id, index) => list
            .get(id)
            .and_then(|device| Some((device, device.zones().get(index)?)))
            .map_or_else(
                || (String::new(), String::new(), None),
                |(device, zone)| {
                    let whole = model::short_name(device.kind);
                    (
                        zone.name().to_owned(),
                        format!(
                            "{}; a change here changes the whole {whole}",
                            model::friendly_name(device)
                        ),
                        None,
                    )
                },
            ),
    }
}

/// Returns the effect the list marks for lights showing `shown`: theirs while they all run
/// one, none while they differ or none is ready.
const fn running(shown: Shared<EffectKind>) -> Option<EffectKind> {
    match shown {
        Shared::Same(effect) => Some(effect),
        Shared::None | Shared::Mixed => None,
    }
}

/// Returns the lights page for the sidebar's selected row, or the state that takes its place.
pub(crate) fn page(screen: &Lights, window: &Window, cx: &Context<'_, Lights>) -> AnyElement {
    let list = screen.model.read(cx);
    if list.devices().is_empty() {
        return states::empty(screen, cx);
    }
    if let Pick::Device(id) = screen.pick()
        && let Some(device) = list.get(id)
        && let Some(state) = states::of_device(device, screen, window, cx)
    {
        return state;
    }
    match model::readiness(list, screen.pick()) {
        Readiness::NothingReady => return states::none_ready(screen, cx),
        Readiness::Ready | Readiness::NotReady => {}
    }
    let row = shown_row(screen.row, list);
    let (title, sub, top) = titled(row, screen, cx);
    let shown = screen.shown(cx);
    let chosen = running(shown.effect);
    let (width, _) = centre::body(screen, window);
    editor(
        (
            head(title, Some(sub), screen, cx),
            (chosen, Lights::apply_effect),
        ),
        detail((top, row, &shown), screen, window, cx),
        width,
        (screen, cx),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the columns: the full widths in a card with room for them and the design's
    /// margins, the narrow ones in the card of the smallest window.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_columns_fit_the_card() {
        assert_eq!(columns(932.), (200., 48., 520.));
        assert_eq!(columns(864.), (200., 48., 520.));
        assert_eq!(columns(792.), (184., 32., 468.));
    }

    /// Checks that a graphics card shows the brightness the lights hold: All lights at 40 %
    /// dims the card too, and its page says 40 %, with no claim that it cannot change.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_card_shows_the_brightness_it_holds() {
        use aurion_proto::{Command, Control, DeviceId, DeviceKind, DeviceList, Target, Zone};
        let card = Device::new(
            DeviceId::new(3),
            "NITRO+ RX 9070 XT".to_owned(),
            "Sapphire".to_owned(),
            DeviceKind::Graphics,
            Control::Driven(aurion_proto::Lighting::of(EffectKind::Solid)),
        )
        .with_zone(Zone::new("Card".to_owned(), aurion_proto::Topology::Single));
        let mut list = DeviceList::new(vec![card]).unwrap();
        let forty = aurion_proto::Brightness::new(40).unwrap();
        list.apply(&Command::SetBrightness {
            target: Target::AllDevices,
            brightness: forty,
        })
        .unwrap();
        let shown = crate::lighting::shown_of(&list, Pick::Device(DeviceId::new(3)));
        assert_eq!(shown.brightness, Shared::Same(forty));
        assert_eq!(params::brightness_words(shown.brightness), "40%");
    }

    /// Returns the height of the controls' column for a device of several units running
    /// `effect`.
    ///
    /// That is its labelled bars, the effect's name and line, a row per parameter and one for
    /// what it runs across when it has one, then brightness.
    ///
    /// # Panics
    ///
    /// When an effect has more rows than a `u16` counts.
    fn device_column(effect: EffectKind) -> f32 {
        let bars = theme::BAR + theme::SPACE_8 + Face::Small.line();
        let about = Face::Strong.line() + theme::SPACE_2 + Face::Small.line();
        let rows = effect.params().len() + usize::from(effect.spatial()) + 1;
        let rows = f32::from(u16::try_from(rows).unwrap());
        rows.mul_add(
            f32::from(theme::PARAM_ROW),
            f32::from(bars + TOP_GAP + about + theme::SPACE_16 + BRIGHTNESS_GAP),
        )
    }

    /// Checks that the tallest column fits the smallest window.
    ///
    /// Every effect's column on a device of several units fits the least height, Chase the
    /// tallest at it, and the least height fits the card of the smallest window under the title
    /// and its line.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn the_tallest_column_fits_the_smallest_window() {
        assert_eq!(device_column(EffectKind::Chase), 436.);
        assert_eq!(device_column(EffectKind::Solid), 236.);
        for effect in EffectKind::VARIANTS {
            assert!(device_column(*effect) <= ZONES, "{}", effect.name());
        }
        let (_, card) = centre::body_in(theme::WINDOW_MIN, 0.);
        assert_eq!(card, 624.);
        let head = Face::Display.line() + theme::SPACE_4 + Face::Ui.line();
        let room =
            2_f32.mul_add(-f32::from(theme::SPACE_48), card) - f32::from(head + theme::SPACE_32);
        assert_eq!(room, 442.);
        assert!(ZONES <= room);
    }

    /// Checks the row the page shows: a unit past its device's last falls back to the device,
    /// a device the list no longer holds to All lights, and rows it holds stay.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_missing_unit_shows_its_device() {
        use aurion_proto::{Control, DeviceId, DeviceKind, Lighting, Topology, Zone};
        let hub = Device::new(
            DeviceId::new(7),
            "UNI HUB SL-Infinity".to_owned(),
            "Lian Li".to_owned(),
            DeviceKind::FanHub,
            Control::Driven(Lighting::of(EffectKind::Solid)),
        )
        .with_zone(Zone::new("Fan 1".to_owned(), Topology::Single))
        .with_zone(Zone::new("Fan 2".to_owned(), Topology::Single));
        let list = DeviceList::new(vec![hub]).unwrap();
        let id = DeviceId::new(7);
        assert_eq!(shown_row(Row::Zone(id, 1), &list), Row::Zone(id, 1));
        assert_eq!(shown_row(Row::Zone(id, 2), &list), Row::Device(id));
        assert_eq!(shown_row(Row::Device(id), &list), Row::Device(id));
        let gone = DeviceId::new(9);
        assert_eq!(shown_row(Row::Zone(gone, 0), &list), Row::All);
        assert_eq!(shown_row(Row::Device(gone), &list), Row::All);
        assert_eq!(shown_row(Row::All, &list), Row::All);
    }

    /// Checks where the main colour is set: on the ring for a unit whose effect takes one, in
    /// a row for a unit whose effect takes none and for a device or All lights.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_a_unit_with_a_colour_gets_the_ring() {
        let id = aurion_proto::DeviceId::new(2);
        assert_eq!(
            ColourAt::of(Row::Zone(id, 0), EffectKind::Solid),
            ColourAt::Ring
        );
        assert_eq!(
            ColourAt::of(Row::Zone(id, 0), EffectKind::Rainbow),
            ColourAt::Row
        );
        assert_eq!(
            ColourAt::of(Row::Device(id), EffectKind::Solid),
            ColourAt::Row
        );
        assert_eq!(ColourAt::of(Row::All, EffectKind::Solid), ColourAt::Row);
    }

    /// Checks what All lights says of a device not driven now: why, in the fault's words,
    /// never that a device another service holds is not connected.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_fault_is_said_in_its_own_words() {
        use aurion_proto::{Control, DeviceId, Fault, Lighting};
        let held = Device::new(
            DeviceId::new(1),
            "UNI HUB SL-Infinity".to_owned(),
            "Lian Li".to_owned(),
            aurion_proto::DeviceKind::FanHub,
            Control::Faulted {
                fault: Fault::AlreadyDriven,
                lighting: Lighting::of(EffectKind::Solid),
            },
        );
        assert_eq!(
            device_state(&held),
            "Not driven: another Aurion service drives it"
        );
        assert_ne!(device_state(&held), "Not connected");
    }

    /// Checks the effect the list marks, through what the selection really shows.
    ///
    /// That is the hub's own, none for the board that waits for its LED counts though it keeps
    /// a lighting, and none while lights differ or none is ready.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn only_the_shared_effect_is_marked() {
        let list = crate::sample::devices().unwrap();
        let ids: Vec<_> = list.devices().iter().map(Device::id).collect();
        let hub = crate::lighting::shown_of(&list, Pick::Device(ids[0])).effect;
        assert_eq!(running(hub), Some(EffectKind::Rainbow));
        let board = crate::lighting::shown_of(&list, Pick::Device(ids[1])).effect;
        assert!(list.devices()[1].lighting().is_some());
        assert_eq!(running(board), None);
        assert_eq!(
            running(Shared::Same(EffectKind::Wave)),
            Some(EffectKind::Wave)
        );
        assert_eq!(running(Shared::Mixed), None);
        assert_eq!(running(Shared::None), None);
    }
}
