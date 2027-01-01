//! SVG projection: renders a [`Bars`] symbol — or a [`BarDocument`] label
//! sheet — as a deterministic SVG document.
//!
//! The renderer is dependency-free and works from the resolved model: the
//! dark elements of [`Bars::elements`] become one `<rect>` each, the quiet
//! zone is applied around the module row, and the output carries a
//! module-unit `viewBox` so it scales without loss. The same output is
//! produced for the same model and options on every run.

use crate::bar::{BarDocument, Bars};
use crate::projection::LossReport;

/// The default height of the bars, in modules.
pub const DEFAULT_BAR_HEIGHT: f64 = 40.0;

/// The default size of one module in SVG user units.
pub const DEFAULT_MODULE_SIZE: f64 = 2.0;

/// The default dark (bar) colour.
pub const DEFAULT_DARK: &str = "#000000";

/// The default light (background) colour.
pub const DEFAULT_LIGHT: &str = "#ffffff";

/// Padding around a [`BarDocument`] label sheet, in modules.
pub const DOCUMENT_PADDING: f64 = 12.0;

/// Title font size of a [`BarDocument`] label sheet, in modules.
pub const DOCUMENT_TITLE_SIZE: f64 = 14.0;

/// Caption font size of a [`BarDocument`] label sheet, in modules.
pub const DOCUMENT_CAPTION_SIZE: f64 = 12.0;

/// Options for the SVG projection.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SvgOptions {
    /// The size of one module in SVG user units (default 2: a 113-module
    /// retail symbol is 226 units wide). Must be finite and greater than
    /// zero.
    pub module_size: f64,
    /// The height of the bars in modules (default 40). Must be finite and
    /// greater than zero.
    pub bar_height: f64,
    /// Foreground (dark bar) colour, `#RGB` or `#RRGGBB`.
    pub dark: String,
    /// Background (light) colour, `#RGB` or `#RRGGBB`.
    pub light: String,
}

impl Default for SvgOptions {
    fn default() -> Self {
        SvgOptions {
            module_size: DEFAULT_MODULE_SIZE,
            bar_height: DEFAULT_BAR_HEIGHT,
            dark: DEFAULT_DARK.to_string(),
            light: DEFAULT_LIGHT.to_string(),
        }
    }
}

/// Formats a number for SVG output: integral values print without a decimal
/// point, other values in Rust's shortest round-trip form.
fn number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Whether `value` is `#RGB` or `#RRGGBB` in hexadecimal.
fn is_hex_colour(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn check_options(options: &SvgOptions) -> Result<(), LossReport> {
    if !options.module_size.is_finite() || options.module_size <= 0.0 {
        return Err(LossReport::loss(
            "invalid-option",
            format!(
                "module_size must be finite and greater than zero, got {}",
                options.module_size
            ),
        ));
    }
    if !options.bar_height.is_finite() || options.bar_height <= 0.0 {
        return Err(LossReport::loss(
            "invalid-option",
            format!(
                "bar_height must be finite and greater than zero, got {}",
                options.bar_height
            ),
        ));
    }
    for (name, value) in [("dark", &options.dark), ("light", &options.light)] {
        if !is_hex_colour(value) {
            return Err(LossReport::loss(
                "invalid-colour",
                format!("{name} colour {value:?} is not a #RGB or #RRGGBB hexadecimal colour"),
            ));
        }
    }
    Ok(())
}

/// Escapes text for XML character data.
fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Appends one `<rect>` per dark element of `bars`, starting at `x_offset`
/// modules from the left edge of the canvas and applying the left quiet
/// zone. `height` is the height of one row: a stacked symbol draws its rows
/// as horizontal bands of `height` modules from `y` downward.
fn push_dark_rects(
    out: &mut String,
    bars: &Bars,
    x_offset: f64,
    y: f64,
    height: f64,
    options: &SvgOptions,
) {
    let height_text = number(height);
    let row_count = bars.rows.max(1);
    for row_index in 0..row_count {
        let row_y = y + row_index as f64 * height;
        let row_y_text = number(row_y);
        let mut x = x_offset + f64::from(bars.quiet_zone.left);
        for element in bars.row_elements(row_index) {
            if element.dark {
                out.push_str(&format!(
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>\n",
                    number(x),
                    row_y_text,
                    element.modules,
                    height_text,
                    options.dark
                ));
            }
            x += element.modules as f64;
        }
    }
}

/// Renders `bars` as an SVG document.
///
/// The `viewBox` is in module units — the left quiet zone, the symbol and
/// the right quiet zone across, and `options.bar_height` high for a linear
/// symbol (`rows == 1`). A stacked symbol (`rows > 1`, PDF417) draws each
/// row as a band `options.bar_height` modules high, so its `viewBox` is
/// `rows · options.bar_height` high. The `width` and `height` attributes
/// scale the viewBox by `options.module_size`.
///
/// # Errors
///
/// Returns a [`LossReport`] when an option is not finite and positive
/// (`invalid-option`) or a colour is not `#RGB` / `#RRGGBB`
/// (`invalid-colour`).
pub fn to_svg(bars: &Bars, options: &SvgOptions) -> Result<String, LossReport> {
    check_options(options)?;
    let total_width = bars.total_width();
    let height = options.bar_height * bars.rows.max(1) as f64;
    let height_text = number(height);
    let mut out = String::new();
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total_width} {height_text}\" width=\"{width_text}\" height=\"{px_height}\" shape-rendering=\"crispEdges\" role=\"img\" aria-label=\"{title} bar code\">\n",
        width_text = number(total_width as f64 * options.module_size),
        px_height = number(height * options.module_size),
        title = escape_xml(bars.symbology.title()),
    ));
    out.push_str(&format!(
        "<rect width=\"{total_width}\" height=\"{height_text}\" fill=\"{light}\"/>\n",
        light = options.light
    ));
    push_dark_rects(&mut out, bars, 0.0, 0.0, options.bar_height, options);
    out.push_str("</svg>\n");
    Ok(out)
}

/// Renders a [`BarDocument`] label sheet as an SVG document: the optional
/// title, then each item's symbol stacked vertically with its optional
/// caption centred beneath it.
///
/// The layout is deterministic in module units: `DOCUMENT_PADDING` around
/// the sheet, `options.bar_height` per symbol, the title at
/// `DOCUMENT_TITLE_SIZE` and captions at `DOCUMENT_CAPTION_SIZE`. Titles
/// and captions are XML-escaped; the canvas is as wide as the widest item
/// (or the estimated width of the title).
///
/// # Errors
///
/// Returns a [`LossReport`] under the same conditions as [`to_svg`].
pub fn document_to_svg(document: &BarDocument, options: &SvgOptions) -> Result<String, LossReport> {
    check_options(options)?;
    let padding = DOCUMENT_PADDING;
    let title_step = DOCUMENT_TITLE_SIZE + 10.0;
    let caption_step = DOCUMENT_CAPTION_SIZE + 6.0;
    let item_gap = 14.0;

    // Width: the widest symbol, or the title estimate (0.6 em per glyph).
    let mut content_width = 60.0f64;
    for item in &document.items {
        content_width = content_width.max(item.bars.total_width() as f64);
    }
    if let Some(title) = &document.title {
        let estimate = title.chars().count() as f64 * DOCUMENT_TITLE_SIZE * 0.6;
        content_width = content_width.max(estimate);
    }
    if let Some(caption) = document
        .items
        .iter()
        .filter_map(|item| item.caption.as_deref())
        .map(|caption| caption.chars().count() as f64 * DOCUMENT_CAPTION_SIZE * 0.6)
        .reduce(f64::max)
    {
        content_width = content_width.max(caption);
    }
    let width = padding * 2.0 + content_width;

    // Lay out the body first to learn the canvas height.
    let mut body = String::new();
    let mut y = padding;
    if let Some(title) = &document.title {
        body.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" font-weight=\"600\" font-family=\"system-ui, sans-serif\" fill=\"{}\">{}</text>\n",
            number(padding),
            number(y + DOCUMENT_TITLE_SIZE),
            number(DOCUMENT_TITLE_SIZE),
            options.dark,
            escape_xml(title)
        ));
        y += title_step;
    }
    for item in &document.items {
        let total = item.bars.total_width() as f64;
        push_dark_rects(
            &mut body,
            &item.bars,
            padding,
            y,
            options.bar_height,
            options,
        );
        y += options.bar_height * item.bars.rows.max(1) as f64;
        if let Some(caption) = &item.caption {
            body.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" font-family=\"ui-monospace, SFMono-Regular, Menlo, monospace\" fill=\"{}\">{}</text>\n",
                number(padding + total / 2.0),
                number(y + DOCUMENT_CAPTION_SIZE),
                number(DOCUMENT_CAPTION_SIZE),
                options.dark,
                escape_xml(caption)
            ));
            y += caption_step;
        }
        y += item_gap;
    }
    let height = y + padding;

    let mut out = String::new();
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width_text} {height_text}\" width=\"{px_width}\" height=\"{px_height}\" shape-rendering=\"crispEdges\" role=\"img\" aria-label=\"bar code label sheet\">\n",
        width_text = number(width),
        height_text = number(height),
        px_width = number(width * options.module_size),
        px_height = number(height * options.module_size),
    ));
    out.push_str(&format!(
        "<rect width=\"{}\" height=\"{}\" fill=\"{}\"/>\n",
        number(width),
        number(height),
        options.light
    ));
    out.push_str(&body);
    out.push_str("</svg>\n");
    Ok(out)
}

/// Convenience method: renders `bars` with [`SvgOptions::default`].
///
/// # Errors
///
/// Returns a [`LossReport`] under the same conditions as [`to_svg`].
pub fn to_default_svg(bars: &Bars) -> Result<String, LossReport> {
    to_svg(bars, &SvgOptions::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::{QuietZone, Symbology};
    use crate::code128::Code128;
    use crate::code39::Code39;
    use crate::ean::{Ean13, UpcA};
    use crate::projection::ToBars;

    fn example_symbol(symbology: Symbology) -> Bars {
        match symbology {
            Symbology::Code128 => Code128::encode("EIKOBAR 128").unwrap().to_bars().unwrap(),
            Symbology::Ean13 => Ean13::encode("5901234123457").unwrap().to_bars().unwrap(),
            Symbology::UpcA => UpcA::encode("036000291452").unwrap().to_bars().unwrap(),
            Symbology::Code39 => Code39::encode("EIKOBAR").unwrap().to_bars().unwrap(),
            Symbology::Pdf417 => crate::Pdf417::encode("EIKOBAR PDF417")
                .unwrap()
                .to_bars()
                .unwrap(),
        }
    }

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
    fn renders_a_deterministic_svg_from_the_model() {
        let bars = sample_bars();
        let svg = to_svg(&bars, &SvgOptions::default()).unwrap();
        let expected = "\
<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 40\" width=\"48\" height=\"80\" shape-rendering=\"crispEdges\" role=\"img\" aria-label=\"Code 39 bar code\">
<rect width=\"24\" height=\"40\" fill=\"#ffffff\"/>
<rect x=\"10\" y=\"0\" width=\"2\" height=\"40\" fill=\"#000000\"/>
<rect x=\"13\" y=\"0\" width=\"1\" height=\"40\" fill=\"#000000\"/>
</svg>
";
        assert_eq!(svg, expected);
        assert_eq!(to_svg(&bars, &SvgOptions::default()).unwrap(), svg);
    }

    #[test]
    fn options_control_scale_height_and_colours() {
        let bars = sample_bars();
        let options = SvgOptions {
            module_size: 1.5,
            bar_height: 25.0,
            dark: "#4340c8".to_string(),
            light: "#fbfbfd".to_string(),
        };
        let svg = to_svg(&bars, &options).unwrap();
        assert!(svg.contains("viewBox=\"0 0 24 25\""), "{svg}");
        assert!(svg.contains("width=\"36\" height=\"37.5\""), "{svg}");
        assert!(svg.contains("fill=\"#4340c8\""), "{svg}");
        assert!(svg.contains("fill=\"#fbfbfd\""), "{svg}");
        assert!(svg.contains("aria-label=\"Code 39 bar code\""), "{svg}");
    }

    #[test]
    fn svg_starts_with_the_svg_root_and_ends_with_the_close() {
        for symbology in Symbology::ALL {
            let bars = example_symbol(symbology);
            assert_eq!(bars.symbology, symbology);
            let svg = to_default_svg(&bars).unwrap();
            assert!(
                svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
                "{svg}"
            );
            assert!(svg.ends_with("</svg>\n"), "{svg}");
            assert!(svg.contains(&format!("aria-label=\"{} bar code\"", symbology.title())));
        }
    }

    #[test]
    fn rejects_invalid_options() {
        let bars = sample_bars();
        let bad_size = SvgOptions {
            module_size: 0.0,
            ..SvgOptions::default()
        };
        assert_eq!(
            to_svg(&bars, &bad_size).unwrap_err().code(),
            Some("invalid-option")
        );
        let nan_size = SvgOptions {
            module_size: f64::NAN,
            ..SvgOptions::default()
        };
        assert_eq!(
            to_svg(&bars, &nan_size).unwrap_err().code(),
            Some("invalid-option")
        );
        let bad_height = SvgOptions {
            bar_height: -1.0,
            ..SvgOptions::default()
        };
        assert_eq!(
            to_svg(&bars, &bad_height).unwrap_err().code(),
            Some("invalid-option")
        );
        let infinite_height = SvgOptions {
            bar_height: f64::INFINITY,
            ..SvgOptions::default()
        };
        assert_eq!(
            to_svg(&bars, &infinite_height).unwrap_err().code(),
            Some("invalid-option")
        );
        let bad_dark = SvgOptions {
            dark: "black".to_string(),
            ..SvgOptions::default()
        };
        assert_eq!(
            to_svg(&bars, &bad_dark).unwrap_err().code(),
            Some("invalid-colour")
        );
        let bad_light = SvgOptions {
            light: "#12345".to_string(),
            ..SvgOptions::default()
        };
        assert_eq!(
            to_svg(&bars, &bad_light).unwrap_err().code(),
            Some("invalid-colour")
        );
        let short_hex = SvgOptions {
            dark: "#fff".to_string(),
            light: "#abc".to_string(),
            ..SvgOptions::default()
        };
        assert!(to_svg(&bars, &short_hex).is_ok());
        assert!(is_hex_colour("#A0b9C8"));
        assert!(!is_hex_colour("000000"));
        assert!(!is_hex_colour("#00zz00"));
    }

    #[test]
    fn document_renders_title_symbols_and_escaped_captions() {
        let mut document = BarDocument::new("Labels");
        document.push_with_caption(sample_bars(), "(A&B<C>)");
        document.push(sample_bars());
        let svg = document_to_svg(&document, &SvgOptions::default()).unwrap();
        assert!(
            svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
            "{svg}"
        );
        assert!(svg.contains("viewBox=\"0 0 84 174\""), "{svg}");
        assert!(svg.contains(">Labels</text>"), "{svg}");
        assert!(svg.contains(">(A&amp;B&lt;C&gt;)</text>"), "{svg}");
        assert!(svg.contains("x=\"24\" y=\"88\""), "{svg}");
        assert!(svg.ends_with("</svg>\n"), "{svg}");
        assert_eq!(
            document_to_svg(&document, &SvgOptions::default()).unwrap(),
            svg
        );

        let mut escaped = BarDocument::new("A & B \"quoted\" <title>");
        escaped.push(sample_bars());
        let svg = document_to_svg(&escaped, &SvgOptions::default()).unwrap();
        assert!(
            svg.contains(">A &amp; B &quot;quoted&quot; &lt;title&gt;</text>"),
            "{svg}"
        );

        let empty = BarDocument::untitled();
        let svg = document_to_svg(&empty, &SvgOptions::default()).unwrap();
        assert!(svg.contains("viewBox=\"0 0 84 24\""), "{svg}");
        assert!(!svg.contains("<text"), "{svg}");
    }

    #[test]
    fn plain_symbol_has_no_quiet_zone_rects() {
        // A symbol with a zero quiet zone cannot come from Bars::new for
        // Code 39; build a literal to prove the renderer applies the
        // metadata as given.
        let bars = Bars {
            symbology: Symbology::Code39,
            data: "A".to_string(),
            modules: vec![true, false, true],
            rows: 1,
            quiet_zone: QuietZone::new(0, 0),
            checksum: None,
        };
        let svg = to_svg(&bars, &SvgOptions::default()).unwrap();
        assert!(svg.contains("viewBox=\"0 0 3 40\""), "{svg}");
        assert!(svg.contains("x=\"0\" y=\"0\" width=\"1\""), "{svg}");
        assert!(svg.contains("x=\"2\" y=\"0\" width=\"1\""), "{svg}");
        assert_eq!(number(12.0), "12");
        assert_eq!(number(12.5), "12.5");
        assert_eq!(number(0.25), "0.25");
    }
}
