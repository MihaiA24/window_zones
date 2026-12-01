//! The forms inside the add and edit dialogs.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::input::{Input, InputEvent, InputState, NumberInput};
use gpui_component::kbd::Kbd;
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::{ActiveTheme as _, IndexPath, h_flex, v_flex};
use window_zones::config::normalize_hotkey;
use window_zones::{Action, Binding, ZoneDefinition};

use crate::document::Edit;
use crate::present::{
    ACTIONS, PREVIEW_AREA, action_choice, chosen_action, hotkey_keys, pretty_hotkey, zone_preview,
};

/// A dialog form that turns its fields into one edit of the config.
pub(crate) trait EditForm: Render {
    fn edit(&self, cx: &App) -> Result<Edit, String>;
    fn show_error(&mut self, error: SharedString);
}

type Choices = Vec<&'static str>;
type Names = Vec<SharedString>;

pub(crate) struct BindingForm {
    index: Option<usize>,
    hotkey: Entity<InputState>,
    action: Entity<SelectState<Choices>>,
    zone: Entity<SelectState<Names>>,
    error: Option<SharedString>,
    _subscriptions: [Subscription; 3],
}

impl BindingForm {
    /// A form for the binding at `index`, or for a new binding; `zones` lists every zone name.
    pub(crate) fn new(
        index: Option<usize>,
        binding: Option<&Binding>,
        zones: Names,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let text = binding.map_or_default(|binding| pretty_hotkey(&binding.hotkey));
        let hotkey = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ctrl+Super+Left")
                .default_value(text)
        });
        let choice = binding.map_or(0, |binding| action_choice(&binding.action));
        let action = cx
            .new(|cx| SelectState::new(ACTIONS.to_vec(), Some(IndexPath::new(choice)), window, cx));
        let zone_row = match binding.map(|binding| &binding.action) {
            Some(Action::MoveToZone { zone }) => zones.iter().position(|name| name == zone),
            _ => None,
        };
        let zone = cx.new(|cx| {
            SelectState::new(
                zones,
                Some(IndexPath::new(zone_row.unwrap_or(0))),
                window,
                cx,
            )
        });
        let subscriptions = [
            cx.subscribe_in(&hotkey, window, |form, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    form.error = None;
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &action,
                window,
                |form, _, _: &SelectEvent<Choices>, _, cx| {
                    form.error = None;
                    cx.notify();
                },
            ),
            cx.subscribe_in(&zone, window, |form, _, _: &SelectEvent<Names>, _, cx| {
                form.error = None;
                cx.notify();
            }),
        ];
        Self {
            index,
            hotkey,
            action,
            zone,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn choice(&self, cx: &App) -> Option<usize> {
        let label = self.action.read(cx).selected_value()?;
        ACTIONS.iter().position(|choice| choice == label)
    }
}

impl EditForm for BindingForm {
    fn edit(&self, cx: &App) -> Result<Edit, String> {
        let choice = self.choice(cx).ok_or("Choose an action")?;
        let zone = self.zone.read(cx).selected_value().cloned();
        let action = chosen_action(choice, zone.as_deref()).ok_or("Choose a zone")?;
        Ok(Edit::PutBinding {
            index: self.index,
            binding: Binding {
                hotkey: self.hotkey.read(cx).value().to_string(),
                action,
            },
        })
    }

    fn show_error(&mut self, error: SharedString) {
        self.error = Some(error);
    }
}

impl Render for BindingForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = cx.theme();
        let text = self.hotkey.read(cx).value();
        let keys = if text.trim().is_empty() {
            note(
                "Modifiers and one key joined by +, such as Ctrl+Alt+Left.",
                cx,
            )
        } else {
            match normalize_hotkey(&text) {
                Ok(normalized) => h_flex()
                    .gap_1()
                    .children(hotkey_keys(&normalized).map(Kbd::label)),
                Err(error) => div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(error.to_string()),
            }
        };
        let moves_to_zone = self.choice(cx) == Some(0);
        v_flex()
            .gap_4()
            .child(field(
                "Hotkey",
                v_flex().gap_2().child(Input::new(&self.hotkey)).child(keys),
            ))
            .child(field("Action", Select::new(&self.action)))
            .when(moves_to_zone, |form| {
                form.child(field("Zone", Select::new(&self.zone)))
            })
            .when_some(self.error.clone(), |form, error| {
                form.child(problem(error, cx))
            })
    }
}

const BOUNDS: [&str; 4] = ["Left (%)", "Top (%)", "Width (%)", "Height (%)"];

pub(crate) struct ZoneForm {
    previous: Option<String>,
    name: Entity<InputState>,
    /// Left, top, width and height, in percent of the display.
    bounds: [Entity<InputState>; 4],
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl ZoneForm {
    /// A form for the custom zone `previous`, or for a new zone.
    pub(crate) fn new(
        previous: Option<(&str, ZoneDefinition)>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (name, zone) = previous.unwrap_or((
            "",
            ZoneDefinition {
                x: 25,
                y: 0,
                width: 50,
                height: 100,
            },
        ));
        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("wide-center")
                .default_value(name)
        });
        let bounds = [zone.x, zone.y, zone.width, zone.height].map(|percent| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .min(0.)
                    .max(100.)
                    .step(1.)
                    .default_value(percent.to_string())
            })
        });
        let subscriptions = std::iter::once(&name_input)
            .chain(&bounds)
            .map(|input| {
                cx.subscribe_in(input, window, |form, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        form.error = None;
                        cx.notify();
                    }
                })
            })
            .collect();
        Self {
            previous: previous.map(|(name, _)| name.to_string()),
            name: name_input,
            bounds,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn zone(&self, cx: &App) -> Option<ZoneDefinition> {
        let [x, y, width, height] = self
            .bounds
            .each_ref()
            .map(|input| input.read(cx).value().trim().parse::<u32>().ok());
        Some(ZoneDefinition {
            x: x?,
            y: y?,
            width: width?,
            height: height?,
        })
    }
}

impl EditForm for ZoneForm {
    fn edit(&self, cx: &App) -> Result<Edit, String> {
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return Err("Name the zone".to_string());
        }
        let zone = self
            .zone(cx)
            .ok_or("Position and size are whole percentages, from 0 to 100")?;
        Ok(Edit::PutZone {
            previous: self.previous.clone(),
            name,
            zone,
        })
    }

    fn show_error(&mut self, error: SharedString) {
        self.error = Some(error);
    }
}

impl Render for ZoneForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let zone = self.zone(cx).map(|zone| zone.rect_in_area(PREVIEW_AREA));
        v_flex()
            .gap_4()
            .child(field("Name", Input::new(&self.name)))
            .child(
                h_flex().gap_3().children(
                    BOUNDS
                        .iter()
                        .zip(&self.bounds)
                        .map(|(label, input)| field(label, NumberInput::new(input)).flex_1()),
                ),
            )
            .child(h_flex().justify_center().child(zone_preview(zone, 2.5, cx)))
            .when_some(self.error.clone(), |form, error| {
                form.child(problem(error, cx))
            })
    }
}

fn field(label: &'static str, control: impl IntoElement) -> Div {
    v_flex()
        .gap_1p5()
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(label),
        )
        .child(control)
}

fn note(text: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn problem(error: SharedString, cx: &App) -> Div {
    div().text_sm().text_color(cx.theme().danger).child(error)
}
