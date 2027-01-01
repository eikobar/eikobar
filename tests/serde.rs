//! Serde round-trip tests for the super-model types (`serde` feature).

#![cfg(feature = "serde")]

use eikobar::{
    BarDocument, Bars, Checksum, ChecksumAlgorithm, Code128, Code39, Compaction, Ean13, Element,
    FromBars, LossReport, Pdf417, Pdf417Options, QuietZone, Symbology, ToBars, UpcA,
};

#[test]
fn bars_round_trips_through_json() {
    let bars = Code128::encode("HELLO").unwrap().to_bars().unwrap();
    let json = serde_json::to_string(&bars).unwrap();
    assert!(json.contains("\"symbology\":\"Code128\""), "{json}");
    assert!(json.contains("\"data\":\"HELLO\""), "{json}");
    assert!(json.contains("\"algorithm\":\"Modulo103\""), "{json}");
    let back: Bars = serde_json::from_str(&json).unwrap();
    assert_eq!(back, bars);
    assert_eq!(back.modules.len(), bars.width());
}

#[test]
fn every_symbology_projects_and_round_trips() {
    let ean = Ean13::encode("5901234123457").unwrap().to_bars().unwrap();
    let upc = UpcA::encode("036000291452").unwrap().to_bars().unwrap();
    let code39 = Code39::encode("EIKOBAR").unwrap().to_bars().unwrap();
    for bars in [ean, upc, code39] {
        let json = serde_json::to_string(&bars).unwrap();
        let back: Bars = serde_json::from_str(&json).unwrap();
        assert_eq!(back, bars);
    }
}

#[test]
fn super_model_value_types_round_trip() {
    let symbology: Symbology = serde_json::from_str("\"Ean13\"").unwrap();
    assert_eq!(symbology, Symbology::Ean13);
    let quiet: QuietZone = serde_json::from_str("{\"left\":11,\"right\":7}").unwrap();
    assert_eq!(quiet, QuietZone::new(11, 7));
    let element: Element = serde_json::from_str("{\"dark\":true,\"modules\":3}").unwrap();
    assert_eq!(
        element,
        Element {
            dark: true,
            modules: 3
        }
    );
    let checksum: Checksum =
        serde_json::from_str("{\"algorithm\":\"Modulo10\",\"value\":7}").unwrap();
    assert_eq!(checksum, Checksum::new(ChecksumAlgorithm::Modulo10, 7));
    let loss: LossReport =
        serde_json::from_str("{\"entries\":[{\"code\":\"checksum\",\"detail\":\"bad\"}]}").unwrap();
    assert_eq!(loss.code(), Some("checksum"));
}

#[test]
fn document_round_trips_through_json() {
    let mut document = BarDocument::new("Labels");
    document.push_with_caption(
        Ean13::encode("5901234123457").unwrap().to_bars().unwrap(),
        "(5901234123457)",
    );
    document.push(Code39::encode("EIKOBAR").unwrap().to_bars().unwrap());
    let json = serde_json::to_string(&document).unwrap();
    let back: BarDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(back, document);
    assert_eq!(back.len(), 2);
}

#[test]
fn pdf417_bars_round_trip_with_rows_and_reed_solomon_checksum() {
    let symbol = Pdf417::encode("HELLO").unwrap();
    let bars = symbol.to_bars().unwrap();
    let json = serde_json::to_string(&bars).unwrap();
    assert!(json.contains("\"symbology\":\"Pdf417\""), "{json}");
    assert!(json.contains(&format!("\"rows\":{}", bars.rows)), "{json}");
    assert!(json.contains("\"algorithm\":\"ReedSolomon\""), "{json}");
    let back: Bars = serde_json::from_str(&json).unwrap();
    assert_eq!(back, bars);
    assert_eq!(Pdf417::from_bars(&back).unwrap(), symbol);

    // A Bars JSON document without the `rows` field defaults to one row.
    let legacy = r#"{"symbology":"Code39","data":"A","modules":[true,false],"quiet_zone":{"left":10,"right":10},"checksum":null}"#;
    let legacy_bars: Bars = serde_json::from_str(legacy).unwrap();
    assert_eq!(legacy_bars.rows, 1);
    assert_eq!(legacy_bars.width(), 2);

    // Options and compaction round trip through JSON.
    let options = Pdf417Options::default()
        .with_compaction(Compaction::Numeric)
        .with_ec_level(3)
        .with_columns(4)
        .with_rows(5);
    let back: Pdf417Options =
        serde_json::from_str(&serde_json::to_string(&options).unwrap()).unwrap();
    assert_eq!(back, options);
    let compaction: Compaction = serde_json::from_str("\"Auto\"").unwrap();
    assert_eq!(compaction, Compaction::Auto);
}
