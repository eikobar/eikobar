//! The Eikobar → Eikogram Drawing Model projection (`eikogram` feature).
//!
//! [`Bars`] projects into an [`eikogram::Drawing`]: one canvas in module
//! units — the left quiet zone, the module row and the right quiet zone
//! across, the bar height high — a light background rectangle, and one dark
//! rectangle per dark element. The drawing carries no symbology vocabulary,
//! so the reverse direction is not defined on [`Bars`]; decode a symbol
//! through [`FromBars`](crate::FromBars) instead.

use eikogram::{
    Arrangement, Canvas, Color, Draw, DrawBody, Drawing, Fill, Item, PathPaint, Preamble,
    ShapeDraw, ShapeKind, ToDrawing,
};

use crate::bar::Bars;
use crate::projection::LossReport;

/// The default height of the bars in the drawing projection, in modules
/// (the same default as the SVG projection).
pub const DEFAULT_BAR_HEIGHT: f64 = crate::svg::DEFAULT_BAR_HEIGHT;

/// Options for the drawing projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawingOptions {
    /// The height of the bars in modules (default 40).
    pub bar_height: f64,
    /// The colour of the dark bars (default black).
    pub dark: Color,
    /// The colour of the background (default white).
    pub light: Color,
}

impl Default for DrawingOptions {
    fn default() -> Self {
        DrawingOptions {
            bar_height: DEFAULT_BAR_HEIGHT,
            dark: Color::black(),
            light: Color::white(),
        }
    }
}

/// Projects `bars` into the format-free Eikogram Drawing Model.
///
/// The drawing's canvas is `bars.total_width()` modules wide and
/// `options.bar_height` modules high for a linear symbol; a stacked symbol
/// (`rows > 1`) draws each row as a band `options.bar_height` modules high,
/// so its canvas is `rows · options.bar_height` high. The first item fills
/// the canvas with `options.light`; each dark element of the bar symbol
/// follows as a filled rectangle in `options.dark`, at its module position
/// (left quiet zone included).
///
/// # Errors
///
/// Returns a [`LossReport`] when `options.bar_height` is not finite and
/// greater than zero (`invalid-option`).
pub fn to_drawing(bars: &Bars, options: &DrawingOptions) -> Result<Drawing, LossReport> {
    if !options.bar_height.is_finite() || options.bar_height <= 0.0 {
        return Err(LossReport::loss(
            "invalid-option",
            format!(
                "bar_height must be finite and greater than zero, got {}",
                options.bar_height
            ),
        ));
    }
    let width = bars.total_width() as f64;
    let row_count = bars.rows.max(1);
    let height = options.bar_height * row_count as f64;
    let canvas = Canvas {
        width,
        height,
        preamble: Preamble { tx: 0.0, ty: 0.0 },
        degenerate_y_repair: false,
        alias_namespace: false,
        scale: 1,
    };
    let mut items = Vec::new();
    items.push(Item::Draw(Draw {
        paint: solid_paint(options.light),
        arrangement: Arrangement::RegionFillFirst,
        body: DrawBody::Shape(ShapeDraw {
            kind: ShapeKind::Rect {
                x: 0.0,
                y: 0.0,
                width,
                height,
            },
        }),
        ..Draw::default()
    }));
    for row_index in 0..row_count {
        let row_y = row_index as f64 * options.bar_height;
        let mut x = f64::from(bars.quiet_zone.left);
        for element in bars.row_elements(row_index) {
            if element.dark {
                items.push(Item::Draw(Draw {
                    paint: solid_paint(options.dark),
                    arrangement: Arrangement::RegionFillFirst,
                    body: DrawBody::Shape(ShapeDraw {
                        kind: ShapeKind::Rect {
                            x,
                            y: row_y,
                            width: element.modules as f64,
                            height: options.bar_height,
                        },
                    }),
                    ..Draw::default()
                }));
            }
            x += element.modules as f64;
        }
    }
    Ok(Drawing { canvas, items })
}

fn solid_paint(color: Color) -> PathPaint {
    PathPaint {
        fill: Some(Fill::solid(color)),
        ..PathPaint::default()
    }
}

impl ToDrawing for Bars {
    fn to_drawing(&self) -> Result<Drawing, eikogram::LossReport> {
        to_drawing(self, &DrawingOptions::default()).map_err(eikogram_loss)
    }
}

/// Converts a [`LossReport`] into the vector super-model's report (the same
/// code and detail entries).
fn eikogram_loss(report: LossReport) -> eikogram::LossReport {
    let mut out = eikogram::LossReport::faithful();
    for entry in report.entries() {
        out.push(entry.code.clone(), entry.detail.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::{QuietZone, Symbology};
    use crate::projection::ToBars;

    fn sample_bars() -> Bars {
        Bars::new(
            Symbology::Code39,
            "A",
            vec![true, true, false, true],
            QuietZone::symmetric(10),
            None,
        )
        .unwrap()
    }

    #[test]
    fn stacked_symbols_draw_one_band_per_row() {
        let bars = crate::Pdf417::encode_with(
            "HELLO",
            &crate::Pdf417Options::default()
                .with_compaction(crate::Compaction::Text)
                .with_ec_level(0)
                .with_columns(2)
                .with_rows(4),
        )
        .unwrap()
        .to_bars()
        .unwrap();
        let drawing = to_drawing(&bars, &DrawingOptions::default()).unwrap();
        assert_eq!(drawing.canvas.width, 107.0);
        assert_eq!(drawing.canvas.height, 4.0 * DEFAULT_BAR_HEIGHT);
        let rects = shape_rects(&drawing);
        assert_eq!(rects[0], (0.0, 0.0, 107.0, 4.0 * DEFAULT_BAR_HEIGHT));
        let dark: Vec<_> = rects.iter().skip(1).copied().collect();
        let dark_count: usize = (0..4)
            .map(|row| {
                bars.row_elements(row)
                    .iter()
                    .filter(|element| element.dark)
                    .count()
            })
            .sum();
        assert_eq!(dark.len(), dark_count);
        for (index, row) in (0..4).enumerate() {
            let expected_y = index as f64 * DEFAULT_BAR_HEIGHT;
            let first = dark.iter().find(|rect| rect.1 == expected_y).unwrap();
            assert_eq!(first.0, 2.0, "left quiet zone of row {row}");
            assert_eq!(first.3, DEFAULT_BAR_HEIGHT);
        }
    }

    fn shape_rects(drawing: &Drawing) -> Vec<(f64, f64, f64, f64)> {
        drawing
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Draw(draw) => match &draw.body {
                    DrawBody::Shape(ShapeDraw {
                        kind:
                            ShapeKind::Rect {
                                x,
                                y,
                                width,
                                height,
                            },
                    }) => Some((*x, *y, *width, *height)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    #[test]
    fn bars_project_to_a_drawing_with_one_rect_per_dark_element() {
        let bars = sample_bars();
        let drawing = to_drawing(&bars, &DrawingOptions::default()).unwrap();
        assert_eq!(drawing.canvas.width, 24.0);
        assert_eq!(drawing.canvas.height, 40.0);
        assert_eq!(drawing.canvas.scale, 1);
        assert_eq!(drawing.items.len(), 3);
        assert_eq!(
            shape_rects(&drawing),
            vec![
                (0.0, 0.0, 24.0, 40.0),
                (10.0, 0.0, 2.0, 40.0),
                (13.0, 0.0, 1.0, 40.0),
            ]
        );
        let first_paint = match &drawing.items[0] {
            Item::Draw(draw) => draw.paint.fill.as_ref().unwrap().clone(),
            _ => panic!("first item is the background draw"),
        };
        assert!(matches!(
            first_paint.style,
            eikogram::FillStyle::Solid { .. }
        ));
    }

    #[test]
    fn drawing_options_control_height_and_colours() {
        let bars = sample_bars();
        let options = DrawingOptions {
            bar_height: 25.0,
            dark: Color::new(0x43, 0x40, 0xc8),
            light: Color::new(0xfb, 0xfb, 0xfd),
        };
        let drawing = to_drawing(&bars, &options).unwrap();
        assert_eq!(drawing.canvas.height, 25.0);
        let rects = shape_rects(&drawing);
        assert_eq!(rects[1], (10.0, 0.0, 2.0, 25.0));
        match &drawing.items[1] {
            Item::Draw(draw) => {
                let fill = draw.paint.fill.as_ref().unwrap();
                match fill.style {
                    eikogram::FillStyle::Solid { color } => {
                        assert_eq!(color, Color::new(0x43, 0x40, 0xc8));
                    }
                    _ => panic!("dark bar is solid filled"),
                }
            }
            _ => panic!("second item is a dark bar"),
        }
    }

    #[test]
    fn bars_implement_the_eikogram_to_drawing_trait() {
        let bars = sample_bars();
        let drawing = bars.to_drawing().unwrap();
        assert_eq!(drawing.canvas.width, 24.0);
        assert_eq!(drawing.canvas.height, DEFAULT_BAR_HEIGHT);
        assert_eq!(drawing.items.len(), 3);
    }

    #[test]
    fn real_symbols_project_with_the_quiet_zone_offset() {
        let bars = crate::code39::Code39::encode("A")
            .unwrap()
            .to_bars()
            .unwrap();
        let drawing = bars.to_drawing().unwrap();
        assert_eq!(drawing.canvas.width, 67.0);
        let rects = shape_rects(&drawing);
        // Background plus the dark elements of "*A*".
        let dark_rects: Vec<_> = rects.iter().skip(1).copied().collect();
        assert!(!dark_rects.is_empty());
        assert_eq!(
            dark_rects[0].0, 10.0,
            "the first bar starts after the left quiet zone"
        );
        let last = dark_rects.last().unwrap();
        assert_eq!(last.0 + last.2, 10.0 + 47.0);
        assert_eq!(last.3, DEFAULT_BAR_HEIGHT);
    }

    #[test]
    fn rejects_non_positive_or_non_finite_height() {
        let bars = sample_bars();
        for height in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            let report = to_drawing(
                &bars,
                &DrawingOptions {
                    bar_height: height,
                    ..DrawingOptions::default()
                },
            )
            .expect_err("invalid bar height is rejected");
            assert_eq!(report.code(), Some("invalid-option"));
        }
    }
}
