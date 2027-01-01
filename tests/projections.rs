//! Projection tests: every symbology round-trips through the Eikobar Bar
//! Symbol Model, invalid symbols answer with a loud [`LossReport`], and the
//! SVG projection is deterministic.

use eikobar::{
    document_to_svg, to_svg, BarDocument, Bars, Checksum, ChecksumAlgorithm, Code128, Code39,
    Ean13, Element, FromBars, LossReport, QuietZone, SvgOptions, Symbology, ToBars, UpcA,
};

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
fn every_symbology_round_trips_through_the_super_model() {
    let mut bars_list = Vec::new();

    let c128 = Code128::encode("EIKOBAR-128").unwrap();
    bars_list.push((c128.to_bars().unwrap(), Symbology::Code128));

    let ean = Ean13::encode("5901234123457").unwrap();
    bars_list.push((ean.to_bars().unwrap(), Symbology::Ean13));

    let upc = UpcA::encode("036000291452").unwrap();
    bars_list.push((upc.to_bars().unwrap(), Symbology::UpcA));

    let c39 = Code39::encode("EIKOBAR-39").unwrap();
    bars_list.push((c39.to_bars().unwrap(), Symbology::Code39));

    for (bars, expected) in &bars_list {
        assert_eq!(bars.symbology, *expected);
        assert_eq!(bars.quiet_zone, expected.quiet_zone());
        assert_eq!(
            bars.checksum.map(|check| check.algorithm),
            expected.checksum_algorithm()
        );
        assert_eq!(
            bars.elements().iter().map(|e| e.modules).sum::<usize>(),
            bars.width()
        );
        assert_eq!(
            bars.element_count(),
            bars.elements().len(),
            "{}",
            expected.name()
        );
        assert_eq!(bars.to_module_string().len(), bars.width());
        assert_eq!(bars.to_ascii().len(), bars.width());
        assert_eq!(
            bars.total_width(),
            usize::from(bars.quiet_zone.left) + bars.width() + usize::from(bars.quiet_zone.right)
        );
        assert!(!bars.elements().is_empty());
    }

    assert_eq!(Code128::from_bars(&bars_list[0].0).unwrap(), c128);
    assert_eq!(Ean13::from_bars(&bars_list[1].0).unwrap(), ean);
    assert_eq!(UpcA::from_bars(&bars_list[2].0).unwrap(), upc);
    assert_eq!(Code39::from_bars(&bars_list[3].0).unwrap(), c39);

    // Each payload lands in the right super-model slot.
    assert_eq!(bars_list[0].0.data, "EIKOBAR-128");
    assert_eq!(bars_list[1].0.data, "5901234123457");
    assert_eq!(bars_list[2].0.data, "036000291452");
    assert_eq!(bars_list[3].0.data, "EIKOBAR-39");

    // Checksums are carried with the right algorithm and value.
    assert_eq!(
        bars_list[1].0.checksum,
        Some(Checksum::new(ChecksumAlgorithm::Modulo10, 7))
    );
    assert_eq!(
        bars_list[2].0.checksum,
        Some(Checksum::new(ChecksumAlgorithm::Modulo10, 2))
    );
    assert_eq!(bars_list[3].0.checksum, None);
    assert_eq!(
        bars_list[0].0.checksum.unwrap().algorithm,
        ChecksumAlgorithm::Modulo103
    );
}

#[test]
fn encoding_is_deterministic() {
    for payload in ["HELLO", "123456", "ABC1234", "ab\0ab"] {
        let first = Code128::encode(payload).unwrap();
        let second = Code128::encode(payload).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.modules(), second.modules());
        assert_eq!(
            first.to_module_string(),
            second
                .modules()
                .iter()
                .map(|&d| if d { '1' } else { '0' })
                .collect::<String>()
        );
    }
    assert_eq!(
        Ean13::encode("590123412345").unwrap().to_module_string(),
        Ean13::encode("590123412345").unwrap().to_module_string()
    );
    assert_eq!(
        UpcA::encode("03600029145").unwrap().to_module_string(),
        UpcA::encode("03600029145").unwrap().to_module_string()
    );
    assert_eq!(
        Code39::encode("EIKOBAR").unwrap().modules(),
        Code39::encode("EIKOBAR").unwrap().modules()
    );
}

#[test]
fn larger_quiet_zones_are_faithful_but_below_minimum_is_loud() {
    let bars = Ean13::encode("5901234123457").unwrap().to_bars().unwrap();

    let mut wider = bars.clone();
    wider.quiet_zone = QuietZone::new(20, 15);
    assert_eq!(
        Ean13::from_bars(&wider).unwrap().as_string(),
        "5901234123457"
    );

    let mut narrow_left = bars.clone();
    narrow_left.quiet_zone = QuietZone::new(10, 8);
    assert_eq!(
        Ean13::from_bars(&narrow_left).unwrap_err().code(),
        Some("quiet-zone")
    );

    let mut narrow_right = bars.clone();
    narrow_right.quiet_zone = QuietZone::new(11, 6);
    assert_eq!(
        Ean13::from_bars(&narrow_right).unwrap_err().code(),
        Some("quiet-zone")
    );

    // The super-model constructor applies the same minimum.
    let rejected = Bars::new(
        Symbology::UpcA,
        "036000291452",
        bars.modules.clone(),
        QuietZone::new(8, 9),
        Some(Checksum::new(ChecksumAlgorithm::Modulo10, 2)),
    )
    .unwrap_err();
    assert_eq!(rejected.code(), Some("quiet-zone"));
}

#[test]
fn from_bars_rejects_a_symbol_of_another_symbology() {
    let ean = Ean13::encode("5901234123457").unwrap().to_bars().unwrap();
    let upc = UpcA::encode("036000291452").unwrap().to_bars().unwrap();
    let code128 = Code128::encode("1234").unwrap().to_bars().unwrap();
    let code39 = Code39::encode("EIKOBAR").unwrap().to_bars().unwrap();

    assert_eq!(
        Code39::from_bars(&ean).unwrap_err().code(),
        Some("symbology")
    );
    assert_eq!(
        Code128::from_bars(&upc).unwrap_err().code(),
        Some("symbology")
    );
    assert_eq!(
        Ean13::from_bars(&code128).unwrap_err().code(),
        Some("symbology")
    );
    assert_eq!(
        UpcA::from_bars(&code39).unwrap_err().code(),
        Some("symbology")
    );
}

#[test]
fn loss_reports_are_displayable_errors() {
    let report: LossReport = Ean13::encode("5901234123458").unwrap_err();
    assert!(!report.is_faithful());
    let entry = report.first().unwrap();
    assert_eq!(entry.code, "checksum");
    assert!(entry.detail.contains('7'), "{}", entry.detail);
    let message = report.to_string();
    assert!(message.starts_with("checksum: "), "{message}");
    let as_error: &dyn std::error::Error = &report;
    assert!(!as_error.to_string().is_empty());

    let mut merged = LossReport::faithful();
    merged.push("one", "first loss");
    merged.merge(report);
    assert_eq!(merged.entries().len(), 2);
    assert_eq!(merged.code(), Some("one"));
}

#[test]
fn bars_construction_and_element_structure() {
    let bars = sample_bars();
    assert_eq!(bars.width(), 4);
    assert_eq!(bars.total_width(), 24);
    assert_eq!(bars.module(0), Some(true));
    assert_eq!(bars.module(4), None);
    assert!(bars.is_dark(1));
    assert!(!bars.is_dark(2));
    assert!(!bars.is_dark(1000));
    assert_eq!(bars.to_module_string(), "1101");
    assert_eq!(bars.to_ascii(), "##.#");
    assert_eq!(
        bars.elements(),
        vec![
            Element {
                dark: true,
                modules: 2
            },
            Element {
                dark: false,
                modules: 1
            },
            Element {
                dark: true,
                modules: 1
            },
        ]
    );
    assert_eq!(bars.element_count(), 3);

    assert_eq!(
        Bars::new(
            Symbology::Code39,
            "A",
            Vec::new(),
            QuietZone::symmetric(10),
            None
        )
        .unwrap_err()
        .code(),
        Some("empty-modules")
    );
    assert_eq!(
        Bars::new(
            Symbology::Code39,
            "A",
            vec![true],
            QuietZone::symmetric(10),
            Some(Checksum::new(ChecksumAlgorithm::Modulo10, 0))
        )
        .unwrap_err()
        .code(),
        Some("checksum-algorithm")
    );
}

#[test]
fn svg_projection_renders_real_symbols_deterministically() {
    let ean = Ean13::encode("5901234123457").unwrap().to_bars().unwrap();
    let options = SvgOptions::default();
    let svg = to_svg(&ean, &options).unwrap();
    assert_eq!(svg, to_svg(&ean, &options).unwrap());
    // 95 modules + 11 left + 7 right = 113 modules; 2 units per module.
    assert!(svg.contains("viewBox=\"0 0 113 40\""), "{svg}");
    assert!(svg.contains("width=\"226\" height=\"80\""), "{svg}");
    assert!(svg.contains("aria-label=\"EAN-13 bar code\""), "{svg}");
    let dark_elements = ean.elements().iter().filter(|e| e.dark).count();
    assert_eq!(svg.matches("<rect x=").count(), dark_elements);
    // The first dark bar starts after the 11-module left quiet zone, times
    // nothing (viewBox is module units).
    assert!(svg.contains("<rect x=\"11\" y=\"0\""), "{svg}");
    // Output ends with one newline.
    assert!(svg.ends_with("</svg>\n"));
    assert!(!svg.ends_with("</svg>\n\n"));

    // Every symbology renders and has deterministic bytes.
    let symbols = [
        Code128::encode("EIKOBAR 128").unwrap().to_bars().unwrap(),
        Ean13::encode("4003994155486").unwrap().to_bars().unwrap(),
        UpcA::encode("036000291452").unwrap().to_bars().unwrap(),
        Code39::encode("EIKOBAR").unwrap().to_bars().unwrap(),
    ];
    for bars in &symbols {
        let first = to_svg(bars, &options).unwrap();
        let second = to_svg(bars, &options).unwrap();
        assert_eq!(first, second);
        assert!(first.contains(&format!(
            "aria-label=\"{} bar code\"",
            bars.symbology.title()
        )));
        assert!(first.contains(&format!("viewBox=\"0 0 {} 40\"", bars.total_width())));
    }
}

#[test]
fn document_projection_renders_a_label_sheet() {
    let mut document = BarDocument::new("Eikobar label sheet");
    document.push_with_caption(
        Ean13::encode("5901234123457").unwrap().to_bars().unwrap(),
        "(5901234123457)",
    );
    document.push_with_caption(
        Code128::encode("EIKOBAR-128").unwrap().to_bars().unwrap(),
        "(EIKOBAR-128)",
    );
    document.push_with_caption(
        UpcA::encode("036000291452").unwrap().to_bars().unwrap(),
        "(036000291452)",
    );
    document.push_with_caption(
        Code39::encode("EIKOBAR-39").unwrap().to_bars().unwrap(),
        "(EIKOBAR-39)",
    );
    assert_eq!(document.len(), 4);
    assert_eq!(document.symbols().count(), 4);

    let options = SvgOptions {
        module_size: 2.0,
        bar_height: 30.0,
        dark: "#000000".to_string(),
        light: "#ffffff".to_string(),
    };
    let svg = document_to_svg(&document, &options).unwrap();
    assert!(
        svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
        "{svg}"
    );
    assert!(svg.contains(">Eikobar label sheet</text>"), "{svg}");
    for caption in [
        "(5901234123457)",
        "(EIKOBAR-128)",
        "(036000291452)",
        "(EIKOBAR-39)",
    ] {
        assert!(svg.contains(caption), "{caption} missing:\n{svg}");
    }
    assert_eq!(document_to_svg(&document, &options).unwrap(), svg);
}
