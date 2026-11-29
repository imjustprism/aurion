//! The LED count form of section 5.4: a motherboard's headers each take the number of LEDs
//! the user counted on the strip or fan plugged into it. Nothing lights until it is saved.

use aurion_proto::{Device, DeviceId, LedCount, StripLength, Topology};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, ClickEvent, Context, Div, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div, px,
};

use crate::app::Lights;
use crate::kit::badge::{Badge, Dot, badge};
use crate::kit::button::{Height, Variant, button};
use crate::kit::input::{Entry, NumberError, number_input, parse_count, stepped};
use crate::kit::tooltip::Tip;
use crate::palette::pal;
use crate::theme::{self, Face};
use crate::workspace::Direction;

/// The tooltip of a board's printed header label.
const LABEL_HINT: &str = "Printed beside this header on the motherboard";
/// The width of a header's name column.
const NAME_WIDTH: f32 = 64.;

/// One header's entry in the form.
struct CountField {
    /// The header's name, such as `Header 1`.
    name: String,
    /// The label printed beside the header, such as `D_LED1`.
    label: Option<String>,
    /// The input holding the typed count.
    input: Entity<InputState>,
    /// The most LEDs the header drives.
    max: LedCount,
    /// Why the last save refused this entry, if it did.
    refused: Option<NumberError>,
}

/// The form for one device's strip counts, one field per strip zone in zone order.
pub(crate) struct SetupForm {
    /// The device the counts are for.
    device: DeviceId,
    /// One field per strip zone.
    fields: Vec<CountField>,
    /// Each field's Enter subscription, held while the form is open.
    _subscriptions: Vec<Subscription>,
}

impl SetupForm {
    /// Returns the form for device `id` of `screen`, each field holding the header's count, or
    /// 0 while it has none.
    pub(crate) fn new(
        screen: &Lights,
        id: DeviceId,
        window: &mut Window,
        cx: &mut Context<'_, Lights>,
    ) -> Self {
        let strips: Vec<(String, Option<String>, StripLength)> = screen
            .model
            .read(cx)
            .get(id)
            .map(Device::zones)
            .unwrap_or_default()
            .iter()
            .filter_map(|zone| match zone.topology() {
                Topology::Strip(length) => Some((
                    zone.name().to_owned(),
                    zone.label().map(str::to_owned),
                    length,
                )),
                Topology::Fans { .. } | Topology::Single => None,
            })
            .collect();
        let mut fields = Vec::with_capacity(strips.len());
        let mut subscriptions = Vec::with_capacity(strips.len());
        for (name, label, length) in strips {
            let value = length.count().map_or(0, LedCount::value).to_string();
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, win, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.save_counts(win, cx);
                    }
                },
            ));
            fields.push(CountField {
                name,
                label,
                input,
                max: length.max(),
                refused: None,
            });
        }
        Self {
            device: id,
            fields,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the device the form is for.
    pub(crate) const fn device(&self) -> DeviceId {
        self.device
    }

    /// Returns every entry as a count when all are in range, marking each one that is not;
    /// `None` when any is not.
    pub(crate) fn counts(&mut self, cx: &Context<'_, Lights>) -> Option<Vec<LedCount>> {
        let parsed: Vec<Result<LedCount, NumberError>> = self
            .fields
            .iter()
            .map(|field| parse_count(&field.input.read(cx).value(), field.max))
            .collect();
        for (field, count) in self.fields.iter_mut().zip(&parsed) {
            field.refused = count.err();
        }
        parsed.into_iter().collect::<Result<_, _>>().ok()
    }

    /// Marks every entry refused as past its header's maximum.
    pub(crate) fn refuse_all(&mut self) {
        for field in &mut self.fields {
            field.refused = Some(NumberError::AboveMax { max: field.max });
        }
    }

    /// Steps field `index` one count `direction`, held to its header's range.
    fn step(
        &self,
        index: usize,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<'_, Lights>,
    ) {
        let Some(field) = self.fields.get(index) else {
            return;
        };
        let count = stepped(&field.input.read(cx).value(), direction, field.max);
        field.input.update(cx, |input, cx| {
            input.set_value(count.value().to_string(), window, cx);
        });
    }
}

/// Returns one header's row: its name, the label printed beside it, and its count.
fn field_row(index: usize, field: &CountField, window: &Window, cx: &Context<'_, Lights>) -> Div {
    let label = field.label.as_ref().map(|label| {
        div()
            .id(ElementId::NamedInteger(
                "setup-label".into(),
                u64::try_from(index).unwrap_or(0),
            ))
            .tooltip(Tip::new(LABEL_HINT).build())
            .child(badge(Badge::Count, label.clone(), Dot::Hidden, cx))
    });
    let entry = match field.refused {
        Some(_) => Entry::Refused,
        None => Entry::Fine,
    };
    let step =
        move |this: &mut Lights, direction, win: &mut Window, app: &mut Context<'_, Lights>| {
            if let Some(form) = this.setup.as_ref() {
                form.step(index, direction, win, app);
            }
        };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_8)
        .h(theme::FORM)
        .child(
            Face::Ui
                .apply(div(), cx)
                .w(px(NAME_WIDTH))
                .child(field.name.clone()),
        )
        .child(div().w(px(NAME_WIDTH)).children(label))
        .child(number_input(
            (&field.input, entry),
            theme::COUNT_INPUT_WIDTH,
            step,
            window,
            cx,
        ))
}

/// Returns the line saying why `refused` was refused.
fn reason(refused: NumberError) -> String {
    match refused {
        NumberError::Empty => "Enter a count for each header.".to_owned(),
        NumberError::NotANumber => "Counts are whole numbers.".to_owned(),
        NumberError::AboveMax { max } => format!("A header drives at most {} LEDs.", max.value()),
    }
}

/// Returns the form: one line on what to count, a row per header, the save button and why the
/// last save was refused.
pub(crate) fn form(
    form: &SetupForm,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let error = form
        .fields
        .iter()
        .find_map(|field| field.refused)
        .map(|refused| {
            Face::Small
                .apply(div(), cx)
                .text_color(pal(cx).red)
                .child(reason(refused))
        });
    let fields = div().flex().flex_col().gap(theme::SPACE_6).children(
        form.fields
            .iter()
            .enumerate()
            .map(|(index, field)| field_row(index, field, window, cx)),
    );
    let save = button(
        "save-counts",
        "Save counts",
        (Variant::Primary, Height::Form),
        None,
        cx,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.save_counts(win, cx)));
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::SPACE_12)
        .child(
            Face::Small
                .apply(div(), cx)
                .child("Count the LEDs on each header's strip or fan; 0 for none."),
        )
        .child(fields)
        .child(save)
        .children(error)
}
