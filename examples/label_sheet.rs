//! Renders a five-symbology label sheet as SVG.
//!
//! ```sh
//! cargo run --example label_sheet > label-sheet.svg
//! ```

use std::process::ExitCode;

use eikobar::{
    document_to_svg, BarDocument, Code128, Code39, Ean13, Pdf417, SvgOptions, ToBars, UpcA,
};

fn main() -> ExitCode {
    let mut document = BarDocument::new("Eikobar label sheet");
    let samples = [
        Code128::encode("HELLO").unwrap().to_bars().unwrap(),
        Ean13::encode("5901234123457").unwrap().to_bars().unwrap(),
        UpcA::encode("036000291452").unwrap().to_bars().unwrap(),
        Code39::encode("EIKOBAR").unwrap().to_bars().unwrap(),
        Pdf417::encode("EIKOBAR PDF417").unwrap().to_bars().unwrap(),
    ];
    for bars in samples {
        let caption = format!("({})", bars.data);
        document.push_with_caption(bars, caption);
    }
    match document_to_svg(&document, &SvgOptions::default()) {
        Ok(svg) => {
            print!("{svg}");
            ExitCode::SUCCESS
        }
        Err(report) => {
            eprintln!("{report}");
            ExitCode::from(1)
        }
    }
}
