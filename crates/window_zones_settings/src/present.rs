//! How bindings and zones look on screen.

use gpui::prelude::FluentBuilder as _;
use gpui::{App, Div, ParentElement as _, Pixels, SharedString, Styled as _, div, px};
use gpui_component::ActiveTheme as _;
use window_zones::{Action, Direction, Rect};

/// The display a zone preview draws, in preview units: a 16:9 screen.
pub(crate) const PREVIEW_AREA: Rect = Rect::new(0, 0, 160, 90);

/// Action choices in the order the action picker lists them.
pub(crate) const ACTIONS: [&str; 9] = [
    "Move to a zone",
    "Move to the next display",
    "Move to the previous display",
    "Move to the display on the left",
    "Move to the display on the right",
    "Move to the display above",
    "Move to the display below",
    "Center the window",
    "Restore its earlier size and position",
];

/// The position of `action` in [`ACTIONS`].
pub(crate) fn action_choice(action: &Action) -> usize {
    match action {
        Action::MoveToZone { .. } => 0,
        Action::MoveToNextDisplay {} => 1,
        Action::MoveToPreviousDisplay {} => 2,
        Action::MoveToDisplay { direction } => match direction {
            Direction::Left => 3,
            Direction::Right => 4,
            Direction::Up => 5,
            Direction::Down => 6,
        },
        Action::Center {} => 7,
        Action::Restore {} => 8,
    }
}

/// The action at `choice` in [`ACTIONS`]; moving to a zone needs `zone`.
pub(crate) fn chosen_action(choice: usize, zone: Option<&str>) -> Option<Action> {
    Some(match choice {
        0 => Action::MoveToZone {
            zone: zone?.to_string(),
        },
        1 => Action::MoveToNextDisplay {},
        2 => Action::MoveToPreviousDisplay {},
        3 => Action::MoveToDisplay {
            direction: Direction::Left,
        },
        4 => Action::MoveToDisplay {
            direction: Direction::Right,
        },
        5 => Action::MoveToDisplay {
            direction: Direction::Up,
        },
        6 => Action::MoveToDisplay {
            direction: Direction::Down,
        },
        7 => Action::Center {},
        8 => Action::Restore {},
        _ => return None,
    })
}

pub(crate) fn describe_action(action: &Action) -> SharedString {
    match action {
        Action::MoveToZone { zone } => format!("Move to {zone}").into(),
        action => ACTIONS[action_choice(action)].into(),
    }
}

/// What the platform calls the modifier hotkeys normalize to `cmd`; config files accept each name.
const CMD_KEY: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else if cfg!(windows) {
    "Win"
} else {
    "Super"
};

/// The keys of a normalized hotkey as a person writes them: `alt+ctrl+left` is Alt, Ctrl, Left.
pub(crate) fn hotkey_keys(normalized: &str) -> impl Iterator<Item = SharedString> + '_ {
    normalized.split('+').map(|token| {
        if token == "cmd" {
            return CMD_KEY.into();
        }
        let mut characters = token.chars();
        characters
            .next()
            .map_or_default(|first| {
                format!("{}{}", first.to_ascii_uppercase(), characters.as_str())
            })
            .into()
    })
}

pub(crate) fn pretty_hotkey(normalized: &str) -> String {
    hotkey_keys(normalized).collect::<Vec<_>>().join("+")
}

/// A miniature display with `zone` drawn on it; one preview unit is `scale` pixels.
pub(crate) fn zone_preview(zone: Option<Rect>, scale: f32, cx: &App) -> Div {
    let theme = cx.theme();
    let length = |units: u32| -> Pixels { px(preview_units(units) * scale) };
    div()
        .relative()
        .flex_none()
        .overflow_hidden()
        .w(length(PREVIEW_AREA.width))
        .h(length(PREVIEW_AREA.height))
        .rounded(theme.radius)
        .bg(theme.muted)
        .when_some(zone, |preview, zone| {
            preview.child(
                div()
                    .absolute()
                    .left(length(u32::try_from(zone.x).unwrap_or(0)))
                    .top(length(u32::try_from(zone.y).unwrap_or(0)))
                    .w(length(zone.width))
                    .h(length(zone.height))
                    .rounded(theme.radius)
                    .border_2()
                    .border_color(theme.primary)
                    .bg(theme.primary.opacity(0.3)),
            )
        })
}

/// Preview coordinates stay within [`PREVIEW_AREA`], so they convert without loss.
fn preview_units(value: u32) -> f32 {
    u16::try_from(value).map_or(f32::from(u16::MAX), f32::from)
}

#[cfg(test)]
mod tests {
    use window_zones::Action;
    use window_zones::config::normalize_hotkey;

    use super::{ACTIONS, CMD_KEY, action_choice, chosen_action, pretty_hotkey};

    #[test]
    fn every_action_choice_round_trips() {
        for choice in 0..ACTIONS.len() {
            let action = chosen_action(choice, Some("left-half")).unwrap();
            assert_eq!(action_choice(&action), choice);
        }
        assert_eq!(chosen_action(0, None), None::<Action>);
        assert_eq!(chosen_action(ACTIONS.len(), Some("left-half")), None);
    }

    #[test]
    fn hotkeys_read_as_typed_and_parse_back() {
        for (normalized, typed) in [
            ("alt+ctrl+left", "Alt+Ctrl+Left".to_string()),
            ("ctrl+cmd+return", format!("Ctrl+{CMD_KEY}+Return")),
        ] {
            assert_eq!(pretty_hotkey(normalized), typed);
            assert_eq!(normalize_hotkey(&typed).unwrap(), normalized);
        }
    }
}
