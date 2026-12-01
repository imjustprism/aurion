//! The LED count form of section 5.4: a motherboard's headers each take the number of LEDs
//! the user counted on the strip or fan plugged into it. Nothing lights until it is saved.

use aurion_proto::{CommandError, Device, DeviceId, DeviceList, LedCount, StripLength, Topology};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, ClickEvent, Context, Div, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div, px,
};

use crate::app::Lights;
use crate::kit::button::{Height, Variant, button};
use crate::kit::input::{Entry, NumberError, number_input, parse_count, stepped};
use crate::kit::tooltip::Tip;
use crate::model;
use crate::palette::pal;
use crate::theme::{self, Face};
use crate::workspace::Direction;

/// The tooltip of a board's printed header label.
const LABEL_HINT: &str = "Printed beside this header on the motherboard";
/// The width of a header's name column, so the labels and inputs line up.
const NAME_WIDTH: f32 = 88.;
/// The width of a header's printed label column.
const LABEL_WIDTH: f32 = 72.;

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
    /// Why the model refused the last counts saved, if it did.
    refusal: Option<CommandError>,
    /// Each field's Enter subscription, held while the form is open.
    _subscriptions: Vec<Subscription>,
}

impl SetupForm {
    /// Returns the form for device `id` of `screen`, each field holding the header's count, or
    /// empty, showing the header's range such as `0–1024`, while it has none.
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
            let range = format!("0\u{2013}{}", length.max().value());
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(range)
                    .default_value(initial(length))
            });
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
            refusal: None,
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

    /// Records that the model refused the counts for `error`, to say so under the form.
    pub(crate) const fn refuse(&mut self, error: CommandError) {
        self.refusal = Some(error);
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
        Face::Key
            .apply(div(), cx)
            .id(ElementId::NamedInteger(
                "setup-label".into(),
                u64::try_from(index).unwrap_or(0),
            ))
            .tooltip(Tip::new(LABEL_HINT).build())
            .child(label.clone())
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
        .h(theme::PARAM_ROW)
        .child(
            Face::Ui
                .apply(div(), cx)
                .w(px(NAME_WIDTH))
                .child(field.name.clone()),
        )
        .child(div().w(px(LABEL_WIDTH)).children(label))
        .child(number_input(
            (&field.input, entry),
            theme::COUNT_INPUT_WIDTH,
            step,
            window,
            cx,
        ))
}

/// Returns what a field holds when the form opens: the header's count, or nothing while the
/// user has not entered one, so a save never records a count nobody typed.
fn initial(length: StripLength) -> String {
    length
        .count()
        .map_or_else(String::new, |count| count.value().to_string())
}

/// Returns the line saying why `refused` was refused.
fn reason(refused: NumberError) -> String {
    match refused {
        NumberError::Empty => "Enter a count for each header.".to_owned(),
        NumberError::NotANumber => "Counts are whole numbers.".to_owned(),
        NumberError::AboveMax { max } => format!("A header drives at most {} LEDs.", max.value()),
    }
}

/// What to count, the line a page or popover says over the form.
pub(crate) const WHAT_TO_COUNT: &str = "Count the LEDs on each header's strip or fan; 0 for none.";

/// Returns the form: a row per header, the save button in the `save` look and why the last
/// save was refused.
pub(crate) fn form(
    (form, list): (&SetupForm, &DeviceList),
    save: Variant,
    window: &Window,
    cx: &Context<'_, Lights>,
) -> impl IntoElement {
    let error = form
        .fields
        .iter()
        .find_map(|field| field.refused)
        .map(reason)
        .or_else(|| {
            form.refusal
                .map(|error| format!("{}.", model::refusal(list, &error)))
        })
        .map(|line| {
            Face::Small
                .apply(div(), cx)
                .text_color(pal(cx).red)
                .child(line)
        });
    let fields = div().flex().flex_col().children(
        form.fields
            .iter()
            .enumerate()
            .map(|(index, field)| field_row(index, field, window, cx)),
    );
    let save = button("save-counts", "Save counts", (save, Height::Form), None, cx)
        .on_click(cx.listener(|this, _: &ClickEvent, win, cx| this.save_counts(win, cx)));
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::SPACE_24)
        .child(fields)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_8)
                .child(save)
                .children(error),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a header with no count opens empty and one with a count opens holding it.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn unset_headers_open_empty() {
        let unset = StripLength::unset(LedCount::clamped(1024));
        assert_eq!(initial(unset), "");
        let set = unset.with_count(LedCount::clamped(30)).unwrap();
        assert_eq!(initial(set), "30");
    }
}
