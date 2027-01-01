//! The bar symbol super-model: the resolved dark/light module row, its
//! element structure, quiet zones, symbology, data and checksum.

use crate::projection::LossReport;

/// The bar-code symbologies of the Eikobar model.
///
/// The super-model carries the symbology a symbol belongs to so that a
/// consumer can dispatch on it without decoding the modules; the vocabulary
/// of each symbology (its character sets, parity tables and guard patterns)
/// lives with its format model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Symbology {
    /// Code 128 (ISO/IEC 15417): sets A, B and C, a start symbol, a
    /// modulo-103 check symbol and a 13-module stop pattern.
    Code128,
    /// EAN-13 (ISO/IEC 15420; GS1 General Specifications): 13 digits, 95
    /// modules, left/right guard patterns and a five-module centre guard.
    Ean13,
    /// UPC-A (GS1 General Specifications): 12 digits, 95 modules, the same
    /// guard patterns as EAN-13.
    UpcA,
    /// Code 39 (ISO/IEC 16388): 43 characters, 9 elements per character,
    /// `*` start/stop delimiters and a one-module inter-character gap.
    Code39,
    /// PDF417 (ISO/IEC 15438): a stacked symbol of 3–90 rows, 1–30 data
    /// columns per row and 17-module codewords drawn from three clusters,
    /// with text, byte and numeric compaction and Reed-Solomon error
    /// correction over GF(929).
    Pdf417,
}

impl Symbology {
    /// Every symbology the crate models, in a stable order.
    pub const ALL: [Symbology; 5] = [
        Symbology::Code128,
        Symbology::Ean13,
        Symbology::UpcA,
        Symbology::Code39,
        Symbology::Pdf417,
    ];

    /// The machine-readable lower-case name (`code128`, `ean13`, `upca`,
    /// `code39`, `pdf417`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Symbology::Code128 => "code128",
            Symbology::Ean13 => "ean13",
            Symbology::UpcA => "upca",
            Symbology::Code39 => "code39",
            Symbology::Pdf417 => "pdf417",
        }
    }

    /// The display title (`Code 128`, `EAN-13`, `UPC-A`, `Code 39`,
    /// `PDF417`).
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Symbology::Code128 => "Code 128",
            Symbology::Ean13 => "EAN-13",
            Symbology::UpcA => "UPC-A",
            Symbology::Code39 => "Code 39",
            Symbology::Pdf417 => "PDF417",
        }
    }

    /// The public specification the symbology is defined by.
    #[must_use]
    pub const fn standard(self) -> &'static str {
        match self {
            Symbology::Code128 => "ISO/IEC 15417",
            Symbology::Ean13 | Symbology::UpcA => "ISO/IEC 15420; GS1 General Specifications",
            Symbology::Code39 => "ISO/IEC 16388",
            Symbology::Pdf417 => "ISO/IEC 15438",
        }
    }

    /// The minimum quiet zone, in modules, the standard requires on each
    /// side of the symbol.
    ///
    /// EAN-13 carries the larger left margin that holds the outside first
    /// digit (11 modules left, 7 right); UPC-A is even (9/9); Code 128,
    /// Code 39 and PDF417 require 10, 10 and 2 modules on each side
    /// (PDF417 also requires two modules above and below the stack).
    #[must_use]
    pub const fn quiet_zone(self) -> QuietZone {
        match self {
            Symbology::Code128 => QuietZone::symmetric(10),
            Symbology::Ean13 => QuietZone::new(11, 7),
            Symbology::UpcA => QuietZone::symmetric(9),
            Symbology::Code39 => QuietZone::symmetric(10),
            Symbology::Pdf417 => QuietZone::symmetric(2),
        }
    }

    /// The checksum algorithm the symbology carries, or `None` when its
    /// basic form carries no check character.
    #[must_use]
    pub const fn checksum_algorithm(self) -> Option<ChecksumAlgorithm> {
        match self {
            Symbology::Code128 => Some(ChecksumAlgorithm::Modulo103),
            Symbology::Ean13 | Symbology::UpcA => Some(ChecksumAlgorithm::Modulo10),
            Symbology::Code39 => None,
            Symbology::Pdf417 => Some(ChecksumAlgorithm::ReedSolomon),
        }
    }
}

/// A quiet zone: the light border, in modules, on each side of the symbol.
///
/// The quiet zone is metadata — it is not part of the module buffer;
/// projections apply it around the symbol.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QuietZone {
    /// Light modules left of the first dark bar.
    pub left: u8,
    /// Light modules right of the last dark bar.
    pub right: u8,
}

impl QuietZone {
    /// A quiet zone with explicit left and right widths in modules.
    #[must_use]
    pub const fn new(left: u8, right: u8) -> Self {
        QuietZone { left, right }
    }

    /// A quiet zone of `modules` light modules on both sides.
    #[must_use]
    pub const fn symmetric(modules: u8) -> Self {
        QuietZone {
            left: modules,
            right: modules,
        }
    }

    /// Whether this quiet zone is at least as wide as `required` on both
    /// sides.
    #[must_use]
    pub const fn covers(self, required: QuietZone) -> bool {
        self.left >= required.left && self.right >= required.right
    }
}

/// One element of a bar symbol: a run of consecutive modules of one colour.
///
/// `dark` is true for a bar and false for a space; `modules` is the run
/// width in modules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Element {
    pub dark: bool,
    pub modules: usize,
}

/// The checksum algorithm a symbol's check value follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ChecksumAlgorithm {
    /// The GS1 modulo-10 check digit (EAN-13, UPC-A).
    Modulo10,
    /// The Code 128 weighted modulo-103 check symbol (ISO/IEC 15417).
    Modulo103,
    /// The PDF417 Reed-Solomon error correction over GF(929) (ISO/IEC
    /// 15438): 2, 4, 8, 16, 32, 64, 128, 256 or 512 check codewords.
    ReedSolomon,
}

impl ChecksumAlgorithm {
    /// The machine-readable name (`modulo-10`, `modulo-103`, `reed-solomon`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            ChecksumAlgorithm::Modulo10 => "modulo-10",
            ChecksumAlgorithm::Modulo103 => "modulo-103",
            ChecksumAlgorithm::ReedSolomon => "reed-solomon",
        }
    }
}

/// The check value a symbol carries: the algorithm and the resolved value.
///
/// For EAN-13 and UPC-A the value is the check digit (0–9); for Code 128 it
/// is the check symbol value (0–102); for PDF417 it is the error correction
/// level (0–8), whose codeword count is `2^(level+1)`, and the check
/// codewords themselves are verified by the symbology model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Checksum {
    pub algorithm: ChecksumAlgorithm,
    pub value: u16,
}

impl Checksum {
    /// A checksum record.
    #[must_use]
    pub const fn new(algorithm: ChecksumAlgorithm, value: u16) -> Self {
        Checksum { algorithm, value }
    }
}

/// A bar symbol: the resolved module row (or stacked module matrix), its
/// quiet zones and the symbology metadata that produced it.
///
/// `modules` is the symbol's own module storage, `true` for a dark module (a
/// bar) and `false` for a light module (a space). For a linear symbology
/// (`rows == 1`) it is the single module row; for a stacked symbology such
/// as PDF417 it is the module matrix flattened row-major, `rows · width()`
/// modules long, where `width()` is the width of one row. The quiet zone is
/// metadata — it is not part of the buffer; projections apply it around the
/// symbol. The element structure is read from the module row through
/// [`Bars::elements`] (one row at a time for a stacked symbol).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bars {
    pub symbology: Symbology,
    pub data: String,
    pub modules: Vec<bool>,
    #[cfg_attr(
        feature = "serde",
        serde(default = "default_rows", skip_serializing_if = "is_single_row")
    )]
    pub rows: usize,
    pub quiet_zone: QuietZone,
    pub checksum: Option<Checksum>,
}

#[cfg(feature = "serde")]
fn default_rows() -> usize {
    1
}

#[cfg(feature = "serde")]
fn is_single_row(rows: &usize) -> bool {
    *rows == 1
}

impl Bars {
    /// Builds a linear (single-row) bar symbol from its resolved parts.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when the module row is empty
    /// (`empty-modules`), when the symbology is not linear (`invalid-rows`:
    /// a stacked symbology such as PDF417 is built with [`Bars::new_stacked`]),
    /// when the quiet zone does not cover the symbology's minimum
    /// (`quiet-zone`), or when the checksum's algorithm is not the one the
    /// symbology carries (`checksum-algorithm`).
    pub fn new(
        symbology: Symbology,
        data: impl Into<String>,
        modules: Vec<bool>,
        quiet_zone: QuietZone,
        checksum: Option<Checksum>,
    ) -> Result<Self, LossReport> {
        Self::new_stacked(symbology, data, 1, modules, quiet_zone, checksum)
    }

    /// Builds a bar symbol with an explicit row count: `rows` stacked rows
    /// of `modules` modules (flattened row-major, each row `modules.len() /
    /// rows` modules wide).
    ///
    /// Linear symbologies have exactly one row (`rows == 1`); PDF417 has 3
    /// to 90 rows.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when the row count is outside the
    /// symbology's range or does not divide the module buffer
    /// (`invalid-rows`), when the module buffer is empty (`empty-modules`),
    /// when the quiet zone does not cover the symbology's minimum
    /// (`quiet-zone`), or when the checksum's algorithm is not the one the
    /// symbology carries (`checksum-algorithm`).
    pub fn new_stacked(
        symbology: Symbology,
        data: impl Into<String>,
        rows: usize,
        modules: Vec<bool>,
        quiet_zone: QuietZone,
        checksum: Option<Checksum>,
    ) -> Result<Self, LossReport> {
        if rows == 0 {
            return Err(LossReport::loss(
                "invalid-rows",
                "a bar symbol needs at least one row",
            ));
        }
        if symbology == Symbology::Pdf417 {
            if !(3..=90).contains(&rows) {
                return Err(LossReport::loss(
                    "invalid-rows",
                    format!("PDF417 needs 3 to 90 rows, got {rows}"),
                ));
            }
        } else if rows != 1 {
            return Err(LossReport::loss(
                "invalid-rows",
                format!(
                    "{} is a linear symbology: it has one row, got {rows}",
                    symbology.title()
                ),
            ));
        }
        if modules.is_empty() {
            return Err(LossReport::loss(
                "empty-modules",
                "a bar symbol needs at least one module",
            ));
        }
        if modules.len() % rows != 0 {
            return Err(LossReport::loss(
                "invalid-rows",
                format!(
                    "a module buffer of {} modules does not divide into {rows} rows",
                    modules.len()
                ),
            ));
        }
        let required = symbology.quiet_zone();
        if !quiet_zone.covers(required) {
            return Err(LossReport::loss(
                "quiet-zone",
                format!(
                    "{} needs a quiet zone of at least {}/{} modules, got {}/{}",
                    symbology.title(),
                    required.left,
                    required.right,
                    quiet_zone.left,
                    quiet_zone.right
                ),
            ));
        }
        let expected = symbology.checksum_algorithm();
        if checksum.map(|check| check.algorithm) != expected {
            return Err(LossReport::loss(
                "checksum-algorithm",
                format!(
                    "{} carries {} checksum, got {}",
                    symbology.title(),
                    expected.map_or("no", ChecksumAlgorithm::name),
                    checksum.map_or("no checksum".to_string(), |check| {
                        check.algorithm.name().to_string()
                    })
                ),
            ));
        }
        Ok(Self {
            symbology,
            data: data.into(),
            modules,
            rows,
            quiet_zone,
            checksum,
        })
    }

    /// The symbol width in modules (the quiet zone excluded): the module row
    /// length for a linear symbol, the width of one row for a stacked
    /// symbol.
    #[must_use]
    pub fn width(&self) -> usize {
        self.modules.len().checked_div(self.rows).unwrap_or(0)
    }

    /// The symbol width in modules including both quiet zones (for a stacked
    /// symbol, the width of one row including the quiet zones).
    #[must_use]
    pub fn total_width(&self) -> usize {
        usize::from(self.quiet_zone.left) + self.width() + usize::from(self.quiet_zone.right)
    }

    /// Returns whether the module at `index` is dark, or `None` when the
    /// index is out of bounds. For a stacked symbol, `index` runs row-major
    /// over the flattened module matrix; for a linear symbol it is the
    /// column index.
    #[must_use]
    pub fn module(&self, index: usize) -> Option<bool> {
        self.modules.get(index).copied()
    }

    /// Returns whether the module at `index` is dark; out-of-bounds reads
    /// are light (`false`).
    #[must_use]
    pub fn is_dark(&self, index: usize) -> bool {
        self.module(index).unwrap_or(false)
    }

    /// The module row of `row`, or `None` when out of range. For a linear
    /// symbol the only row (index 0) is the module row.
    #[must_use]
    pub fn row(&self, row: usize) -> Option<&[bool]> {
        if row >= self.rows || self.rows == 0 {
            return None;
        }
        let width = self.width();
        self.modules.get(row * width..(row + 1) * width)
    }

    /// The element structure of one row: each element is an adjacent run of
    /// modules of one colour, in order.
    #[must_use]
    pub fn row_elements(&self, row: usize) -> Vec<Element> {
        let mut elements: Vec<Element> = Vec::new();
        if let Some(modules) = self.row(row) {
            for &dark in modules {
                match elements.last_mut() {
                    Some(last) if last.dark == dark => last.modules += 1,
                    _ => elements.push(Element { dark, modules: 1 }),
                }
            }
        }
        elements
    }

    /// The element structure of the symbol: each row's runs of adjacent
    /// modules of one colour, in row order (for a linear symbol, the module
    /// row). Runs do not merge across row boundaries of a stacked symbol.
    #[must_use]
    pub fn elements(&self) -> Vec<Element> {
        let mut elements: Vec<Element> = Vec::new();
        for row in 0..self.rows {
            elements.extend(self.row_elements(row));
        }
        elements
    }

    /// The number of elements in the module row (for a stacked symbol, the
    /// sum over its rows).
    #[must_use]
    pub fn element_count(&self) -> usize {
        let mut count = 0usize;
        for row in 0..self.rows {
            let mut previous: Option<bool> = None;
            if let Some(modules) = self.row(row) {
                for &dark in modules {
                    if previous != Some(dark) {
                        count += 1;
                        previous = Some(dark);
                    }
                }
            }
        }
        count
    }

    /// The module buffer as a `1`/`0` string (`1` dark, `0` light); for a
    /// stacked symbol, the rows flattened row-major.
    #[must_use]
    pub fn to_module_string(&self) -> String {
        module_string(&self.modules)
    }

    /// A compact ASCII rendering of the module buffer (`#` dark, `.` light).
    /// Intended for diagnostics and tests.
    #[must_use]
    pub fn to_ascii(&self) -> String {
        self.modules
            .iter()
            .map(|&dark| if dark { '#' } else { '.' })
            .collect()
    }
}

/// Formats a module row as a `1`/`0` string (`1` dark, `0` light).
#[must_use]
pub fn module_string(modules: &[bool]) -> String {
    modules
        .iter()
        .map(|&dark| if dark { '1' } else { '0' })
        .collect()
}

/// Expands element widths in modules into a module row: each width is a run
/// of one colour, starting with a dark bar and alternating dark and light.
#[must_use]
pub fn widths_to_modules(widths: &[u8]) -> Vec<bool> {
    let mut modules = Vec::with_capacity(widths.iter().map(|&width| usize::from(width)).sum());
    for (index, &width) in widths.iter().enumerate() {
        let dark = index % 2 == 0;
        modules.extend(std::iter::repeat(dark).take(usize::from(width)));
    }
    modules
}

/// A bar symbol placed in a [`BarDocument`], with an optional human-readable
/// caption (for example the data in parentheses as printed under a retail
/// symbol).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BarItem {
    pub bars: Bars,
    pub caption: Option<String>,
}

impl BarItem {
    /// A document item without a caption.
    #[must_use]
    pub fn new(bars: Bars) -> Self {
        BarItem {
            bars,
            caption: None,
        }
    }

    /// A document item with a caption.
    #[must_use]
    pub fn with_caption(bars: Bars, caption: impl Into<String>) -> Self {
        BarItem {
            bars,
            caption: Some(caption.into()),
        }
    }
}

/// A bar-code document: a titled, ordered sequence of bar symbols with
/// optional captions — the unit the document projection lays out as a label
/// sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BarDocument {
    pub title: Option<String>,
    pub items: Vec<BarItem>,
}

impl BarDocument {
    /// A document with a title and no items yet.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        BarDocument {
            title: Some(title.into()),
            items: Vec::new(),
        }
    }

    /// A document without a title.
    #[must_use]
    pub fn untitled() -> Self {
        BarDocument::default()
    }

    /// Appends a bar symbol without a caption.
    pub fn push(&mut self, bars: Bars) {
        self.items.push(BarItem::new(bars));
    }

    /// Appends a bar symbol with a caption.
    pub fn push_with_caption(&mut self, bars: Bars, caption: impl Into<String>) {
        self.items.push(BarItem::with_caption(bars, caption));
    }

    /// The number of items in the document.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the document carries no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The bar symbols of the document, in order.
    pub fn symbols(&self) -> impl Iterator<Item = &Bars> {
        self.items.iter().map(|item| &item.bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_modules() -> Vec<bool> {
        vec![true, true, false, true, false, false, true]
    }

    fn sample_bars() -> Bars {
        Bars::new(
            Symbology::Code128,
            "sample",
            sample_modules(),
            QuietZone::symmetric(10),
            Some(Checksum::new(ChecksumAlgorithm::Modulo103, 7)),
        )
        .unwrap()
    }

    #[test]
    fn stacked_rows_are_projected_one_row_at_a_time() {
        let modules = vec![
            true, false, true, false, true, false, // row 0
            false, true, false, true, false, true, // row 1
            true, true, false, false, true, true, // row 2
        ];
        let bars = Bars::new_stacked(
            Symbology::Pdf417,
            "sample",
            3,
            modules,
            QuietZone::symmetric(2),
            Some(Checksum::new(ChecksumAlgorithm::ReedSolomon, 0)),
        )
        .unwrap();
        assert_eq!(bars.rows, 3);
        assert_eq!(bars.width(), 6);
        assert_eq!(bars.total_width(), 10);
        assert_eq!(
            bars.row(0).unwrap(),
            &[true, false, true, false, true, false]
        );
        assert_eq!(
            bars.row(2).unwrap(),
            &[true, true, false, false, true, true]
        );
        assert_eq!(bars.row(3), None);
        assert_eq!(bars.row_elements(0).len(), 6);
        assert_eq!(bars.row_elements(2).len(), 3);
        assert_eq!(bars.element_count(), 15);
        assert_eq!(bars.elements().len(), 15);
        assert_eq!(
            bars.elements()
                .iter()
                .map(|element| element.modules)
                .sum::<usize>(),
            bars.modules.len()
        );
        assert_eq!(
            Bars::new_stacked(
                Symbology::Pdf417,
                "sample",
                2,
                vec![true, false],
                QuietZone::symmetric(2),
                Some(Checksum::new(ChecksumAlgorithm::ReedSolomon, 0)),
            )
            .unwrap_err()
            .code(),
            Some("invalid-rows")
        );
        assert_eq!(
            Bars::new_stacked(
                Symbology::Pdf417,
                "sample",
                3,
                vec![true, false, true, false],
                QuietZone::symmetric(2),
                Some(Checksum::new(ChecksumAlgorithm::ReedSolomon, 0)),
            )
            .unwrap_err()
            .code(),
            Some("invalid-rows")
        );
        assert_eq!(
            Bars::new_stacked(
                Symbology::Code39,
                "sample",
                2,
                vec![true, false, true, false],
                QuietZone::symmetric(10),
                None,
            )
            .unwrap_err()
            .code(),
            Some("invalid-rows")
        );
        assert_eq!(
            Bars::new(
                Symbology::Pdf417,
                "sample",
                vec![true, false],
                QuietZone::symmetric(2),
                Some(Checksum::new(ChecksumAlgorithm::ReedSolomon, 0)),
            )
            .unwrap_err()
            .code(),
            Some("invalid-rows")
        );
    }

    #[test]
    fn symbology_metadata_is_complete_and_distinct() {
        let names: Vec<&str> = Symbology::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(names, vec!["code128", "ean13", "upca", "code39", "pdf417"]);
        let titles: Vec<&str> = Symbology::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(
            titles,
            vec!["Code 128", "EAN-13", "UPC-A", "Code 39", "PDF417"]
        );
        for symbology in Symbology::ALL {
            assert!(!symbology.standard().is_empty());
        }
        assert_eq!(Symbology::Code128.quiet_zone(), QuietZone::symmetric(10));
        assert_eq!(Symbology::Ean13.quiet_zone(), QuietZone::new(11, 7));
        assert_eq!(Symbology::UpcA.quiet_zone(), QuietZone::symmetric(9));
        assert_eq!(Symbology::Code39.quiet_zone(), QuietZone::symmetric(10));
        assert_eq!(Symbology::Pdf417.quiet_zone(), QuietZone::symmetric(2));
        assert_eq!(
            Symbology::Code128.checksum_algorithm(),
            Some(ChecksumAlgorithm::Modulo103)
        );
        assert_eq!(
            Symbology::Ean13.checksum_algorithm(),
            Some(ChecksumAlgorithm::Modulo10)
        );
        assert_eq!(
            Symbology::UpcA.checksum_algorithm(),
            Some(ChecksumAlgorithm::Modulo10)
        );
        assert_eq!(Symbology::Code39.checksum_algorithm(), None);
        assert_eq!(
            Symbology::Pdf417.checksum_algorithm(),
            Some(ChecksumAlgorithm::ReedSolomon)
        );
        assert_eq!(ChecksumAlgorithm::Modulo10.name(), "modulo-10");
        assert_eq!(ChecksumAlgorithm::Modulo103.name(), "modulo-103");
        assert_eq!(ChecksumAlgorithm::ReedSolomon.name(), "reed-solomon");
    }

    #[test]
    fn quiet_zone_coverage_is_side_wise() {
        let required = QuietZone::new(11, 7);
        assert!(required.covers(required));
        assert!(QuietZone::new(12, 9).covers(required));
        assert!(!QuietZone::new(10, 7).covers(required));
        assert!(!QuietZone::new(11, 6).covers(required));
        assert_eq!(QuietZone::default(), QuietZone::new(0, 0));
    }

    #[test]
    fn bars_new_rejects_invalid_parts() {
        let empty = Bars::new(
            Symbology::Code39,
            "A",
            Vec::new(),
            QuietZone::symmetric(10),
            None,
        )
        .expect_err("an empty module row is rejected");
        assert_eq!(empty.code(), Some("empty-modules"));

        let narrow_quiet = Bars::new(
            Symbology::Ean13,
            "5901234123457",
            vec![true, false],
            QuietZone::new(10, 7),
            Some(Checksum::new(ChecksumAlgorithm::Modulo10, 7)),
        )
        .expect_err("a quiet zone below the symbology minimum is rejected");
        assert_eq!(narrow_quiet.code(), Some("quiet-zone"));

        let wrong_check = Bars::new(
            Symbology::Code39,
            "A",
            vec![true, false],
            QuietZone::symmetric(10),
            Some(Checksum::new(ChecksumAlgorithm::Modulo10, 1)),
        )
        .expect_err("a check value the symbology does not carry is rejected");
        assert_eq!(wrong_check.code(), Some("checksum-algorithm"));

        let missing_check = Bars::new(
            Symbology::Code128,
            "A",
            vec![true, false],
            QuietZone::symmetric(10),
            None,
        )
        .expect_err("Code 128 carries a check symbol");
        assert_eq!(missing_check.code(), Some("checksum-algorithm"));

        assert!(Bars::new(
            Symbology::Code39,
            "A",
            vec![true, false],
            QuietZone::symmetric(12),
            None,
        )
        .is_ok());
    }

    #[test]
    fn module_accessors_and_element_structure() {
        let bars = sample_bars();
        assert_eq!(bars.width(), 7);
        assert_eq!(bars.total_width(), 27);
        assert_eq!(bars.module(0), Some(true));
        assert_eq!(bars.module(6), Some(true));
        assert_eq!(bars.module(7), None);
        assert!(bars.is_dark(1));
        assert!(!bars.is_dark(2));
        assert!(!bars.is_dark(100));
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
                Element {
                    dark: false,
                    modules: 2
                },
                Element {
                    dark: true,
                    modules: 1
                },
            ]
        );
        assert_eq!(bars.element_count(), 5);
        assert_eq!(bars.to_module_string(), "1101001");
        assert_eq!(bars.to_ascii(), "##.#..#");
    }

    #[test]
    fn widths_expand_from_a_dark_bar_and_alternate() {
        assert_eq!(
            widths_to_modules(&[2, 1, 3]),
            vec![true, true, false, true, true, true]
        );
        assert!(widths_to_modules(&[]).is_empty());
    }

    #[test]
    fn document_collects_titled_items_and_captions() {
        let mut document = BarDocument::untitled();
        assert!(document.is_empty());
        assert_eq!(document.len(), 0);
        document.push(sample_bars());
        document.push_with_caption(sample_bars(), "(sample)");
        assert_eq!(document.len(), 2);
        assert!(!document.is_empty());
        assert_eq!(document.title, None);
        assert_eq!(document.items[0].caption, None);
        assert_eq!(document.items[1].caption.as_deref(), Some("(sample)"));
        assert_eq!(document.symbols().count(), 2);

        let titled = BarDocument::new("Labels");
        assert_eq!(titled.title.as_deref(), Some("Labels"));
        assert!(titled.is_empty());
    }
}
