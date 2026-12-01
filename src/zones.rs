use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

/// Built-in zones available in config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum BuiltInZone {
    LeftHalf,
    RightHalf,
    TopHalf,
    BottomHalf,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    LeftThird,
    CenterThird,
    RightThird,
    LeftTwoThirds,
    RightTwoThirds,
    Maximize,
}

pub const ALL_BUILT_IN_ZONES: [BuiltInZone; 14] = [
    BuiltInZone::LeftHalf,
    BuiltInZone::RightHalf,
    BuiltInZone::TopHalf,
    BuiltInZone::BottomHalf,
    BuiltInZone::TopLeft,
    BuiltInZone::TopRight,
    BuiltInZone::BottomLeft,
    BuiltInZone::BottomRight,
    BuiltInZone::LeftThird,
    BuiltInZone::CenterThird,
    BuiltInZone::RightThird,
    BuiltInZone::LeftTwoThirds,
    BuiltInZone::RightTwoThirds,
    BuiltInZone::Maximize,
];

/// User-defined zone geometry expressed in percentages of a display usable area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ZoneDefinition {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ZoneDefinition {
    pub fn rect_in_area(&self, usable_area: Rect) -> Rect {
        let (x, width) = percent_span(self.x, self.width, usable_area.width);
        let (y, height) = percent_span(self.y, self.height, usable_area.height);
        Rect::new(
            usable_area.x.saturating_add_unsigned(x),
            usable_area.y.saturating_add_unsigned(y),
            width,
            height,
        )
    }
}

fn percent_span(start: u32, length: u32, dimension: u32) -> (u32, u32) {
    // At most 100% of the dimension always fits, so the fallback is never taken.
    let to_pixel = |percent: u32| {
        u32::try_from(u64::from(dimension) * u64::from(percent.min(100)) / 100).unwrap_or(dimension)
    };
    let end = to_pixel(start.saturating_add(length));
    let start = to_pixel(start).min(dimension.saturating_sub(1));
    (start, at_least_one_pixel(end - start, dimension))
}

/// Keeps a span inside a nonempty dimension at least one pixel across.
fn at_least_one_pixel(span: u32, dimension: u32) -> u32 {
    span.max(dimension.min(1))
}

impl BuiltInZone {
    /// The name config files use for this zone.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            BuiltInZone::LeftHalf => "left-half",
            BuiltInZone::RightHalf => "right-half",
            BuiltInZone::TopHalf => "top-half",
            BuiltInZone::BottomHalf => "bottom-half",
            BuiltInZone::TopLeft => "top-left",
            BuiltInZone::TopRight => "top-right",
            BuiltInZone::BottomLeft => "bottom-left",
            BuiltInZone::BottomRight => "bottom-right",
            BuiltInZone::LeftThird => "left-third",
            BuiltInZone::CenterThird => "center-third",
            BuiltInZone::RightThird => "right-third",
            BuiltInZone::LeftTwoThirds => "left-two-thirds",
            BuiltInZone::RightTwoThirds => "right-two-thirds",
            BuiltInZone::Maximize => "maximize",
        }
    }
}

pub fn built_in_zone_from_name(name: &str) -> Option<BuiltInZone> {
    ALL_BUILT_IN_ZONES
        .into_iter()
        .find(|zone| zone.name() == name)
}

/// Calculates a zone rectangle inside a display usable area.
///
/// Rounding is deterministic and edge-preserving: right/bottom anchored zones
/// end exactly on the usable area's outer edge, and maximize equals usable area.
/// A zone is at least one pixel wide and high inside a nonempty usable area.
pub fn rect_for_zone(
    zone: &str,
    usable_area: Rect,
    custom_zones: &BTreeMap<String, ZoneDefinition>,
) -> Option<Rect> {
    if let Some(builtin) = built_in_zone_from_name(zone) {
        return Some(rect_for_built_in_zone(builtin, usable_area));
    }

    custom_zones
        .get(zone)
        .map(|definition| definition.rect_in_area(usable_area))
}

pub fn rect_for_built_in_zone(zone: BuiltInZone, usable_area: Rect) -> Rect {
    match zone {
        BuiltInZone::LeftHalf => left_fraction(usable_area, 2),
        BuiltInZone::RightHalf => right_fraction(usable_area, 2),
        BuiltInZone::TopHalf => top_half(usable_area),
        BuiltInZone::BottomHalf => bottom_half(usable_area),
        BuiltInZone::TopLeft => top_half(left_fraction(usable_area, 2)),
        BuiltInZone::TopRight => top_half(right_fraction(usable_area, 2)),
        BuiltInZone::BottomLeft => bottom_half(left_fraction(usable_area, 2)),
        BuiltInZone::BottomRight => bottom_half(right_fraction(usable_area, 2)),
        BuiltInZone::LeftThird => left_fraction(usable_area, 3),
        BuiltInZone::CenterThird => center_third(usable_area),
        BuiltInZone::RightThird => right_fraction(usable_area, 3),
        BuiltInZone::LeftTwoThirds => left_two_thirds(usable_area),
        BuiltInZone::RightTwoThirds => right_two_thirds(usable_area),
        BuiltInZone::Maximize => usable_area,
    }
}

fn left_fraction(area: Rect, denominator: u32) -> Rect {
    let width = at_least_one_pixel(area.width / denominator, area.width);
    Rect::new(area.x, area.y, width, area.height)
}

fn right_fraction(area: Rect, denominator: u32) -> Rect {
    let width = at_least_one_pixel(area.width / denominator, area.width);
    Rect::new(area.right() - width as i32, area.y, width, area.height)
}

fn top_half(area: Rect) -> Rect {
    let height = at_least_one_pixel(area.height / 2, area.height);
    Rect::new(area.x, area.y, area.width, height)
}

fn bottom_half(area: Rect) -> Rect {
    let height = at_least_one_pixel(area.height / 2, area.height);
    Rect::new(area.x, area.bottom() - height as i32, area.width, height)
}

fn center_third(area: Rect) -> Rect {
    let left_width = area.width / 3;
    let right_width = area.width / 3;
    let center_width = area.width - left_width - right_width;

    Rect::new(
        area.x + left_width as i32,
        area.y,
        center_width,
        area.height,
    )
}

fn left_two_thirds(area: Rect) -> Rect {
    let right_third_width = area.width / 3;
    Rect::new(area.x, area.y, area.width - right_third_width, area.height)
}

fn right_two_thirds(area: Rect) -> Rect {
    let left_third_width = area.width / 3;
    Rect::new(
        area.x + left_third_width as i32,
        area.y,
        area.width - left_third_width,
        area.height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_built_in_and_custom_zones() {
        let area = Rect::new(0, 0, 100, 100);
        let mut custom = BTreeMap::new();
        custom.insert(
            "left-top-quarter".to_string(),
            ZoneDefinition {
                x: 0,
                y: 0,
                width: 25,
                height: 25,
            },
        );

        assert_eq!(
            rect_for_zone("left-half", area, &custom),
            Some(Rect::new(0, 0, 50, 100))
        );
        assert_eq!(
            rect_for_zone("left-top-quarter", area, &custom),
            Some(Rect::new(0, 0, 25, 25))
        );
        assert_eq!(rect_for_zone("missing", area, &custom), None);
    }

    #[test]
    fn custom_zones_are_clamped_to_usable_area_boundaries() {
        let area = Rect::new(10, 20, 100, 40);
        let zone = ZoneDefinition {
            x: 10,
            y: 12,
            width: 55,
            height: 50,
        };

        assert_eq!(zone.rect_in_area(area), Rect::new(20, 24, 55, 20));
    }

    #[test]
    fn custom_zone_spans_at_least_one_pixel_per_axis() {
        let area = Rect::new(-10, 20, 80, 80);
        let custom = BTreeMap::from([(
            "tiny".to_string(),
            ZoneDefinition {
                x: 95,
                y: 95,
                width: 1,
                height: 1,
            },
        )]);

        assert_eq!(
            rect_for_zone("tiny", area, &custom),
            Some(Rect::new(66, 96, 1, 1))
        );
    }

    #[test]
    fn built_in_zones_fit_a_one_pixel_usable_area() {
        let area = Rect::new(-10, 20, 1, 1);
        for zone in ALL_BUILT_IN_ZONES {
            assert_eq!(rect_for_built_in_zone(zone, area), area, "{zone:?}");
        }
    }

    #[test]
    fn calculates_basic_halves_and_maximize() {
        let area = Rect::new(10, 20, 1920, 1080);

        assert_eq!(
            rect_for_zone("left-half", area, &BTreeMap::new()),
            Some(Rect::new(10, 20, 960, 1080))
        );
        assert_eq!(
            rect_for_zone("right-half", area, &BTreeMap::new()),
            Some(Rect::new(970, 20, 960, 1080))
        );
        assert_eq!(
            rect_for_zone("maximize", area, &BTreeMap::new()),
            Some(area)
        );
    }

    #[test]
    fn preserves_edges_for_uneven_thirds() {
        let area = Rect::new(0, 0, 100, 50);

        assert_eq!(
            rect_for_zone("left-third", area, &BTreeMap::new()),
            Some(Rect::new(0, 0, 33, 50))
        );
        assert_eq!(
            rect_for_zone("center-third", area, &BTreeMap::new()),
            Some(Rect::new(33, 0, 34, 50))
        );
        assert_eq!(
            rect_for_zone("right-third", area, &BTreeMap::new()),
            Some(Rect::new(67, 0, 33, 50))
        );
        assert_eq!(
            rect_for_zone("right-third", area, &BTreeMap::new())
                .unwrap()
                .right(),
            100
        );
    }

    #[test]
    fn preserves_outer_edges_for_two_thirds() {
        let area = Rect::new(5, 0, 100, 50);

        let left = rect_for_zone("left-two-thirds", area, &BTreeMap::new()).unwrap();
        let right = rect_for_zone("right-two-thirds", area, &BTreeMap::new()).unwrap();

        assert_eq!(left, Rect::new(5, 0, 67, 50));
        assert_eq!(right, Rect::new(38, 0, 67, 50));
        assert_eq!(left.x, area.x);
        assert_eq!(right.right(), area.right());
    }

    #[test]
    fn vertical_halves_and_quarters_preserve_outer_edges_on_odd_areas() {
        let area = Rect::new(-1921, 31, 1921, 1049);
        let zone = |name| rect_for_zone(name, area, &BTreeMap::new()).unwrap();

        assert_eq!(zone("top-half"), Rect::new(-1921, 31, 1921, 524));
        assert_eq!(zone("bottom-half"), Rect::new(-1921, 556, 1921, 524));
        assert_eq!(zone("bottom-half").bottom(), area.bottom());
        assert_eq!(zone("top-left"), Rect::new(-1921, 31, 960, 524));
        assert_eq!(zone("top-right"), Rect::new(-960, 31, 960, 524));
        assert_eq!(zone("bottom-left"), Rect::new(-1921, 556, 960, 524));
        assert_eq!(zone("bottom-right"), Rect::new(-960, 556, 960, 524));
        assert_eq!(zone("bottom-right").right(), area.right());
        assert_eq!(zone("bottom-right").bottom(), area.bottom());
    }
}
