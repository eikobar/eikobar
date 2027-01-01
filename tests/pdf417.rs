//! PDF417 integration tests: text, byte, numeric and automatic compaction
//! round trips, every error correction level, configurable dimensions and
//! limits, invalid inputs, the super-model projection and the stacked SVG
//! and Eikogram drawing projections.

use eikobar::{
    document_to_svg, to_svg, BarDocument, Bars, Checksum, Compaction, FromBars, LossReport, Pdf417,
    Pdf417Options, QuietZone, SvgOptions, Symbology, ToBars,
};

fn reference_symbol() -> Pdf417 {
    Pdf417::encode_with(
        "HELLO",
        &Pdf417Options {
            ec_level: Some(0),
            columns: Some(2),
            rows: Some(4),
            compaction: Compaction::Text,
        },
    )
    .unwrap()
}

#[test]
fn text_byte_numeric_and_auto_round_trip() {
    let text_payloads = [
        "HELLO",
        "A",
        "Hello, World!",
        "Test 123!@#",
        "\t\n\r ~",
        "0123456789012",
        "The quick brown fox jumps over the lazy dog 0123456789",
        "\x20",
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "abcdefghijklmnopqrstuvwxyz",
        "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
    ];
    for payload in text_payloads {
        let options = Pdf417Options::default()
            .with_compaction(Compaction::Text)
            .with_ec_level(0);
        let symbol = Pdf417::encode_with(payload, &options).unwrap();
        assert_eq!(symbol.data(), payload);
        let bars = symbol.to_bars().unwrap();
        assert_eq!(bars.symbology, Symbology::Pdf417);
        assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol, "{payload:?}");
    }

    let byte_payloads = [
        "a",
        "abcd",
        "abcdef",
        "abcdefg",
        "Hello, 世界 🌍",
        "\u{0000}\u{0001}\u{007f}\u{00e9}",
        "ééééééééééé",
    ];
    for payload in byte_payloads {
        let options = Pdf417Options::default()
            .with_compaction(Compaction::Byte)
            .with_ec_level(1);
        let symbol = Pdf417::encode_with(payload, &options).unwrap();
        assert_eq!(symbol.data(), payload);
        let bars = symbol.to_bars().unwrap();
        assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol, "{payload:?}");
    }

    let numeric_payloads = [
        "0".to_string(),
        "1234".to_string(),
        "1234567890123456".to_string(),
        "9".repeat(44),
        "9".repeat(45),
        "1234567890".repeat(5),
        "0".repeat(44) + &"1".repeat(44),
    ];
    for payload in &numeric_payloads {
        let options = Pdf417Options::default()
            .with_compaction(Compaction::Numeric)
            .with_ec_level(0);
        let symbol = Pdf417::encode_with(payload, &options).unwrap();
        assert_eq!(symbol.data(), payload.as_str());
        let bars = symbol.to_bars().unwrap();
        assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol, "{payload:?}");
    }

    let auto_payloads = [
        "HELLO",
        "Hello, World!",
        "1234",
        "1234567890123456",
        "1234567890123A1;;;;",
        "A1234567890123B",
        "PDF417 EIKOBAR 123456789012345678901234567890",
        "abc 12345678901234567890 xyz",
        "A\0B",
        "Hello\0World",
        "日本語 1234567890123456 ok",
        "a\0\0\0\0\0\0b",
    ];
    for payload in auto_payloads {
        for ec_level in [0u8, 2, 5] {
            let options = Pdf417Options::default()
                .with_compaction(Compaction::Auto)
                .with_ec_level(ec_level);
            let symbol = Pdf417::encode_with(payload, &options).unwrap();
            assert_eq!(symbol.data(), payload);
            assert_eq!(symbol.ec_level(), ec_level);
            let bars = symbol.to_bars().unwrap();
            assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol, "{payload:?}");
        }
    }
}

#[test]
fn every_error_correction_level_round_trips() {
    for level in 0..=8u8 {
        let options = Pdf417Options::default().with_ec_level(level);
        let symbol = Pdf417::encode_with("EIKOBAR PDF417 12345678901234567890", &options).unwrap();
        assert_eq!(symbol.ec_level(), level);
        assert_eq!(symbol.ec_codeword_count(), 1usize << (level + 1));
        assert_eq!(symbol.ec_codewords().len(), 1usize << (level + 1));
        let total = symbol.codewords().len();
        let data_region = total - symbol.ec_codewords().len();
        assert_eq!(symbol.data_codewords().len(), data_region);
        assert_eq!(usize::from(symbol.data_codewords()[0]), data_region);
        assert!(data_region > symbol.source_codewords().len());
        assert!(symbol
            .data_codewords()
            .iter()
            .all(|&codeword| codeword < 929));
        assert!(symbol.ec_codewords().iter().all(|&codeword| codeword < 929));
        let bars = symbol.to_bars().unwrap();
        assert_eq!(
            bars.checksum,
            Some(Checksum::new(
                eikobar::ChecksumAlgorithm::ReedSolomon,
                u16::from(level)
            ))
        );
        assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol);
    }
}

#[test]
fn configurable_dimensions_and_odd_sizes_round_trip() {
    // One column, rows only.
    let one_column = Pdf417::encode_with(
        "A",
        &Pdf417Options::default()
            .with_compaction(Compaction::Text)
            .with_ec_level(0)
            .with_columns(1)
            .with_rows(5),
    )
    .unwrap();
    assert_eq!(one_column.columns(), 1);
    assert_eq!(one_column.rows(), 5);
    assert_eq!(one_column.row_width(), 86);
    assert_eq!(one_column.matrix().len(), 5);
    assert_eq!(
        Pdf417::from_bars(&one_column.to_bars().unwrap()).unwrap(),
        one_column
    );

    // Maximum columns, minimum rows.
    let wide = Pdf417::encode_with(
        "HELLO",
        &Pdf417Options::default()
            .with_ec_level(0)
            .with_columns(30)
            .with_rows(3),
    )
    .unwrap();
    assert_eq!(wide.columns(), 30);
    assert_eq!(wide.rows(), 3);
    assert_eq!(wide.row_width(), 579);
    assert_eq!(wide.codewords().len(), 90);
    assert!(wide
        .data_codewords()
        .iter()
        .rev()
        .take(80)
        .all(|&c| c == 900));
    assert_eq!(Pdf417::from_bars(&wide.to_bars().unwrap()).unwrap(), wide);

    // Columns only: rows are chosen (at least three).
    let columns_only = Pdf417::encode_with(
        "A",
        &Pdf417Options::default().with_ec_level(0).with_columns(5),
    )
    .unwrap();
    assert_eq!(columns_only.columns(), 5);
    assert_eq!(columns_only.rows(), 3);
    assert_eq!(
        Pdf417::from_bars(&columns_only.to_bars().unwrap()).unwrap(),
        columns_only
    );

    // Rows only: columns are chosen.
    let rows_only = Pdf417::encode_with(
        "A",
        &Pdf417Options::default()
            .with_compaction(Compaction::Text)
            .with_ec_level(0)
            .with_rows(4),
    )
    .unwrap();
    assert_eq!(rows_only.rows(), 4);
    assert_eq!(rows_only.columns(), 1);
    assert_eq!(
        Pdf417::from_bars(&rows_only.to_bars().unwrap()).unwrap(),
        rows_only
    );

    // Odd column and row combinations across the range.
    for columns in [1u8, 2, 3, 7, 13, 29, 30] {
        for rows in [3u8, 4, 7, 17, 90] {
            let capacity = usize::from(columns) * usize::from(rows);
            // "EIKOBAR" takes 4 source codewords, the descriptor 1 and two
            // error correction codewords at level 0.
            if !(7..=928).contains(&capacity) {
                continue;
            }
            let options = Pdf417Options::default()
                .with_ec_level(0)
                .with_columns(columns)
                .with_rows(rows);
            let symbol = Pdf417::encode_with("EIKOBAR", &options).unwrap();
            assert_eq!(symbol.columns(), columns);
            assert_eq!(symbol.rows(), rows);
            assert_eq!(symbol.codewords().len(), capacity);
            assert_eq!(
                Pdf417::from_bars(&symbol.to_bars().unwrap()).unwrap(),
                symbol
            );
        }
    }

    // Automatic dimensions are deterministic.
    for payload in ["A", "HELLO", "Hello, World!", &"9".repeat(100)] {
        let first = Pdf417::encode(payload).unwrap();
        let second = Pdf417::encode(payload).unwrap();
        assert_eq!(first, second);
        assert!(first.rows() >= 3);
        assert!(first.columns() >= 1 && first.columns() <= 30);
        assert_eq!(
            usize::from(first.columns()) * usize::from(first.rows()),
            first.codewords().len()
        );
        assert!(first.codewords().len() <= 928);
        assert_eq!(Pdf417::from_bars(&first.to_bars().unwrap()).unwrap(), first);
    }
}

#[test]
fn invalid_inputs_and_limits_are_reported() {
    assert_eq!(Pdf417::encode("").unwrap_err().code(), Some("empty-data"));
    assert_eq!(
        Pdf417::encode_with(
            "12A",
            &Pdf417Options::default().with_compaction(Compaction::Numeric)
        )
        .unwrap_err()
        .code(),
        Some("invalid-character")
    );
    assert_eq!(
        Pdf417::encode_with(
            "",
            &Pdf417Options::default().with_compaction(Compaction::Text)
        )
        .unwrap_err()
        .code(),
        Some("empty-data")
    );
    for options in [
        Pdf417Options::default().with_ec_level(9),
        Pdf417Options::default().with_columns(0),
        Pdf417Options::default().with_columns(31),
        Pdf417Options::default().with_rows(2),
        Pdf417Options::default().with_rows(91),
    ] {
        let report = Pdf417::encode_with("A", &options).unwrap_err();
        assert_eq!(report.code(), Some("invalid-option"));
        assert!(!report.to_string().is_empty());
    }

    // Wrong row/column counts: too small for the codewords, or more than
    // 928 codewords.
    assert_eq!(
        Pdf417::encode_with(
            "HELLO",
            &Pdf417Options::default()
                .with_ec_level(0)
                .with_columns(1)
                .with_rows(3)
        )
        .unwrap_err()
        .code(),
        Some("invalid-dimensions")
    );
    assert_eq!(
        Pdf417::encode_with(
            "HELLO",
            &Pdf417Options::default()
                .with_ec_level(0)
                .with_columns(30)
                .with_rows(32)
        )
        .unwrap_err()
        .code(),
        Some("invalid-dimensions")
    );
    assert!(Pdf417::encode_with(
        "HELLO",
        &Pdf417Options::default()
            .with_ec_level(0)
            .with_rows(3)
            .with_columns(30)
    )
    .is_ok());
    assert_eq!(
        Pdf417::encode_with(
            &"A".repeat(1000),
            &Pdf417Options::default()
                .with_compaction(Compaction::Byte)
                .with_ec_level(0)
                .with_rows(3)
        )
        .unwrap_err()
        .code(),
        Some("invalid-dimensions")
    );

    // Too long for any PDF417 symbol.
    assert_eq!(
        Pdf417::encode_with(
            &"A".repeat(1200),
            &Pdf417Options::default()
                .with_compaction(Compaction::Byte)
                .with_ec_level(0)
        )
        .unwrap_err()
        .code(),
        Some("invalid-length")
    );
    assert_eq!(
        Pdf417::encode_with(
            &"9".repeat(2711),
            &Pdf417Options::default().with_ec_level(0)
        )
        .unwrap_err()
        .code(),
        Some("invalid-length")
    );
    // The maximum numeric payload fits at level 0 (928 codewords) and has
    // no Annex E recommendation without an explicit level.
    let max_numeric = "9".repeat(2710);
    assert_eq!(
        Pdf417::encode(&max_numeric).unwrap_err().code(),
        Some("invalid-length")
    );
    let symbol =
        Pdf417::encode_with(&max_numeric, &Pdf417Options::default().with_ec_level(0)).unwrap();
    assert_eq!(symbol.codewords().len(), 928);
    assert_eq!(
        Pdf417::from_bars(&symbol.to_bars().unwrap()).unwrap(),
        symbol
    );
}

#[test]
fn corrupted_symbols_are_rejected() {
    let symbol = reference_symbol();
    let bars = symbol.to_bars().unwrap();
    assert_eq!(bars.rows, 4);
    assert_eq!(bars.width(), 103);
    assert_eq!(bars.total_width(), 107);
    assert_eq!(bars.quiet_zone, QuietZone::symmetric(2));

    let mut foreign = bars.clone();
    foreign.symbology = Symbology::Code128;
    assert_eq!(
        Pdf417::from_bars(&foreign).unwrap_err().code(),
        Some("symbology")
    );

    let mut narrow = bars.clone();
    narrow.quiet_zone = QuietZone::symmetric(1);
    assert_eq!(
        Pdf417::from_bars(&narrow).unwrap_err().code(),
        Some("quiet-zone")
    );

    let mut wrong_check = bars.clone();
    wrong_check.checksum = Some(Checksum::new(eikobar::ChecksumAlgorithm::Modulo10, 0));
    assert_eq!(
        Pdf417::from_bars(&wrong_check).unwrap_err().code(),
        Some("checksum-algorithm")
    );

    let mut wrong_level = bars.clone();
    wrong_level.checksum = Some(Checksum::new(eikobar::ChecksumAlgorithm::ReedSolomon, 1));
    assert_eq!(
        Pdf417::from_bars(&wrong_level).unwrap_err().code(),
        Some("checksum")
    );

    let mut two_rows = bars.clone();
    two_rows.rows = 2;
    assert_eq!(
        Pdf417::from_bars(&two_rows).unwrap_err().code(),
        Some("invalid-rows")
    );

    let mut not_divisible = bars.clone();
    not_divisible.modules.pop();
    assert_eq!(
        Pdf417::from_bars(&not_divisible).unwrap_err().code(),
        Some("invalid-rows")
    );

    let mut bad_width = bars.clone();
    bad_width.modules.truncate(4 * 102);
    assert_eq!(
        Pdf417::from_bars(&bad_width).unwrap_err().code(),
        Some("invalid-length")
    );

    let mut bad_start = bars.clone();
    bad_start.modules[0] = !bad_start.modules[0];
    assert_eq!(
        Pdf417::from_bars(&bad_start).unwrap_err().code(),
        Some("start-symbol")
    );

    let mut bad_stop = bars.clone();
    let last = bad_stop.modules.len() - 1;
    bad_stop.modules[last] = !bad_stop.modules[last];
    assert_eq!(
        Pdf417::from_bars(&bad_stop).unwrap_err().code(),
        Some("stop-symbol")
    );

    // Corrupt the first data codeword of row 0 to an all-light pattern.
    let mut bad_codeword = bars.clone();
    for module in &mut bad_codeword.modules[2 * 17..3 * 17] {
        *module = false;
    }
    assert_eq!(
        Pdf417::from_bars(&bad_codeword).unwrap_err().code(),
        Some("invalid-codeword")
    );

    // Corrupt the row 1 left indicator to a valid but wrong cluster 3
    // codeword (value 1 while row 1 expects value 0).
    let mut bad_indicator = bars.clone();
    let wrong = eikobar::pdf417::codeword_modules(3, 1).unwrap();
    bad_indicator.modules[103 + 17..103 + 34].copy_from_slice(&wrong);
    assert_eq!(
        Pdf417::from_bars(&bad_indicator).unwrap_err().code(),
        Some("row-indicator")
    );

    // Corrupt an error correction codeword to another valid cluster 0
    // pattern: the Reed-Solomon check fails.
    let mut bad_ec = bars.clone();
    let replacement = eikobar::pdf417::codeword_modules(0, 0).unwrap();
    bad_ec.modules[3 * 103 + 17 * 3..3 * 103 + 17 * 4].copy_from_slice(&replacement);
    assert_eq!(
        Pdf417::from_bars(&bad_ec).unwrap_err().code(),
        Some("checksum")
    );

    // A module buffer whose row width fits no column count (119 is not
    // 17·columns + 69 for any integer columns).
    let mut bad_rows = bars.clone();
    bad_rows.rows = 3;
    bad_rows.modules.truncate(3 * 119);
    assert_eq!(
        Pdf417::from_bars(&bad_rows).unwrap_err().code(),
        Some("invalid-length")
    );
}

#[test]
fn svg_projection_renders_stacked_rows() {
    let symbol = reference_symbol();
    let bars = symbol.to_bars().unwrap();
    let options = SvgOptions::default();
    let svg = to_svg(&bars, &options).unwrap();
    assert_eq!(svg, to_svg(&bars, &options).unwrap());
    assert!(
        svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
        "{svg}"
    );
    assert!(svg.ends_with("</svg>\n"), "{svg}");
    // Row width 103 + 2 quiet modules each side = 107; 4 rows at the default
    // bar height of 40 modules = 160 modules high, scaled by module_size 2.
    assert!(svg.contains("viewBox=\"0 0 107 160\""), "{svg}");
    assert!(svg.contains("width=\"214\" height=\"320\""), "{svg}");
    assert!(svg.contains("aria-label=\"PDF417 bar code\""), "{svg}");
    assert!(
        svg.contains("<rect width=\"107\" height=\"160\" fill=\"#ffffff\"/>"),
        "{svg}"
    );

    let dark_runs: usize = (0..4)
        .map(|row| {
            bars.row_elements(row)
                .iter()
                .filter(|element| element.dark)
                .count()
        })
        .sum();
    assert_eq!(svg.matches("<rect x=").count(), dark_runs);
    for (row, y) in [(0, "0"), (1, "40"), (2, "80"), (3, "120")] {
        let first_dark = bars
            .row_elements(row)
            .into_iter()
            .scan(2usize, |x, element| {
                let start = *x;
                *x += element.modules;
                Some((start, element))
            })
            .find(|(_, element)| element.dark)
            .unwrap();
        assert_eq!(first_dark.0, 2, "row {row} left quiet zone");
        assert!(
            svg.contains(&format!(
                "<rect x=\"2\" y=\"{y}\" width=\"{}\" height=\"40\" fill=\"#000000\"/>",
                first_dark.1.modules
            )),
            "row {row} band missing:\n{svg}"
        );
    }

    // The same symbol renders deterministically as a label sheet item.
    let mut document = BarDocument::new("PDF417 label");
    document.push_with_caption(bars.clone(), "(HELLO)");
    let sheet = document_to_svg(&document, &options).unwrap();
    assert_eq!(sheet, document_to_svg(&document, &options).unwrap());
    assert!(sheet.contains("viewBox=\"0 0 131 240\""), "{sheet}");
    assert!(sheet.contains(">PDF417 label</text>"), "{sheet}");
    assert!(sheet.contains(">(HELLO)</text>"), "{sheet}");
    assert!(sheet.ends_with("</svg>\n"), "{sheet}");
}

#[cfg(feature = "eikogram")]
#[test]
fn drawing_projection_renders_stacked_rows() {
    use eikobar::eikogram::{to_drawing, DrawingOptions};
    use eikogram::{DrawBody, Item, ShapeDraw, ShapeKind};

    fn shape_rects(drawing: &eikogram::Drawing) -> Vec<(f64, f64, f64, f64)> {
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

    let symbol = reference_symbol();
    let bars = symbol.to_bars().unwrap();
    let drawing = to_drawing(&bars, &DrawingOptions::default()).unwrap();
    assert_eq!(drawing.canvas.width, 107.0);
    assert_eq!(drawing.canvas.height, 160.0);
    let rects = shape_rects(&drawing);
    assert_eq!(rects[0], (0.0, 0.0, 107.0, 160.0));
    let dark_runs: usize = (0..4)
        .map(|row| {
            bars.row_elements(row)
                .iter()
                .filter(|element| element.dark)
                .count()
        })
        .sum();
    assert_eq!(drawing.items.len(), 1 + dark_runs);
    for row in 0..4 {
        let y = row as f64 * 40.0;
        let first = rects
            .iter()
            .skip(1)
            .find(|rect| rect.1 == y)
            .expect("row band exists");
        assert_eq!(first.0, 2.0);
        assert_eq!(first.3, 40.0);
    }
}

#[test]
fn loss_reports_are_displayable_errors() {
    let report: LossReport =
        Pdf417::encode_with("A", &Pdf417Options::default().with_columns(1).with_rows(3))
            .unwrap_err();
    assert!(!report.is_faithful());
    assert_eq!(report.code(), Some("invalid-dimensions"));
    let as_error: &dyn std::error::Error = &report;
    assert!(!as_error.to_string().is_empty());
    assert!(report.to_string().starts_with("invalid-dimensions: "));
    let _: Bars = reference_symbol().to_bars().unwrap();
}
