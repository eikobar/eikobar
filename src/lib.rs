//! # eikobar — the Eikobar Bar Symbol Model
//!
//! The format-neutral super-model for linear (1-D) and stacked bar codes: one
//! internal model for bar-symbol semantics, of which symbologies are
//! encodings. The symbologies of this crate are **Code 128** (ISO/IEC
//! 15417), **EAN-13** and **UPC-A** (ISO/IEC 15420 and the GS1 General
//! Specifications), **Code 39** (ISO/IEC 16388) and **PDF417** (ISO/IEC
//! 15438), the stacked symbol with text, byte and numeric compaction and
//! Reed-Solomon error correction. The drawing projection of a bar symbol is
//! the Eikogram Drawing Model (`eikogram`); its raster projection is the
//! Eikogram Pixel Model (`eikopixel`).
//!
//! ## The projection contract
//!
//! Format models implement [`ToBars`] / [`FromBars`] in their own
//! `eikobar.rs` module, and every projection carries a [`LossReport`]
//! (faithful or loud). The hub composes `format -> bars -> format`. The
//! symbology encoders in this crate implement the same contract: each
//! encoded symbol projects into a [`Bars`] and back, with validation of the
//! symbology, the quiet zone, the symbol structure, the check value and the
//! payload.
//!
//! ## What the model holds
//!
//! Format-free bar-symbol semantics:
//!
//! * **symbology** — [`Symbology::Code128`], [`Symbology::Ean13`],
//!   [`Symbology::UpcA`], [`Symbology::Code39`] or [`Symbology::Pdf417`],
//!   with the symbology's title, standard and minimum quiet zone;
//! * **data** — the payload text the symbol was encoded from;
//! * **module and element structure** — the resolved dark/light module
//!   buffer (`true` for a dark module) and its run-length [`Element`]
//!   structure. A linear symbol has one row (`Bars::rows == 1`); a stacked
//!   symbol such as PDF417 stores its module matrix flattened row-major in
//!   `Bars::modules` with `Bars::rows` rows of `Bars::width()` modules;
//! * **quiet zones** — the light border in modules on each side
//!   ([`QuietZone`]), metadata that projections apply around the module row;
//! * **checksum and diagnostics** — the [`Checksum`] the symbol carries and
//!   the [`LossReport`] every projection answers with.
//!
//! A [`Bars`] validates its parts on construction: the module buffer must be
//! non-empty, the row count must fit the symbology, the quiet zone must
//! cover the symbology's minimum, and the checksum must follow the algorithm
//! the symbology carries. [`BarDocument`] collects symbols with optional
//! captions for a label sheet.
//!
//! ## Determinism as a design property
//!
//! The same model and options always produce the same bytes: the module row
//! is resolved, the element structure is derived by run-length encoding, the
//! SVG projection emits one rectangle per dark element in module units, and
//! the automatic Code 128 set selection and PDF417 dimension selection
//! resolve ties by fixed rules.
//!
//! ## Symbologies
//!
//! | symbology | standard | sets / characters | check | quiet zone (modules) |
//! |-----------|----------|-------------------|-------|----------------------|
//! | [`Code128`] | ISO/IEC 15417 | sets A, B, C; automatic selection | modulo-103 check symbol | 10 / 10 |
//! | [`Ean13`] | ISO/IEC 15420; GS1 | 13 digits (L/G parity) | GS1 modulo-10 check digit | 11 / 7 |
//! | [`UpcA`] | GS1 | 12 digits | GS1 modulo-10 check digit | 9 / 9 |
//! | [`Code39`] | ISO/IEC 16388 | 43 characters, basic form | none (no mod-43 check) | 10 / 10 |
//! | [`Pdf417`] | ISO/IEC 15438 | 3–90 rows × 1–30 columns; text, byte, numeric compaction | Reed-Solomon over GF(929), levels 0–8 | 2 / 2 |
//!
//! Each encoder validates its input (length, alphabet, checksum) and reports
//! a [`LossReport`] whose first entry carries a stable code such as
//! `invalid-length`, `invalid-character`, `checksum` or `empty-data`.
//!
//! ## Projections
//!
//! * [`to_svg`] renders a [`Bars`] as a dependency-free SVG document in
//!   module units; [`document_to_svg`] renders a [`BarDocument`] label sheet.
//!   A stacked symbol draws each row as a horizontal band `bar_height` modules
//!   high.
//! * The optional `eikogram` feature carries the [`Bars`] → Eikogram Drawing
//!   Model projection (`eikobar::eikogram`, the `eikogram::ToDrawing`
//!   implementation): one filled rectangle per dark element on a module-unit
//!   canvas (per row band for a stacked symbol).
//! * The optional `serde` feature derives `Serialize` / `Deserialize` for the
//!   super-model types ([`Bars`], [`BarDocument`], [`Symbology`],
//!   [`QuietZone`], [`Element`], [`Checksum`], [`LossReport`]).
//!
//! ## Example
//!
//! ```
//! use eikobar::{to_svg, Code128, FromBars, SvgOptions, ToBars};
//!
//! let symbol = Code128::encode("HELLO").unwrap();
//! let bars = symbol.to_bars().unwrap();
//! assert_eq!(bars.symbology, eikobar::Symbology::Code128);
//! assert_eq!(bars.width(), 90);
//! assert_eq!(bars.quiet_zone, eikobar::QuietZone::symmetric(10));
//! assert_eq!(bars.checksum.unwrap().value, 40);
//!
//! let decoded = Code128::from_bars(&bars).unwrap();
//! assert_eq!(decoded, symbol);
//!
//! let svg = to_svg(&bars, &SvgOptions::default()).unwrap();
//! assert!(svg.starts_with("<svg"));
//! ```
//!
//! ```
//! use eikobar::{Code39, Ean13, FromBars, ToBars, UpcA};
//!
//! let ean = Ean13::encode("590123412345").unwrap();
//! assert_eq!(ean.as_string(), "5901234123457");
//! assert_eq!(Ean13::from_bars(&ean.to_bars().unwrap()).unwrap(), ean);
//!
//! let upc = UpcA::encode("03600029145").unwrap();
//! assert_eq!(upc.as_string(), "036000291452");
//! assert_eq!(UpcA::from_bars(&upc.to_bars().unwrap()).unwrap(), upc);
//!
//! let code39 = Code39::encode("EIKOBAR").unwrap();
//! assert_eq!(Code39::from_bars(&code39.to_bars().unwrap()).unwrap(), code39);
//!
//! // Invalid input is reported, not guessed.
//! let report = Ean13::encode("5901234123458").unwrap_err();
//! assert_eq!(report.code(), Some("checksum"));
//! ```
//!
//! ```
//! use eikobar::{Compaction, FromBars, Pdf417, Pdf417Options, Symbology, ToBars};
//!
//! let options = Pdf417Options::default()
//!     .with_compaction(Compaction::Text)
//!     .with_ec_level(0)
//!     .with_columns(2)
//!     .with_rows(4);
//! let symbol = Pdf417::encode_with("HELLO", &options).unwrap();
//! assert_eq!(symbol.source_codewords(), &[214, 341, 449]);
//! assert_eq!(symbol.ec_codewords(), &[872, 845]);
//! let bars = symbol.to_bars().unwrap();
//! assert_eq!(bars.symbology, Symbology::Pdf417);
//! assert_eq!(bars.rows, 4);
//! assert_eq!(bars.width(), 103);
//! assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol);
//! ```
//!
//! ## Feature flags
//!
//! No feature is enabled by default; the super-model and the encoders have
//! no dependencies.
//!
//! * `serde` — `Serialize` / `Deserialize` derives for the super-model types.
//! * `eikogram` — the [`Bars`] → `eikogram::Drawing` projection
//!   (`eikobar::eikogram`).
//!
//! ## Minimum supported Rust version
//!
//! Rust 1.73, edition 2021.
//!
//! ## Boundaries
//!
//! The crate is pure data and deterministic computation: it performs no I/O
//! and serializes nothing unless the `serde` feature is enabled. The
//! optional `eikogram` feature adds the vector super-model as a dependency.
//! PDF417 is carried in the same [`Bars`] super-model as the linear
//! symbologies: its module matrix is flattened row-major in `Bars::modules`
//! with `Bars::rows` rows. The true two-dimensional matrix families (QR Code,
//! Data Matrix) belong to the sibling eikomatrix crates; see the README
//! roadmap.

pub mod bar;
pub mod code128;
pub mod code39;
pub mod ean;
#[cfg(feature = "eikogram")]
pub mod eikogram;
pub mod pdf417;
mod pdf417_codewords;
pub mod projection;
pub mod svg;

pub use bar::{
    module_string, widths_to_modules, BarDocument, BarItem, Bars, Checksum, ChecksumAlgorithm,
    Element, QuietZone, Symbology,
};
pub use code128::{Code128, Code128Set};
pub use code39::Code39;
pub use ean::{Ean13, UpcA};
#[cfg(feature = "eikogram")]
pub use eikogram::{to_drawing, DrawingOptions};
pub use pdf417::{Compaction, Pdf417, Pdf417Options};
pub use projection::{FromBars, LossEntry, LossReport, ToBars};
pub use svg::{document_to_svg, to_default_svg, to_svg, SvgOptions};
