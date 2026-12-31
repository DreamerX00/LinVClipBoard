//! Window placement geometry that does not depend on any OS API, so it can
//! be unit-tested everywhere.

/// A screen rectangle in physical pixels; `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    fn overlap_area(&self, other: &Rect) -> i64 {
        let w = (self.right.min(other.right) - self.left.max(other.left)).max(0) as i64;
        let h = (self.bottom.min(other.bottom) - self.top.max(other.top)).max(0) as i64;
        w * h
    }
}

/// Gap kept between the overlay and the window it is placed next to.
const GAP: i32 = 12;
/// Distance kept from the edges of the work area.
const MARGIN: i32 = 8;

/// Where to put a `width` × `height` window so that it covers as little of
/// `avoid` as possible while staying inside `work` (the monitor's work area).
///
/// Used on Windows to open the overlay *beside* the taskbar Search / Start
/// flyout: those flyouts are drawn in a z-order band above every application
/// window, so whatever part of the overlay sits under them is invisible and
/// cannot be clicked.
///
/// Tries, in order: right of `avoid`, left of it, above it. If nothing fits
/// completely, takes the candidate that leaves the most of the overlay
/// uncovered. Returns the top-left corner and the fraction (0.0–1.0) of the
/// overlay that is still covered by `avoid`.
pub fn place_beside(avoid: Rect, work: Rect, width: i32, height: i32) -> ((i32, i32), f32) {
    let clamp_x = |x: i32| x.min(work.right - width - MARGIN).max(work.left + MARGIN);
    let clamp_y = |y: i32| y.min(work.bottom - height - MARGIN).max(work.top + MARGIN);

    // Flyouts open upwards from the taskbar, so beside them the overlay is
    // bottom-aligned with the flyout; above them it is centred on it.
    let beside_y = clamp_y(avoid.bottom - height);
    let candidates = [
        (clamp_x(avoid.right + GAP), beside_y),
        (clamp_x(avoid.left - GAP - width), beside_y),
        (
            clamp_x(avoid.left + (avoid.width() - width) / 2),
            clamp_y(avoid.top - GAP - height),
        ),
    ];

    let area = (width.max(1) as i64) * (height.max(1) as i64);
    let covered = |&(x, y): &(i32, i32)| {
        avoid.overlap_area(&Rect {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        })
    };
    // `min_by_key` keeps the first of equal candidates, so the preference
    // order above decides between positions that fit equally well.
    let best = candidates
        .iter()
        .copied()
        .min_by_key(|c| covered(c))
        .unwrap_or(candidates[0]);
    (best, covered(&best) as f32 / area as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };

    #[test]
    fn goes_right_of_a_left_aligned_flyout() {
        // Windows 10: Search opens above the search box on the left.
        let flyout = Rect {
            left: 0,
            top: 300,
            right: 650,
            bottom: 1032,
        };
        let ((x, y), covered) = place_beside(flyout, WORK, 420, 520);
        assert_eq!(x, 650 + GAP);
        assert_eq!(y + 520, 1032 - MARGIN);
        assert_eq!(covered, 0.0);
    }

    #[test]
    fn goes_left_when_the_right_is_full() {
        let flyout = Rect {
            left: 1300,
            top: 300,
            right: 1920,
            bottom: 1032,
        };
        let ((x, _), covered) = place_beside(flyout, WORK, 420, 520);
        assert_eq!(x, 1300 - GAP - 420);
        assert_eq!(covered, 0.0);
    }

    #[test]
    fn a_centred_flyout_with_little_room_overlaps_as_little_as_possible() {
        // Windows 11: a wide Search flyout centred above the taskbar leaves
        // ~545 px either side, not quite enough for a 540 px overlay.
        let flyout = Rect {
            left: 545,
            top: 200,
            right: 1375,
            bottom: 1032,
        };
        let ((x, _), covered) = place_beside(flyout, WORK, 540, 640);
        assert!(x + 540 <= 1920 - MARGIN && x >= MARGIN);
        assert!(covered > 0.0 && covered < 0.05, "covered {covered}");
    }

    #[test]
    fn a_full_screen_flyout_reports_full_coverage() {
        let ((_, _), covered) = place_beside(WORK, WORK, 420, 520);
        assert_eq!(covered, 1.0);
    }

    #[test]
    fn goes_above_a_short_flyout_when_the_sides_are_full() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 800,
            bottom: 1400,
        };
        let flyout = Rect {
            left: 0,
            top: 900,
            right: 800,
            bottom: 1400,
        };
        let ((_, y), covered) = place_beside(flyout, work, 420, 520);
        assert_eq!(y, 900 - GAP - 520);
        assert_eq!(covered, 0.0);
    }
}
