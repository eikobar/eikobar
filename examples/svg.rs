//! Renders one bar symbol as SVG.
//!
//! ```sh
//! cargo run --example svg -- code128 "HELLO"
//! cargo run --example svg -- ean13 590123412345
//! cargo run --example svg -- upca 03600029145
//! cargo run --example svg -- code39 EIKOBAR
//! cargo run --example svg -- pdf417 HELLO
//! ```

use std::process::ExitCode;

use eikobar::{to_svg, Code128, Code39, Ean13, Pdf417, SvgOptions, ToBars, UpcA};

fn usage() -> ExitCode {
    eprintln!("usage: svg <code128|ean13|upca|code39|pdf417> <data>");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return usage();
    }
    let bars = match args[0].as_str() {
        "code128" => Code128::encode(&args[1]).and_then(|symbol| symbol.to_bars()),
        "ean13" => Ean13::encode(&args[1]).and_then(|symbol| symbol.to_bars()),
        "upca" => UpcA::encode(&args[1]).and_then(|symbol| symbol.to_bars()),
        "code39" => Code39::encode(&args[1]).and_then(|symbol| symbol.to_bars()),
        "pdf417" => Pdf417::encode(&args[1]).and_then(|symbol| symbol.to_bars()),
        other => {
            eprintln!("unknown symbology {other:?}");
            return usage();
        }
    };
    let bars = match bars {
        Ok(bars) => bars,
        Err(report) => {
            eprintln!("{report}");
            return ExitCode::from(1);
        }
    };
    match to_svg(&bars, &SvgOptions::default()) {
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
