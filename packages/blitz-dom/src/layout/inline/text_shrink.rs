//! `--text-shrink`: shrink-to-fit text, switched on by an inherited custom
//! property.
//!
//! ```css
//! --text-shrink: none | [ <px> | <percentage> ] ellipsis?
//! ```
//!
//! An inline formatting context whose unbreakable content (min-content width:
//! a `nowrap` line, a long word, a `pre` line) is wider than its content box
//! is laid out again with every font size, letter and word spacing, absolute
//! line height and `vertical-align` length scaled by one factor, chosen so
//! that the content fits. The factor stops where the block container's own
//! font size reaches the minimum (a length, or a percentage of that font
//! size). What still overflows at the minimum is left to `text-overflow`, or
//! cut with a "…" when `ellipsis` is given, whatever the box's `overflow`.
//!
//! Intrinsic sizes follow: the max-content width stays natural, and the
//! min-content width is that of the text at the minimum size (nothing with
//! `ellipsis`, as the text can then be cut anywhere), so flex and grid items
//! shrink with their container.
//!
//! The property is unregistered, so it inherits: set it once on `:root`.
//! `none`, an invalid value or no value leaves text alone.
//!
//! This module holds the parsing and the arithmetic. It is free of DOM and
//! style types, like [`super::text_overflow`]; inline layout does the
//! rebuilding.

use super::text_overflow::OVERFLOW_SLACK;

/// The custom property's name, without its leading `--`.
pub const PROPERTY: &str = "text-shrink";

/// How many times a layout may be rebuilt at a smaller size in one fit. The
/// first rebuild uses the factor that would fit if text scaled linearly; the
/// others correct for what doesn't (optical sizes, hinting, inline boxes).
pub const MAX_PASSES: usize = 3;

/// The smallest factor text is ever scaled by, so that a `0` minimum still
/// leaves Parley a positive font size.
const SMALLEST_SCALE: f32 = 0.01;

/// The smallest size text may shrink to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MinSize {
    /// A font size in CSS px.
    Px(f32),
    /// A fraction of the block container's font size (`50%` is `0.5`).
    Fraction(f32),
}

/// A parsed `--text-shrink` value other than `none`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShrink {
    pub min: MinSize,
    /// Draw a "…" where a line still overflows at the minimum size, even in
    /// a box with `overflow: visible`.
    pub ellipsis: bool,
}

impl TextShrink {
    /// The smallest factor the text of a block container whose font size is
    /// `font_size_px` may be scaled by, at most `1`.
    pub fn min_scale(&self, font_size_px: f32) -> f32 {
        let scale = match self.min {
            MinSize::Px(px) if font_size_px > 0.0 => px / font_size_px,
            MinSize::Px(_) => 1.0,
            MinSize::Fraction(fraction) => fraction,
        };
        scale.clamp(SMALLEST_SCALE, 1.0)
    }
}

/// Parses a `--text-shrink` value: a size, optionally followed by
/// `ellipsis`. Returns `None` for `none` and for anything invalid.
pub fn parse(css: &str) -> Option<TextShrink> {
    let mut tokens = css.split_ascii_whitespace();
    let min = parse_size(tokens.next()?)?;
    let ellipsis = match tokens.next() {
        None => false,
        Some(token) if token.eq_ignore_ascii_case("ellipsis") => true,
        Some(_) => return None,
    };
    if tokens.next().is_some() {
        return None;
    }
    Some(TextShrink { min, ellipsis })
}

fn parse_size(token: &str) -> Option<MinSize> {
    let number = |digits: &str| {
        let value: f32 = digits.parse().ok()?;
        (value.is_finite() && value >= 0.0).then_some(value)
    };
    if let Some(digits) = token.strip_suffix('%') {
        return number(digits).map(|percent| MinSize::Fraction(percent / 100.0));
    }
    let len = token.len();
    if len > 2 && token.is_char_boundary(len - 2) && token[len - 2..].eq_ignore_ascii_case("px") {
        return number(&token[..len - 2]).map(MinSize::Px);
    }
    // A unitless zero is a valid length.
    (number(token) == Some(0.0)).then_some(MinSize::Px(0.0))
}

/// Text measured at a factor: its min-content `width`, in layout units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub scale: f32,
    pub width: f32,
}

/// The next factor to lay text out at to fit it in `width` (layout units),
/// given its min-content width at the `current` factor and, if any, at a
/// `previous`, larger one. `None` once it fits, within [`OVERFLOW_SLACK`], or
/// once `current` is already the minimum.
///
/// Width is taken to be linear in the factor: through both samples (a secant
/// step, which accounts for inline boxes, which don't scale, and for optical
/// sizes), or else proportional to it. The result is floored at `min_scale`,
/// and is always smaller than `current.scale`.
pub fn next_scale(
    current: Sample,
    previous: Option<Sample>,
    width: f32,
    min_scale: f32,
) -> Option<f32> {
    if current.width <= width + OVERFLOW_SLACK || current.scale <= min_scale {
        return None;
    }
    let width = width.max(0.0);
    let proportional = current.scale * width / current.width;
    let next = match previous {
        Some(previous) if previous.scale > current.scale && previous.width > current.width => {
            let slope = (previous.width - current.width) / (previous.scale - current.scale);
            current.scale - (current.width - width) / slope
        }
        _ => proportional,
    };
    let next = if next.is_finite() && next < current.scale {
        next
    } else {
        proportional
    };
    Some(next.max(min_scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shrink(min: MinSize, ellipsis: bool) -> Option<TextShrink> {
        Some(TextShrink { min, ellipsis })
    }

    #[test]
    fn parses_a_size_and_the_ellipsis_keyword() {
        assert_eq!(parse("10px"), shrink(MinSize::Px(10.0), false));
        assert_eq!(parse("  9.5px  "), shrink(MinSize::Px(9.5), false));
        assert_eq!(parse("10PX Ellipsis"), shrink(MinSize::Px(10.0), true));
        assert_eq!(parse("75%"), shrink(MinSize::Fraction(0.75), false));
        assert_eq!(parse("50% ellipsis"), shrink(MinSize::Fraction(0.5), true));
        assert_eq!(parse("0"), shrink(MinSize::Px(0.0), false));
        assert_eq!(parse("0px\tellipsis"), shrink(MinSize::Px(0.0), true));
    }

    #[test]
    fn none_and_invalid_values_are_none() {
        for css in [
            "",
            "none",
            "ellipsis",
            "ellipsis 10px",
            "10px ellipsis ellipsis",
            "10px 12px",
            "10",
            "10em",
            "px",
            "%",
            "-1px",
            "-5%",
            "NaNpx",
            "infpx",
            "1e40px",
            "10px clip",
            "calc(10px)",
        ] {
            assert_eq!(parse(css), None, "{css:?}");
        }
    }

    #[test]
    fn min_scale_is_the_minimum_over_the_font_size() {
        let px = |px| TextShrink {
            min: MinSize::Px(px),
            ellipsis: false,
        };
        assert_eq!(px(12.0).min_scale(16.0), 0.75);
        // A minimum above the font size never grows text.
        assert_eq!(px(20.0).min_scale(16.0), 1.0);
        assert_eq!(px(12.0).min_scale(0.0), 1.0);
        assert_eq!(px(0.0).min_scale(16.0), SMALLEST_SCALE);
        let fraction = |fraction| TextShrink {
            min: MinSize::Fraction(fraction),
            ellipsis: false,
        };
        assert_eq!(fraction(0.6).min_scale(40.0), 0.6);
        assert_eq!(fraction(1.5).min_scale(40.0), 1.0);
    }

    fn sample(scale: f32, width: f32) -> Sample {
        Sample { scale, width }
    }

    #[test]
    fn next_scale_starts_proportionally() {
        assert_eq!(next_scale(sample(1.0, 200.0), None, 100.0, 0.25), Some(0.5));
    }

    #[test]
    fn next_scale_follows_the_secant() {
        // 100 of the 200 don't scale (an inline box): half the size leaves 150.
        let natural = sample(1.0, 200.0);
        let half = sample(0.5, 150.0);
        let next = next_scale(half, Some(natural), 120.0, 0.1).unwrap();
        assert!((next - 0.2).abs() < 1e-6, "{next}");
        // A secant that would not shrink falls back to proportional.
        let flat = sample(0.5, 200.0);
        assert_eq!(next_scale(flat, Some(natural), 100.0, 0.1), Some(0.25));
    }

    #[test]
    fn next_scale_stops_at_the_minimum() {
        assert_eq!(next_scale(sample(1.0, 400.0), None, 100.0, 0.5), Some(0.5));
        assert_eq!(next_scale(sample(0.5, 200.0), None, 100.0, 0.5), None);
        assert_eq!(next_scale(sample(1.0, 400.0), None, 0.0, 0.5), Some(0.5));
        // An inline box wider than the box: the secant goes below zero.
        let natural = sample(1.0, 300.0);
        let half = sample(0.5, 250.0);
        assert_eq!(next_scale(half, Some(natural), 100.0, 0.25), Some(0.25));
    }

    #[test]
    fn next_scale_stops_once_it_fits() {
        assert_eq!(next_scale(sample(1.0, 100.0), None, 100.0, 0.25), None);
        let slack = 100.0 + OVERFLOW_SLACK;
        assert_eq!(next_scale(sample(1.0, slack), None, 100.0, 0.25), None);
        assert_eq!(next_scale(sample(0.8, 60.0), None, 100.0, 0.25), None);
    }
}
