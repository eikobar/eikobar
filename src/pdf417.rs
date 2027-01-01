//! PDF417 (ISO/IEC 15438): the stacked symbol model, the text/byte/numeric
//! compaction encoder and decoder, the Reed-Solomon error correction and the
//! module matrix.
//!
//! A PDF417 symbol is a stack of rows of 17-module codewords. Each row opens
//! with the 17-module start pattern, then carries a left row indicator, the
//! row's data columns, a right row indicator and the 18-module stop pattern;
//! a symbol has 1–30 data columns and 3–90 rows, and at most 928 codewords in
//! total (including the symbol length descriptor, the padding and the error
//! correction codewords).
//!
//! * **Codeword patterns** — each codeword value 0–928 has one 17-module
//!   pattern in each of the three clusters the standard numbers 0, 3 and 6.
//!   A row uses the cluster `3 · (row mod 3)`; the pattern table is the
//!   numeric encodation table of ISO/IEC 15438 Annex A
//!   ([`CODEWORD_PATTERNS`]).
//! * **Compaction** — Text Compaction (two characters per codeword, four
//!   sub-modes Alpha / Lower / Mixed / Punctuation), Byte Compaction (groups
//!   of six bytes in five base-900 codewords) and Numeric Compaction (groups
//!   of up to 44 digits in up to 15 base-900 codewords); [`Compaction::Auto`]
//!   segments the input by the standard's heuristics.
//! * **Error correction** — Reed-Solomon over GF(929) at levels 0–8
//!   (2, 4, 8, 16, 32, 64, 128, 256 or 512 check codewords). The generator
//!   polynomial is `∏ (x − 3ⁱ)` for `i = 1..k`; its coefficients are computed
//!   from that definition ([`generator_coefficients`]).
//! * **Row indicators** — the left and right row indicators of row `r` in a
//!   symbol of `rows` rows and `columns` columns at error correction level
//!   `ec` follow ISO/IEC 15438 5.11 ([`row_indicators`]).
//!
//! ## Projection into the super-model
//!
//! [`Pdf417`] projects into [`Bars`] through [`ToBars`]: the module matrix is
//! stored row-major in `Bars::modules`, the row count in `Bars::rows`, the
//! symbology is [`Symbology::Pdf417`], the quiet zone is the standard's two
//! modules on each side ([`QUIET_ZONE`]) and the checksum record is
//! [`ChecksumAlgorithm::ReedSolomon`] carrying the error correction level
//! (0–8). [`FromBars`] decodes the matrix back: it checks the row
//! indicators, the start and stop patterns, every codeword pattern, the
//! symbol length descriptor and the Reed-Solomon check codewords, then
//! decodes the compaction stream. The SVG and Eikogram drawing projections
//! render the stacked rows as horizontal bands.
//!
//! ## Example
//!
//! ```
//! use eikobar::{Compaction, FromBars, Pdf417, Pdf417Options, ToBars};
//!
//! let options = Pdf417Options::default()
//!     .with_compaction(Compaction::Text)
//!     .with_ec_level(0)
//!     .with_columns(2)
//!     .with_rows(4);
//! let symbol = Pdf417::encode_with("HELLO", &options).unwrap();
//! assert_eq!(symbol.source_codewords(), &[214, 341, 449]);
//! assert_eq!(symbol.ec_codewords(), &[872, 845]);
//! assert_eq!(symbol.columns(), 2);
//! assert_eq!(symbol.rows(), 4);
//! assert_eq!(symbol.row_width(), 103);
//! assert_eq!(symbol.matrix().len(), 4);
//!
//! let bars = symbol.to_bars().unwrap();
//! assert_eq!(bars.rows, 4);
//! assert_eq!(bars.width(), 103);
//! assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol);
//! ```

use crate::bar::{module_string, Bars, Checksum, ChecksumAlgorithm, QuietZone, Symbology};
use crate::projection::{FromBars, LossReport, ToBars};

pub use crate::pdf417_codewords::CODEWORD_PATTERNS;

/// The number of codeword values in each cluster (0–928).
pub const CODEWORD_COUNT: u16 = 929;
/// The number of codeword clusters.
pub const CLUSTER_COUNT: usize = 3;
/// The cluster numbers of the standard, in row order: cluster `3·(row mod 3)`.
pub const CLUSTER_NUMBERS: [u8; CLUSTER_COUNT] = [0, 3, 6];
/// The 17-module start pattern (`11111111010101000`, widths 8-1-1-1-1-1-1-3).
pub const START_PATTERN: u32 = 0x1FEA8;
/// The width of the start pattern, in modules.
pub const START_PATTERN_MODULES: usize = 17;
/// The 18-module stop pattern (`111111101000101001`, widths 7-1-1-3-1-1-1-2-1).
pub const STOP_PATTERN: u32 = 0x3FA29;
/// The width of the stop pattern, in modules.
pub const STOP_PATTERN_MODULES: usize = 18;
/// The width of one codeword, in modules.
pub const CODEWORD_MODULES: usize = 17;
/// The element widths of the start pattern (bar, space, bar, …, space).
pub const START_PATTERN_WIDTHS: [u8; 8] = [8, 1, 1, 1, 1, 1, 1, 3];
/// The element widths of the stop pattern (bar, space, bar, …, bar).
pub const STOP_PATTERN_WIDTHS: [u8; 9] = [7, 1, 1, 3, 1, 1, 1, 2, 1];
/// The minimum number of data columns in a PDF417 symbol.
pub const MIN_COLUMNS: u8 = 1;
/// The maximum number of data columns in a PDF417 symbol.
pub const MAX_COLUMNS: u8 = 30;
/// The minimum number of rows in a PDF417 symbol.
pub const MIN_ROWS: u8 = 3;
/// The maximum number of rows in a PDF417 symbol.
pub const MAX_ROWS: u8 = 90;
/// The maximum number of codewords in a PDF417 symbol (data, padding and
/// error correction together).
pub const MAX_CODEWORDS: usize = 928;
/// The lowest error correction level.
pub const MIN_ERROR_CORRECTION_LEVEL: u8 = 0;
/// The highest error correction level.
pub const MAX_ERROR_CORRECTION_LEVEL: u8 = 8;
/// The number of error correction codewords for error correction levels 0–8:
/// 2, 4, 8, 16, 32, 64, 128, 256 and 512.
pub const ERROR_CORRECTION_CODEWORDS: [usize; 9] = [2, 4, 8, 16, 32, 64, 128, 256, 512];
/// The quiet zone PDF417 requires on each side, in modules (the standard
/// requires at least two modules on all four sides).
pub const QUIET_ZONE: QuietZone = QuietZone::symmetric(2);
/// The pad codeword: a Text Compaction latch (900) used to fill the data
/// region to a whole number of rows.
pub const PAD_CODEWORD: u16 = 900;
/// The Text Compaction mode latch.
pub const TEXT_LATCH: u16 = 900;
/// The Byte Compaction mode latch (padded: the byte count is not a multiple
/// of six, or the symbol is text-oriented).
pub const BYTE_LATCH: u16 = 901;
/// The Byte Compaction mode latch used when the byte count is a multiple of
/// six.
pub const BYTE_LATCH_MULTIPLE_OF_SIX: u16 = 924;
/// The Numeric Compaction mode latch.
pub const NUMERIC_LATCH: u16 = 902;
/// The single-byte shift from Text Compaction mode to Byte Compaction mode.
pub const BYTE_SHIFT: u16 = 913;

/// The 17-module start pattern of every PDF417 row.
#[must_use]
pub fn start_modules() -> [bool; START_PATTERN_MODULES] {
    bits_to_fixed::<START_PATTERN_MODULES>(START_PATTERN)
}

/// The 18-module stop pattern of every PDF417 row.
#[must_use]
pub fn stop_modules() -> [bool; STOP_PATTERN_MODULES] {
    bits_to_fixed::<STOP_PATTERN_MODULES>(STOP_PATTERN)
}

/// The cluster table index of a cluster number (0, 3 or 6), or `None` for
/// any other value.
fn cluster_index(cluster: u8) -> Option<usize> {
    match cluster {
        0 => Some(0),
        3 => Some(1),
        6 => Some(2),
        _ => None,
    }
}

/// The 17-module pattern of codeword `value` (0–928) in cluster `cluster`
/// (0, 3 or 6), as a 17-bit integer with the first (dark) module in the most
/// significant bit. Returns `None` for an unknown cluster or value.
#[must_use]
pub fn codeword_pattern(cluster: u8, value: u16) -> Option<u32> {
    if value >= CODEWORD_COUNT {
        return None;
    }
    let index = cluster_index(cluster)?;
    Some(CODEWORD_PATTERNS[index][usize::from(value)])
}

/// The 17-module pattern of codeword `value` in cluster `cluster`, as a
/// module row (`true` dark), or `None` for an unknown cluster or value.
#[must_use]
pub fn codeword_modules(cluster: u8, value: u16) -> Option<[bool; CODEWORD_MODULES]> {
    codeword_pattern(cluster, value).map(bits_to_fixed::<CODEWORD_MODULES>)
}

/// The codeword value whose pattern in cluster `cluster` (0, 3 or 6) is
/// `pattern`, or `None` when no codeword of that cluster has the pattern.
#[must_use]
pub fn codeword_value(cluster: u8, pattern: u32) -> Option<u16> {
    let index = cluster_index(cluster)?;
    CODEWORD_PATTERNS[index]
        .iter()
        .position(|&candidate| candidate == pattern)
        .map(|value| value as u16)
}

/// The width of one row in modules for `columns` data columns:
/// 17·(columns + 3) + 18 = 17·columns + 69 (start, left indicator, columns,
/// right indicator and stop).
#[must_use]
pub const fn row_width(columns: u8) -> usize {
    CODEWORD_MODULES * (columns as usize + 3) + STOP_PATTERN_MODULES
}

/// Expands a bit pattern (`len` bits, most significant bit first, `1` dark)
/// into a module row.
fn bits_to_modules(bits: u32, len: usize) -> Vec<bool> {
    (0..len)
        .map(|shift| (bits >> (len - 1 - shift)) & 1 == 1)
        .collect()
}

/// Expands a bit pattern into a fixed-size module row, most significant bit
/// first.
fn bits_to_fixed<const N: usize>(bits: u32) -> [bool; N] {
    let mut modules = [false; N];
    for (shift, module) in modules.iter_mut().enumerate() {
        *module = (bits >> (N - 1 - shift)) & 1 == 1;
    }
    modules
}

/// Folds a module row into a bit pattern (most significant module first).
fn modules_to_bits(modules: &[bool]) -> u32 {
    modules
        .iter()
        .fold(0u32, |bits, &dark| (bits << 1) | u32::from(dark))
}

/// The compaction modes of PDF417 high-level encoding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Compaction {
    /// Segment the data automatically: numeric runs of 13 or more digits use
    /// Numeric Compaction, text runs of five or more characters (or a whole
    /// short digit payload) use Text Compaction, and the rest uses Byte
    /// Compaction (with the single-byte shift when one byte follows text).
    #[default]
    Auto,
    /// Text Compaction only; the data must be in the text repertoire (tab,
    /// line feed, carriage return and printable ASCII 32–126).
    Text,
    /// Byte Compaction only; the UTF-8 bytes of a string are encoded.
    Byte,
    /// Numeric Compaction only; the data must be ASCII digits.
    Numeric,
}

impl Compaction {
    /// The machine-readable lower-case name (`auto`, `text`, `byte`,
    /// `numeric`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Compaction::Auto => "auto",
            Compaction::Text => "text",
            Compaction::Byte => "byte",
            Compaction::Numeric => "numeric",
        }
    }
}

/// Options for encoding a PDF417 symbol.
///
/// The defaults encode the smallest payload with the recommended minimum
/// error correction level and a deterministic automatic row/column layout:
/// error correction level from ISO/IEC 15438 Annex E (levels 2–5 for up to
/// 863 data codewords), columns near `sqrt((required − 1) / 3)`, and enough
/// rows (at least three) to hold the codewords.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pdf417Options {
    /// Error correction level 0–8, or `None` for the Annex E recommended
    /// minimum.
    pub ec_level: Option<u8>,
    /// Data columns 1–30, or `None` for automatic selection.
    pub columns: Option<u8>,
    /// Rows 3–90, or `None` for automatic selection.
    pub rows: Option<u8>,
    /// The compaction mode of the payload (default [`Compaction::Auto`]).
    pub compaction: Compaction,
}

impl Pdf417Options {
    /// Default options: automatic compaction, recommended error correction
    /// level and automatic dimensions.
    #[must_use]
    pub fn new() -> Self {
        Pdf417Options::default()
    }

    /// Sets the error correction level (0–8).
    #[must_use]
    pub fn with_ec_level(mut self, ec_level: u8) -> Self {
        self.ec_level = Some(ec_level);
        self
    }

    /// Sets the number of data columns (1–30).
    #[must_use]
    pub fn with_columns(mut self, columns: u8) -> Self {
        self.columns = Some(columns);
        self
    }

    /// Sets the number of rows (3–90).
    #[must_use]
    pub fn with_rows(mut self, rows: u8) -> Self {
        self.rows = Some(rows);
        self
    }

    /// Sets the compaction mode.
    #[must_use]
    pub fn with_compaction(mut self, compaction: Compaction) -> Self {
        self.compaction = compaction;
        self
    }
}

/// The number of error correction codewords for `level` (0–8): 2, 4, 8, 16,
/// 32, 64, 128, 256 or 512; `None` outside 0–8.
#[must_use]
pub fn ec_codeword_count(level: u8) -> Option<usize> {
    ERROR_CORRECTION_CODEWORDS.get(usize::from(level)).copied()
}

/// The minimum error correction level recommended by ISO/IEC 15438 Annex E
/// for `data_codewords` data codewords: level 2 up to 40, 3 up to 160, 4 up
/// to 320 and 5 up to 863; `None` when Annex E gives no recommendation
/// (zero or more than 863 data codewords).
#[must_use]
pub fn recommended_error_correction_level(data_codewords: usize) -> Option<u8> {
    match data_codewords {
        0 => None,
        1..=40 => Some(2),
        41..=160 => Some(3),
        161..=320 => Some(4),
        321..=863 => Some(5),
        _ => None,
    }
}

/// The `k` coefficients of the degree-`k` Reed-Solomon generator polynomial
/// over GF(929), `∏ (x − 3ⁱ)` for `i = 1..k`, where `k` is the number of
/// error correction codewords of `level` (2–512). The coefficients run from
/// the constant term up to the `x^(k−1)` term; the leading `x^k` coefficient
/// is 1. Returns `None` for a level outside 0–8.
#[must_use]
pub fn generator_coefficients(level: u8) -> Option<Vec<u16>> {
    let degree = ec_codeword_count(level)?;
    let mut polynomial: Vec<u16> = vec![1];
    let mut root: u32 = 1;
    for _ in 0..degree {
        root = (root * 3) % 929;
        let mut next = vec![0u16; polynomial.len() + 1];
        for (index, &coefficient) in polynomial.iter().enumerate() {
            let product = (u32::from(coefficient) * root) % 929;
            next[index] = ((u32::from(next[index]) + 929 - product) % 929) as u16;
            next[index + 1] = ((u32::from(next[index + 1]) + u32::from(coefficient)) % 929) as u16;
        }
        polynomial = next;
    }
    polynomial.pop();
    Some(polynomial)
}

/// Computes the Reed-Solomon error correction codewords of `data` at `level`
/// (0–8), in the order they are transmitted after the data codewords.
///
/// # Errors
///
/// Returns a [`LossReport`] when `level` is outside 0–8 (`invalid-option`)
/// or a data codeword is not in 0–928 (`invalid-codeword`).
pub fn error_correction_codewords(data: &[u16], level: u8) -> Result<Vec<u16>, LossReport> {
    let coefficients = generator_coefficients(level).ok_or_else(|| {
        LossReport::loss(
            "invalid-option",
            format!("PDF417 error correction level must be 0-8, got {level}"),
        )
    })?;
    if let Some((index, &value)) = data
        .iter()
        .enumerate()
        .find(|&(_, &value)| value >= CODEWORD_COUNT)
    {
        return Err(LossReport::loss(
            "invalid-codeword",
            format!("data codeword {value} at position {index} is outside 0-928"),
        ));
    }
    let count = coefficients.len();
    let mut remainder = vec![0u16; count];
    for &data_codeword in data {
        let top = (u32::from(data_codeword) + u32::from(remainder[count - 1])) % 929;
        for index in (1..count).rev() {
            let product = (top * u32::from(coefficients[index])) % 929;
            let term = (929 - product) % 929;
            remainder[index] = ((u32::from(remainder[index - 1]) + term) % 929) as u16;
        }
        let product = (top * u32::from(coefficients[0])) % 929;
        remainder[0] = ((929 - product) % 929) as u16;
    }
    Ok(remainder
        .into_iter()
        .rev()
        .map(|value| if value == 0 { 0 } else { 929 - value })
        .collect())
}

/// The left and right row indicator codeword values of `row` in a symbol of
/// `rows` rows, `columns` data columns and error correction level
/// `ec_level` (ISO/IEC 15438 5.11). Returns `None` when the arguments are
/// outside the PDF417 limits or `row` is out of range.
///
/// * cluster 0 (`row mod 3 == 0`): left `30·⌊row/3⌋ + ⌊(rows−1)/3⌋`,
///   right `30·⌊row/3⌋ + columns − 1`;
/// * cluster 3 (`row mod 3 == 1`): left `30·⌊row/3⌋ + 3·ec + (rows−1) mod 3`,
///   right `30·⌊row/3⌋ + ⌊(rows−1)/3⌋`;
/// * cluster 6 (`row mod 3 == 2`): left `30·⌊row/3⌋ + columns − 1`,
///   right `30·⌊row/3⌋ + 3·ec + (rows−1) mod 3`.
#[must_use]
pub fn row_indicators(row: usize, rows: u8, columns: u8, ec_level: u8) -> Option<(u16, u16)> {
    if !(MIN_ROWS..=MAX_ROWS).contains(&rows)
        || !(MIN_COLUMNS..=MAX_COLUMNS).contains(&columns)
        || ec_level > MAX_ERROR_CORRECTION_LEVEL
        || row >= usize::from(rows)
    {
        return None;
    }
    let rows = usize::from(rows);
    let columns = usize::from(columns);
    let block = 30 * (row / 3);
    let row_count = (rows - 1) / 3;
    let level_and_offset = usize::from(ec_level) * 3 + (rows - 1) % 3;
    let column_count = columns - 1;
    let (left, right) = match row % 3 {
        0 => (block + row_count, block + column_count),
        1 => (block + level_and_offset, block + row_count),
        _ => (block + column_count, block + level_and_offset),
    };
    Some((left as u16, right as u16))
}

/// The encoding modes tracked by the high-level encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EncodingMode {
    Text,
    Byte,
    Numeric,
}

/// The Text Compaction sub-modes of the encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubMode {
    Alpha,
    Lower,
    Mixed,
    Punct,
}

/// The characters of the Mixed sub-mode (values 0–24); value 25 is the
/// Punctuation latch, 26 is space, 27 Lower latch, 28 Alpha latch and 29 the
/// Punctuation shift.
const MIXED_CHARS: &[u8] = b"0123456789&\r\t,:#-.$/+%*=^";
/// The characters of the Punctuation sub-mode (values 0–28); value 29 is the
/// Alpha latch.
const PUNCT_CHARS: &[u8] = b";<>@[\\]_`~!\r\t,:\n-.$/\"|*()?{}'";

/// Whether `byte` is in the PDF417 Text Compaction repertoire: tab, line
/// feed, carriage return and printable ASCII 32–126.
#[must_use]
pub fn is_text_byte(byte: u8) -> bool {
    matches!(byte, 9 | 10 | 13) || (32..=126).contains(&byte)
}

fn is_alpha_upper(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_uppercase()
}

fn is_alpha_lower(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_lowercase()
}

fn mixed_value(byte: u8) -> Option<u8> {
    MIXED_CHARS
        .iter()
        .position(|&candidate| candidate == byte)
        .map(|index| index as u8)
}

fn punct_value(byte: u8) -> Option<u8> {
    PUNCT_CHARS
        .iter()
        .position(|&candidate| candidate == byte)
        .map(|index| index as u8)
}

/// Encodes a run of text-repertoire bytes with Text Compaction, appending
/// the resulting codewords to `out` and returning the sub-mode the run ends
/// in.
fn encode_text(bytes: &[u8], out: &mut Vec<u16>, initial: SubMode) -> Result<SubMode, LossReport> {
    let mut values: Vec<u8> = Vec::with_capacity(bytes.len() + 2);
    let mut submode = initial;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match submode {
            SubMode::Alpha => {
                if is_alpha_upper(byte) {
                    values.push(if byte == b' ' { 26 } else { byte - b'A' });
                } else if is_alpha_lower(byte) {
                    submode = SubMode::Lower;
                    values.push(27);
                    continue;
                } else if mixed_value(byte).is_some() {
                    submode = SubMode::Mixed;
                    values.push(28);
                    continue;
                } else {
                    values.push(29);
                    values.push(punct_value(byte).ok_or_else(|| invalid_text_byte(byte))?);
                }
            }
            SubMode::Lower => {
                if is_alpha_lower(byte) {
                    values.push(if byte == b' ' { 26 } else { byte - b'a' });
                } else if is_alpha_upper(byte) {
                    values.push(27);
                    values.push(byte - b'A');
                } else if mixed_value(byte).is_some() {
                    submode = SubMode::Mixed;
                    values.push(28);
                    continue;
                } else {
                    values.push(29);
                    values.push(punct_value(byte).ok_or_else(|| invalid_text_byte(byte))?);
                }
            }
            SubMode::Mixed => {
                if byte == b' ' {
                    values.push(26);
                } else if let Some(value) = mixed_value(byte) {
                    values.push(value);
                } else if is_alpha_upper(byte) {
                    submode = SubMode::Alpha;
                    values.push(28);
                    continue;
                } else if is_alpha_lower(byte) {
                    submode = SubMode::Lower;
                    values.push(27);
                    continue;
                } else if index + 1 < bytes.len() && punct_value(bytes[index + 1]).is_some() {
                    submode = SubMode::Punct;
                    values.push(25);
                    continue;
                } else {
                    values.push(29);
                    values.push(punct_value(byte).ok_or_else(|| invalid_text_byte(byte))?);
                }
            }
            SubMode::Punct => {
                if let Some(value) = punct_value(byte) {
                    values.push(value);
                } else {
                    submode = SubMode::Alpha;
                    values.push(29);
                    continue;
                }
            }
        }
        index += 1;
    }
    let mut first = 0u16;
    for (position, &value) in values.iter().enumerate() {
        let value = u16::from(value);
        if position % 2 == 1 {
            out.push(first * 30 + value);
        } else {
            first = value;
        }
    }
    if values.len() % 2 == 1 {
        out.push(first * 30 + 29);
        if submode == SubMode::Punct {
            submode = SubMode::Alpha;
        }
    }
    Ok(submode)
}

fn invalid_text_byte(byte: u8) -> LossReport {
    LossReport::loss(
        "invalid-character",
        format!("byte 0x{byte:02X} is outside the PDF417 text compaction repertoire"),
    )
}

/// Encodes `bytes` with Byte Compaction, appending the latch/shift and the
/// codewords to `out`.
fn encode_binary(bytes: &[u8], out: &mut Vec<u16>, start_mode: EncodingMode) {
    if bytes.len() == 1 && start_mode == EncodingMode::Text {
        out.push(BYTE_SHIFT);
    } else if bytes.len() % 6 == 0 {
        out.push(BYTE_LATCH_MULTIPLE_OF_SIX);
    } else {
        out.push(BYTE_LATCH);
    }
    let mut index = 0;
    while bytes.len() - index >= 6 {
        let mut value = 0u64;
        for &byte in &bytes[index..index + 6] {
            value = (value << 8) | u64::from(byte);
        }
        let mut group = [0u16; 5];
        for slot in &mut group {
            *slot = (value % 900) as u16;
            value /= 900;
        }
        for &codeword in group.iter().rev() {
            out.push(codeword);
        }
        index += 6;
    }
    for &byte in &bytes[index..] {
        out.push(u16::from(byte));
    }
}

/// Encodes ASCII digits with Numeric Compaction (groups of up to 44 digits,
/// each prefixed with the leading `1` sentinel and written in base 900),
/// appending the codewords to `out`.
fn encode_numeric(bytes: &[u8], out: &mut Vec<u16>) {
    for chunk in bytes.chunks(44) {
        let mut number: Vec<u16> = vec![1];
        for &digit in chunk {
            let mut carry = u32::from(digit - b'0');
            for limb in &mut number {
                let value = u32::from(*limb) * 10 + carry;
                *limb = (value % 900) as u16;
                carry = value / 900;
            }
            while carry > 0 {
                number.push((carry % 900) as u16);
                carry /= 900;
            }
        }
        for &codeword in number.iter().rev() {
            out.push(codeword);
        }
    }
}

fn consecutive_digit_count(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count()
}

fn consecutive_text_count(bytes: &[u8], start: usize) -> usize {
    let mut index = start;
    while index < bytes.len() {
        let mut numeric = 0;
        while numeric < 13 && index < bytes.len() && bytes[index].is_ascii_digit() {
            numeric += 1;
            index += 1;
        }
        if numeric >= 13 {
            return index - start - numeric;
        }
        if numeric > 0 {
            continue;
        }
        if !is_text_byte(bytes[index]) {
            break;
        }
        index += 1;
    }
    index - start
}

fn consecutive_binary_count(bytes: &[u8], start: usize) -> usize {
    let mut index = start;
    while index < bytes.len() {
        let mut numeric = 0;
        let mut cursor = index;
        while numeric < 13 && cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            numeric += 1;
            cursor = index + numeric;
            if cursor >= bytes.len() {
                break;
            }
        }
        if numeric >= 13 {
            return index - start;
        }
        index += 1;
    }
    index - start
}

fn encode_auto(bytes: &[u8], out: &mut Vec<u16>) -> Result<(), LossReport> {
    let mut position = 0;
    let mut mode = EncodingMode::Text;
    let mut text_submode = SubMode::Alpha;
    while position < bytes.len() {
        let digits = consecutive_digit_count(bytes, position);
        if digits >= 13 {
            out.push(NUMERIC_LATCH);
            mode = EncodingMode::Numeric;
            text_submode = SubMode::Alpha;
            encode_numeric(&bytes[position..position + digits], out);
            position += digits;
            continue;
        }
        let text = consecutive_text_count(bytes, position);
        if text >= 5 || digits == bytes.len() {
            if mode != EncodingMode::Text {
                out.push(TEXT_LATCH);
                mode = EncodingMode::Text;
                text_submode = SubMode::Alpha;
            }
            text_submode = encode_text(&bytes[position..position + text], out, text_submode)?;
            position += text;
            continue;
        }
        let mut binary = consecutive_binary_count(bytes, position);
        if binary == 0 {
            binary = 1;
        }
        let piece = &bytes[position..position + binary];
        if piece.len() == 1 && mode == EncodingMode::Text {
            out.push(BYTE_SHIFT);
            out.push(u16::from(piece[0]));
        } else {
            encode_binary(piece, out, mode);
            mode = EncodingMode::Byte;
            text_submode = SubMode::Alpha;
        }
        position += binary;
    }
    Ok(())
}

/// Performs PDF417 high-level encoding of `data` into data codewords
/// (excluding the symbol length descriptor, the padding codewords and the
/// error correction codewords).
///
/// In [`Compaction::Auto`] the data is segmented as ISO/IEC 15438 Annex P
/// recommends: a numeric run of 13 or more digits is encoded in Numeric
/// Compaction, a text run of five or more characters (or a payload that is
/// all digits shorter than 13) in Text Compaction, and everything else in
/// Byte Compaction; a single byte between text segments uses the 913 shift.
/// In [`Compaction::Byte`] the bytes are encoded as given (the UTF-8 bytes
/// of a string when called through [`Pdf417::encode`]).
///
/// # Errors
///
/// Returns a [`LossReport`] when `data` is empty (`empty-data`) or holds a
/// byte outside the repertoire of a forced compaction mode
/// (`invalid-character`).
pub fn high_level_codewords(data: &[u8], compaction: Compaction) -> Result<Vec<u16>, LossReport> {
    if data.is_empty() {
        return Err(LossReport::loss(
            "empty-data",
            "PDF417 needs at least one byte of data",
        ));
    }
    let mut out = Vec::new();
    match compaction {
        Compaction::Auto => encode_auto(data, &mut out)?,
        Compaction::Text => {
            if let Some((index, &byte)) = data
                .iter()
                .enumerate()
                .find(|&(_, &byte)| !is_text_byte(byte))
            {
                return Err(LossReport::loss(
                    "invalid-character",
                    format!(
                        "byte 0x{byte:02X} at position {index} is outside the PDF417 text compaction repertoire (tab, line feed, carriage return and printable ASCII 32-126)"
                    ),
                ));
            }
            encode_text(data, &mut out, SubMode::Alpha)?;
        }
        Compaction::Byte => encode_binary(data, &mut out, EncodingMode::Byte),
        Compaction::Numeric => {
            if let Some((index, &byte)) = data
                .iter()
                .enumerate()
                .find(|&(_, &byte)| !byte.is_ascii_digit())
            {
                return Err(LossReport::loss(
                    "invalid-character",
                    format!(
                        "byte 0x{byte:02X} at position {index} is not an ASCII digit for PDF417 numeric compaction"
                    ),
                ));
            }
            out.push(NUMERIC_LATCH);
            encode_numeric(data, &mut out);
        }
    }
    Ok(out)
}

/// The Text Compaction decoder sub-mode, including the two one-symbol shifts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecodeSubMode {
    Alpha,
    Lower,
    Mixed,
    Punct,
    AlphaShift,
    PunctShift,
}

/// The Text Compaction decoder state: the active sub-mode, the sub-mode a
/// shift returns to and the latched sub-mode.
struct TextDecoder {
    sub_mode: DecodeSubMode,
    prior_to_shift: DecodeSubMode,
    latched_mode: DecodeSubMode,
}

impl TextDecoder {
    fn new() -> Self {
        TextDecoder {
            sub_mode: DecodeSubMode::Alpha,
            prior_to_shift: DecodeSubMode::Alpha,
            latched_mode: DecodeSubMode::Alpha,
        }
    }

    fn latch_alpha(&mut self) {
        self.sub_mode = DecodeSubMode::Alpha;
        self.latched_mode = DecodeSubMode::Alpha;
    }

    fn feed_byte(&mut self, byte: u8, out: &mut Vec<u8>) {
        if matches!(
            self.sub_mode,
            DecodeSubMode::AlphaShift | DecodeSubMode::PunctShift
        ) {
            self.sub_mode = self.prior_to_shift;
        }
        out.push(byte);
    }

    #[allow(clippy::too_many_lines)]
    fn feed_symbol(&mut self, value: u8, out: &mut Vec<u8>) {
        match self.sub_mode {
            DecodeSubMode::Alpha => {
                if value < 26 {
                    out.push(b'A' + value);
                } else {
                    match value {
                        26 => out.push(b' '),
                        27 => {
                            self.sub_mode = DecodeSubMode::Lower;
                            self.latched_mode = DecodeSubMode::Lower;
                        }
                        28 => {
                            self.sub_mode = DecodeSubMode::Mixed;
                            self.latched_mode = DecodeSubMode::Mixed;
                        }
                        29 => {
                            self.prior_to_shift = self.sub_mode;
                            self.sub_mode = DecodeSubMode::PunctShift;
                        }
                        _ => {}
                    }
                }
            }
            DecodeSubMode::Lower => {
                if value < 26 {
                    out.push(b'a' + value);
                } else {
                    match value {
                        26 => out.push(b' '),
                        27 => {
                            self.prior_to_shift = self.sub_mode;
                            self.sub_mode = DecodeSubMode::AlphaShift;
                        }
                        28 => {
                            self.sub_mode = DecodeSubMode::Mixed;
                            self.latched_mode = DecodeSubMode::Mixed;
                        }
                        29 => {
                            self.prior_to_shift = self.sub_mode;
                            self.sub_mode = DecodeSubMode::PunctShift;
                        }
                        _ => {}
                    }
                }
            }
            DecodeSubMode::Mixed => {
                if value < 25 {
                    out.push(MIXED_CHARS[usize::from(value)]);
                } else {
                    match value {
                        25 => {
                            self.sub_mode = DecodeSubMode::Punct;
                            self.latched_mode = DecodeSubMode::Punct;
                        }
                        26 => out.push(b' '),
                        27 => {
                            self.sub_mode = DecodeSubMode::Lower;
                            self.latched_mode = DecodeSubMode::Lower;
                        }
                        28 => {
                            self.sub_mode = DecodeSubMode::Alpha;
                            self.latched_mode = DecodeSubMode::Alpha;
                        }
                        29 => {
                            self.prior_to_shift = self.sub_mode;
                            self.sub_mode = DecodeSubMode::PunctShift;
                        }
                        _ => {}
                    }
                }
            }
            DecodeSubMode::Punct => match value {
                0..=28 => out.push(PUNCT_CHARS[usize::from(value)]),
                29 => {
                    self.sub_mode = DecodeSubMode::Alpha;
                    self.latched_mode = DecodeSubMode::Alpha;
                }
                _ => {}
            },
            DecodeSubMode::AlphaShift => {
                self.sub_mode = self.prior_to_shift;
                match value {
                    0..=25 => out.push(b'A' + value),
                    26 => out.push(b' '),
                    _ => {}
                }
            }
            DecodeSubMode::PunctShift => {
                self.sub_mode = self.prior_to_shift;
                match value {
                    0..=28 => out.push(PUNCT_CHARS[usize::from(value)]),
                    29 => {
                        self.sub_mode = DecodeSubMode::Alpha;
                        self.latched_mode = DecodeSubMode::Alpha;
                    }
                    _ => {}
                }
            }
        }
    }
}

fn decode_byte_compaction(
    codewords: &[u16],
    mut index: usize,
    latch: u16,
    out: &mut Vec<u8>,
) -> Result<usize, LossReport> {
    loop {
        if index >= codewords.len() || codewords[index] >= TEXT_LATCH {
            break;
        }
        let start = index;
        let mut value = 0u64;
        let mut count = 0usize;
        while count < 5 && index < codewords.len() && codewords[index] < TEXT_LATCH {
            value = value * 900 + u64::from(codewords[index]);
            index += 1;
            count += 1;
        }
        let next_is_data = index < codewords.len() && codewords[index] < TEXT_LATCH;
        if count == 5 && (latch == BYTE_LATCH_MULTIPLE_OF_SIX || next_is_data) {
            if value >= 1u64 << 48 {
                return Err(LossReport::loss(
                    "invalid-byte",
                    "a PDF417 byte compaction group decodes beyond six bytes",
                ));
            }
            for shift in (0..6).rev() {
                out.push((value >> (shift * 8)) as u8);
            }
        } else {
            index = start;
            while index < codewords.len() && codewords[index] < TEXT_LATCH {
                let code = codewords[index];
                if code > 255 {
                    return Err(LossReport::loss(
                        "invalid-byte",
                        format!("PDF417 codeword {code} is not a single byte"),
                    ));
                }
                out.push(code as u8);
                index += 1;
            }
            break;
        }
    }
    Ok(index)
}

fn decode_numeric_group(group: &[u16], out: &mut Vec<u8>) -> Result<(), LossReport> {
    if group.is_empty() {
        return Ok(());
    }
    let mut decimal: Vec<u8> = vec![0];
    for &codeword in group {
        let mut carry = u32::from(codeword);
        for digit in &mut decimal {
            let value = u32::from(*digit) * 900 + carry;
            *digit = (value % 10) as u8;
            carry = value / 10;
        }
        while carry > 0 {
            decimal.push((carry % 10) as u8);
            carry /= 10;
        }
    }
    while decimal.len() > 1 && decimal.last() == Some(&0) {
        decimal.pop();
    }
    if decimal.len() == 1 && decimal[0] == 0 {
        return Err(LossReport::loss(
            "invalid-numeric",
            "a PDF417 numeric compaction group is missing its leading 1 sentinel",
        ));
    }
    if *decimal.last().unwrap_or(&0) != 1 {
        return Err(LossReport::loss(
            "invalid-numeric",
            "a PDF417 numeric compaction group does not start with the digit 1",
        ));
    }
    let digits = &decimal[..decimal.len() - 1];
    if digits.len() > 44 {
        return Err(LossReport::loss(
            "invalid-numeric",
            format!(
                "a PDF417 numeric compaction group carries {} digits, more than 44",
                digits.len()
            ),
        ));
    }
    for digit in digits.iter().rev() {
        out.push(b'0' + *digit);
    }
    Ok(())
}

fn decode_numeric_compaction(
    codewords: &[u16],
    mut index: usize,
    out: &mut Vec<u8>,
) -> Result<usize, LossReport> {
    let mut group: Vec<u16> = Vec::with_capacity(15);
    while index < codewords.len() {
        let code = codewords[index];
        if code < TEXT_LATCH {
            group.push(code);
            index += 1;
            if group.len() == 15 {
                decode_numeric_group(&group, out)?;
                group.clear();
            }
        } else if code == NUMERIC_LATCH {
            if !group.is_empty() {
                decode_numeric_group(&group, out)?;
                group.clear();
            }
            index += 1;
        } else {
            break;
        }
    }
    if !group.is_empty() {
        decode_numeric_group(&group, out)?;
    }
    Ok(index)
}

/// Decodes PDF417 data codewords (the compaction stream, without the symbol
/// length descriptor, padding codewords or error correction codewords) into
/// the payload bytes.
///
/// # Errors
///
/// Returns a [`LossReport`] when the stream holds an unsupported function
/// codeword such as an ECI or macro control block (`unsupported-symbol`), a
/// malformed byte shift (`shift`), an invalid byte compaction group
/// (`invalid-byte`) or an invalid numeric compaction group
/// (`invalid-numeric`).
pub fn decode_high_level(codewords: &[u16]) -> Result<Vec<u8>, LossReport> {
    let mut out = Vec::new();
    let mut text = TextDecoder::new();
    let mut index = 0;
    while index < codewords.len() {
        let codeword = codewords[index];
        if codeword < TEXT_LATCH {
            text.feed_symbol((codeword / 30) as u8, &mut out);
            text.feed_symbol((codeword % 30) as u8, &mut out);
            index += 1;
            continue;
        }
        match codeword {
            TEXT_LATCH => {
                text.latch_alpha();
                index += 1;
            }
            BYTE_SHIFT => {
                let Some(&byte) = codewords.get(index + 1) else {
                    return Err(LossReport::loss(
                        "shift",
                        "the PDF417 byte shift (913) is not followed by a codeword",
                    ));
                };
                if byte > 255 {
                    return Err(LossReport::loss(
                        "shift",
                        format!("the PDF417 byte shift (913) is followed by codeword {byte}, not a byte"),
                    ));
                }
                text.feed_byte(byte as u8, &mut out);
                index += 2;
            }
            BYTE_LATCH | BYTE_LATCH_MULTIPLE_OF_SIX => {
                index = decode_byte_compaction(codewords, index + 1, codeword, &mut out)?;
                text.latch_alpha();
            }
            NUMERIC_LATCH => {
                index = decode_numeric_compaction(codewords, index + 1, &mut out)?;
                text.latch_alpha();
            }
            other => {
                return Err(LossReport::loss(
                    "unsupported-symbol",
                    format!(
                        "PDF417 codeword {other} is an ECI, macro or control codeword the model does not carry"
                    ),
                ))
            }
        }
    }
    Ok(out)
}

/// An encoded PDF417 symbol: the payload, the resolved dimensions and error
/// correction level, the codeword streams and the module matrix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pdf417 {
    data: String,
    columns: u8,
    rows: u8,
    ec_level: u8,
    source_codewords: Vec<u16>,
    data_codewords: Vec<u16>,
    ec_codewords: Vec<u16>,
    matrix: Vec<Vec<bool>>,
}

impl Pdf417 {
    /// Encodes `data` with the default options: automatic compaction, the
    /// Annex E recommended minimum error correction level and automatic
    /// dimensions.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when `data` is empty (`empty-data`) or when
    /// the payload does not fit a PDF417 symbol (`invalid-length`, for
    /// example a payload with more than 863 data codewords and no explicit
    /// error correction level).
    pub fn encode(data: &str) -> Result<Self, LossReport> {
        Self::encode_with(data, &Pdf417Options::default())
    }

    /// Encodes `data` with explicit [`Pdf417Options`].
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when `data` is empty (`empty-data`), when
    /// the payload is outside a forced compaction mode's repertoire
    /// (`invalid-character`), when an option is outside its range
    /// (`invalid-option`), when the requested dimensions cannot hold the
    /// codewords or exceed 928 codewords (`invalid-dimensions`), or when the
    /// payload is too long for any PDF417 symbol (`invalid-length`).
    pub fn encode_with(data: &str, options: &Pdf417Options) -> Result<Self, LossReport> {
        if data.is_empty() {
            return Err(LossReport::loss(
                "empty-data",
                "PDF417 needs at least one character of data",
            ));
        }
        validate_options(options)?;
        let source = high_level_codewords(data.as_bytes(), options.compaction)?;
        let ec_level = match options.ec_level {
            Some(level) => level,
            None => recommended_error_correction_level(source.len()).ok_or_else(|| {
                LossReport::loss(
                    "invalid-length",
                    format!(
                        "ISO/IEC 15438 Annex E gives no recommended error correction level for {} data codewords; set ec_level explicitly",
                        source.len()
                    ),
                )
            })?,
        };
        let ec_count = ec_codeword_count(ec_level).ok_or_else(|| {
            LossReport::loss(
                "invalid-option",
                format!("PDF417 error correction level must be 0-8, got {ec_level}"),
            )
        })?;
        let required = source.len() + 1 + ec_count;
        if required > MAX_CODEWORDS {
            return Err(LossReport::loss(
                "invalid-length",
                format!(
                    "the payload needs {required} codewords (data, padding and error correction); a PDF417 symbol holds at most {MAX_CODEWORDS}"
                ),
            ));
        }
        let (columns, rows) = choose_dimensions(required, options)?;
        let total = usize::from(columns) * usize::from(rows);
        let data_region = total - ec_count;
        let mut data_codewords = Vec::with_capacity(data_region);
        data_codewords.push(data_region as u16);
        data_codewords.extend_from_slice(&source);
        data_codewords.resize(data_region, PAD_CODEWORD);
        let ec_codewords = error_correction_codewords(&data_codewords, ec_level)?;
        let matrix = build_matrix(columns, rows, ec_level, &data_codewords, &ec_codewords);
        Ok(Pdf417 {
            data: data.to_string(),
            columns,
            rows,
            ec_level,
            source_codewords: source,
            data_codewords,
            ec_codewords,
            matrix,
        })
    }

    /// The payload the symbol was encoded from.
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }

    /// The number of data columns (1–30).
    #[must_use]
    pub fn columns(&self) -> u8 {
        self.columns
    }

    /// The number of rows (3–90).
    #[must_use]
    pub fn rows(&self) -> u8 {
        self.rows
    }

    /// The error correction level (0–8).
    #[must_use]
    pub fn ec_level(&self) -> u8 {
        self.ec_level
    }

    /// The number of error correction codewords (2–512).
    #[must_use]
    pub fn ec_codeword_count(&self) -> usize {
        self.ec_codewords.len()
    }

    /// The high-level compaction codewords, before the symbol length
    /// descriptor, padding and error correction codewords.
    #[must_use]
    pub fn source_codewords(&self) -> &[u16] {
        &self.source_codewords
    }

    /// The data codewords of the symbol: the symbol length descriptor, the
    /// source codewords and the pad codewords (900).
    #[must_use]
    pub fn data_codewords(&self) -> &[u16] {
        &self.data_codewords
    }

    /// The Reed-Solomon error correction codewords.
    #[must_use]
    pub fn ec_codewords(&self) -> &[u16] {
        &self.ec_codewords
    }

    /// All codewords of the symbol in transmission order: the data
    /// codewords followed by the error correction codewords (one row of
    /// `columns` codewords per matrix row).
    #[must_use]
    pub fn codewords(&self) -> Vec<u16> {
        let mut codewords = Vec::with_capacity(self.data_codewords.len() + self.ec_codewords.len());
        codewords.extend_from_slice(&self.data_codewords);
        codewords.extend_from_slice(&self.ec_codewords);
        codewords
    }

    /// The width of one row in modules (17·columns + 69), without the quiet
    /// zones.
    #[must_use]
    pub fn row_width(&self) -> usize {
        row_width(self.columns)
    }

    /// The symbol width in modules, without the quiet zones (the row width).
    #[must_use]
    pub fn width(&self) -> usize {
        self.row_width()
    }

    /// The symbol height in rows.
    #[must_use]
    pub fn height(&self) -> usize {
        usize::from(self.rows)
    }

    /// The left and right row indicator codeword values of `row`.
    #[must_use]
    pub fn row_indicators(&self, row: usize) -> Option<(u16, u16)> {
        row_indicators(row, self.rows, self.columns, self.ec_level)
    }

    /// The module matrix, one entry per row, each row `row_width()` modules
    /// wide (`true` dark), from row 0 to row `rows() - 1`.
    #[must_use]
    pub fn matrix(&self) -> &[Vec<bool>] {
        &self.matrix
    }

    /// The module row of `row`, or `None` when out of range.
    #[must_use]
    pub fn row_modules(&self, row: usize) -> Option<&[bool]> {
        self.matrix.get(row).map(Vec::as_slice)
    }

    /// The module matrix flattened row-major (`rows · row_width` modules,
    /// `true` dark), without the quiet zone.
    #[must_use]
    pub fn modules(&self) -> Vec<bool> {
        self.matrix.iter().flatten().copied().collect()
    }

    /// The module matrix flattened row-major as a `1`/`0` string (`1` dark).
    #[must_use]
    pub fn to_module_string(&self) -> String {
        module_string(&self.modules())
    }

    /// The module matrix as a `1`/`0` string with one line per row (`1`
    /// dark), rows in order from row 0.
    #[must_use]
    pub fn to_matrix_string(&self) -> String {
        self.matrix
            .iter()
            .map(|row| module_string(row))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The quiet zone a PDF417 symbol requires on each side.
    #[must_use]
    pub fn quiet_zone(&self) -> QuietZone {
        QUIET_ZONE
    }
}

fn validate_options(options: &Pdf417Options) -> Result<(), LossReport> {
    if let Some(level) = options.ec_level {
        if level > MAX_ERROR_CORRECTION_LEVEL {
            return Err(LossReport::loss(
                "invalid-option",
                format!("PDF417 error correction level must be 0-8, got {level}"),
            ));
        }
    }
    if let Some(columns) = options.columns {
        if !(MIN_COLUMNS..=MAX_COLUMNS).contains(&columns) {
            return Err(LossReport::loss(
                "invalid-option",
                format!("PDF417 columns must be 1-30, got {columns}"),
            ));
        }
    }
    if let Some(rows) = options.rows {
        if !(MIN_ROWS..=MAX_ROWS).contains(&rows) {
            return Err(LossReport::loss(
                "invalid-option",
                format!("PDF417 rows must be 3-90, got {rows}"),
            ));
        }
    }
    Ok(())
}

/// Chooses the symbol dimensions for `required` codewords (symbol length
/// descriptor, data and error correction).
fn choose_dimensions(required: usize, options: &Pdf417Options) -> Result<(u8, u8), LossReport> {
    let max_codewords = MAX_CODEWORDS;
    match (options.columns, options.rows) {
        (Some(columns), Some(rows)) => {
            let capacity = usize::from(columns) * usize::from(rows);
            if capacity > max_codewords {
                return Err(LossReport::loss(
                    "invalid-dimensions",
                    format!(
                        "a PDF417 symbol holds at most {max_codewords} codewords, not {columns} columns x {rows} rows = {capacity}"
                    ),
                ));
            }
            if capacity < required {
                return Err(LossReport::loss(
                    "invalid-dimensions",
                    format!(
                        "{columns} columns x {rows} rows holds {capacity} codewords, short of the {required} required"
                    ),
                ));
            }
            Ok((columns, rows))
        }
        (Some(columns), None) => {
            let columns_usize = usize::from(columns);
            let rows = required.div_ceil(columns_usize).max(usize::from(MIN_ROWS));
            let capacity = columns_usize * rows;
            if rows > usize::from(MAX_ROWS) || capacity > max_codewords {
                return Err(LossReport::loss(
                    "invalid-dimensions",
                    format!(
                        "{columns} columns cannot hold {required} codewords: {rows} rows would exceed the PDF417 limits"
                    ),
                ));
            }
            Ok((columns, rows as u8))
        }
        (None, Some(rows)) => {
            let rows_usize = usize::from(rows);
            let columns = required.div_ceil(rows_usize).max(usize::from(MIN_COLUMNS));
            let capacity = columns * rows_usize;
            if columns > usize::from(MAX_COLUMNS) || capacity > max_codewords {
                return Err(LossReport::loss(
                    "invalid-dimensions",
                    format!(
                        "{rows} rows cannot hold {required} codewords: {columns} columns would exceed the PDF417 limits"
                    ),
                ));
            }
            Ok((columns as u8, rows))
        }
        (None, None) => {
            let mut columns = (((required as f64 - 1.0) / 3.0).sqrt().round() as usize)
                .clamp(usize::from(MIN_COLUMNS), usize::from(MAX_COLUMNS));
            let mut rows = required.div_ceil(columns).max(usize::from(MIN_ROWS));
            while rows > usize::from(MAX_ROWS) && columns < usize::from(MAX_COLUMNS) {
                columns += 1;
                rows = required.div_ceil(columns).max(usize::from(MIN_ROWS));
            }
            while rows >= usize::from(MIN_ROWS)
                && columns < usize::from(MAX_COLUMNS)
                && columns * rows > max_codewords
            {
                columns += 1;
                rows = required.div_ceil(columns).max(usize::from(MIN_ROWS));
            }
            let capacity = columns * rows;
            if rows > usize::from(MAX_ROWS)
                || columns > usize::from(MAX_COLUMNS)
                || capacity > max_codewords
                || capacity < required
                || rows < usize::from(MIN_ROWS)
            {
                return Err(LossReport::loss(
                    "invalid-dimensions",
                    format!(
                        "cannot fit {required} codewords in a PDF417 symbol (best layout {columns} columns x {rows} rows)"
                    ),
                ));
            }
            Ok((columns as u8, rows as u8))
        }
    }
}

fn push_pattern(out: &mut Vec<bool>, bits: u32, len: usize) {
    out.extend(bits_to_modules(bits, len));
}

fn push_codeword(out: &mut Vec<bool>, cluster: u8, value: u16) {
    let pattern = codeword_pattern(cluster, value)
        .unwrap_or_else(|| panic!("codeword {value} has no pattern in cluster {cluster}"));
    push_pattern(out, pattern, CODEWORD_MODULES);
}

/// Builds the module matrix of a symbol from its full codeword sequence
/// (data codewords followed by error correction codewords).
fn build_matrix(
    columns: u8,
    rows: u8,
    ec_level: u8,
    data_codewords: &[u16],
    ec_codewords: &[u16],
) -> Vec<Vec<bool>> {
    let mut codewords = Vec::with_capacity(data_codewords.len() + ec_codewords.len());
    codewords.extend_from_slice(data_codewords);
    codewords.extend_from_slice(ec_codewords);
    let columns_usize = usize::from(columns);
    let mut matrix = Vec::with_capacity(usize::from(rows));
    for row_index in 0..usize::from(rows) {
        let cluster = CLUSTER_NUMBERS[row_index % CLUSTER_COUNT];
        let (left, right) = row_indicators(row_index, rows, columns, ec_level)
            .expect("row indicators exist for a valid PDF417 layout");
        let mut row = Vec::with_capacity(row_width(columns));
        push_pattern(&mut row, START_PATTERN, START_PATTERN_MODULES);
        push_codeword(&mut row, cluster, left);
        let base = row_index * columns_usize;
        for &codeword in &codewords[base..base + columns_usize] {
            push_codeword(&mut row, cluster, codeword);
        }
        push_codeword(&mut row, cluster, right);
        push_pattern(&mut row, STOP_PATTERN, STOP_PATTERN_MODULES);
        debug_assert_eq!(row.len(), row_width(columns));
        matrix.push(row);
    }
    matrix
}

impl ToBars for Pdf417 {
    fn to_bars(&self) -> Result<Bars, LossReport> {
        Bars::new_stacked(
            Symbology::Pdf417,
            self.data.clone(),
            usize::from(self.rows),
            self.modules(),
            QUIET_ZONE,
            Some(Checksum::new(
                ChecksumAlgorithm::ReedSolomon,
                u16::from(self.ec_level),
            )),
        )
    }
}

impl FromBars for Pdf417 {
    #[allow(clippy::too_many_lines)]
    fn from_bars(bars: &Bars) -> Result<Self, LossReport> {
        if bars.symbology != Symbology::Pdf417 {
            return Err(LossReport::loss(
                "symbology",
                format!(
                    "a {} symbol cannot be read as PDF417",
                    bars.symbology.title()
                ),
            ));
        }
        if !bars.quiet_zone.covers(QUIET_ZONE) {
            return Err(LossReport::loss(
                "quiet-zone",
                format!(
                    "PDF417 needs a quiet zone of at least {} modules on each side, got {}/{}",
                    QUIET_ZONE.left, bars.quiet_zone.left, bars.quiet_zone.right
                ),
            ));
        }
        if bars.checksum.map(|check| check.algorithm) != Some(ChecksumAlgorithm::ReedSolomon) {
            return Err(LossReport::loss(
                "checksum-algorithm",
                format!(
                    "PDF417 carries a Reed-Solomon checksum record, got {}",
                    bars.checksum.map_or("no checksum".to_string(), |check| {
                        check.algorithm.name().to_string()
                    })
                ),
            ));
        }
        let rows = bars.rows;
        if !(usize::from(MIN_ROWS)..=usize::from(MAX_ROWS)).contains(&rows) {
            return Err(LossReport::loss(
                "invalid-rows",
                format!("a PDF417 symbol has {MIN_ROWS} to {MAX_ROWS} rows, got {rows}"),
            ));
        }
        let rows_u8 = rows as u8;
        if bars.modules.is_empty() || bars.modules.len() % rows != 0 {
            return Err(LossReport::loss(
                "invalid-rows",
                format!(
                    "a module matrix of {} modules does not divide into {rows} rows",
                    bars.modules.len()
                ),
            ));
        }
        let width = bars.modules.len() / rows;
        if width < row_width(MIN_COLUMNS)
            || width > row_width(MAX_COLUMNS)
            || (width - row_width(MIN_COLUMNS)) % CODEWORD_MODULES != 0
        {
            return Err(LossReport::loss(
                "invalid-length",
                format!(
                    "a PDF417 row is 17·columns + 69 modules for 1-30 columns, not {width} modules"
                ),
            ));
        }
        let columns = ((width - row_width(MIN_COLUMNS)) / CODEWORD_MODULES) as u8 + MIN_COLUMNS;
        let total = rows * usize::from(columns);
        if total > MAX_CODEWORDS {
            return Err(LossReport::loss(
                "invalid-dimensions",
                format!(
                    "a PDF417 symbol holds at most {MAX_CODEWORDS} codewords, not {columns} columns x {rows} rows = {total}"
                ),
            ));
        }
        let start = start_modules();
        let stop = stop_modules();
        let mut codewords: Vec<u16> = Vec::with_capacity(total);
        let mut ec_level: Option<u8> = None;
        for row_index in 0..rows {
            let row = &bars.modules[row_index * width..(row_index + 1) * width];
            if row[..START_PATTERN_MODULES] != start[..] {
                return Err(LossReport::loss(
                    "start-symbol",
                    format!("PDF417 row {row_index} does not start with the start pattern"),
                ));
            }
            if row[width - STOP_PATTERN_MODULES..] != stop[..] {
                return Err(LossReport::loss(
                    "stop-symbol",
                    format!("PDF417 row {row_index} does not end with the stop pattern"),
                ));
            }
            let cluster = CLUSTER_NUMBERS[row_index % CLUSTER_COUNT];
            let read = |offset: usize, what: &str| -> Result<u16, LossReport> {
                let pattern = modules_to_bits(&row[offset..offset + CODEWORD_MODULES]);
                codeword_value(cluster, pattern).ok_or_else(|| {
                    LossReport::loss(
                        "invalid-codeword",
                        format!(
                            "PDF417 row {row_index} {what} has module pattern {} which is not a cluster {cluster} codeword",
                            module_string(&row[offset..offset + CODEWORD_MODULES])
                        ),
                    )
                })
            };
            let left = read(CODEWORD_MODULES, "left row indicator")?;
            let right_offset = CODEWORD_MODULES * (columns as usize + 2);
            let right = read(right_offset, "right row indicator")?;
            match row_index % 3 {
                0 => {
                    let (expected_left, expected_right) =
                        row_indicators(row_index, rows_u8, columns, 0)
                            .expect("row indicator arguments are in range");
                    if left != expected_left || right != expected_right {
                        return Err(LossReport::loss(
                            "row-indicator",
                            format!(
                                "PDF417 row {row_index} carries row indicators ({left}, {right}); expected ({expected_left}, {expected_right}) for {rows} rows and {columns} columns"
                            ),
                        ));
                    }
                }
                1 => {
                    let base = 30 * (row_index / 3) + (rows - 1) % 3;
                    let left_usize = usize::from(left);
                    if left_usize < base || (left_usize - base) % 3 != 0 {
                        return Err(LossReport::loss(
                            "row-indicator",
                            format!(
                                "PDF417 row {row_index} left row indicator {left} is not a row indicator for {rows} rows and error correction level 0-8"
                            ),
                        ));
                    }
                    let level = (left_usize - base) / 3;
                    if level > usize::from(MAX_ERROR_CORRECTION_LEVEL) {
                        return Err(LossReport::loss(
                            "row-indicator",
                            format!(
                                "PDF417 row {row_index} carries error correction level {level}, beyond 0-8"
                            ),
                        ));
                    }
                    let level = level as u8;
                    if let Some(previous) = ec_level {
                        if previous != level {
                            return Err(LossReport::loss(
                                "row-indicator",
                                format!(
                                    "PDF417 row {row_index} carries error correction level {level}, row indicators disagree on level {previous}"
                                ),
                            ));
                        }
                    } else {
                        ec_level = Some(level);
                    }
                    let (expected_left, expected_right) =
                        row_indicators(row_index, rows_u8, columns, level)
                            .expect("row indicator arguments are in range");
                    if left != expected_left || right != expected_right {
                        return Err(LossReport::loss(
                            "row-indicator",
                            format!(
                                "PDF417 row {row_index} carries row indicators ({left}, {right}); expected ({expected_left}, {expected_right}) for {rows} rows, {columns} columns and error correction level {level}"
                            ),
                        ));
                    }
                }
                _ => {
                    let level = ec_level.ok_or_else(|| {
                        LossReport::loss(
                            "row-indicator",
                            "the PDF417 row indicators do not carry an error correction level",
                        )
                    })?;
                    let (expected_left, expected_right) =
                        row_indicators(row_index, rows_u8, columns, level)
                            .expect("row indicator arguments are in range");
                    if left != expected_left || right != expected_right {
                        return Err(LossReport::loss(
                            "row-indicator",
                            format!(
                                "PDF417 row {row_index} carries row indicators ({left}, {right}); expected ({expected_left}, {expected_right}) for {rows} rows, {columns} columns and error correction level {level}"
                            ),
                        ));
                    }
                }
            }
            for column in 0..usize::from(columns) {
                let offset = CODEWORD_MODULES * (column + 2);
                codewords.push(read(offset, &format!("data codeword {column}"))?);
            }
        }
        let ec_level = ec_level.ok_or_else(|| {
            LossReport::loss(
                "row-indicator",
                "the PDF417 row indicators do not carry an error correction level",
            )
        })?;
        let ec_count = ec_codeword_count(ec_level).expect("error correction level is 0-8");
        if total < ec_count + 2 {
            return Err(LossReport::loss(
                "invalid-length",
                format!(
                    "a {columns} column x {rows} row PDF417 symbol holds {total} codewords, too few for the descriptor, data and {ec_count} error correction codewords"
                ),
            ));
        }
        let data_region = total - ec_count;
        let descriptor = usize::from(codewords[0]);
        if descriptor != data_region {
            return Err(LossReport::loss(
                "length-descriptor",
                format!(
                    "the PDF417 symbol length descriptor is {descriptor}, expected {data_region} ({total} codewords less {ec_count} error correction codewords)"
                ),
            ));
        }
        let expected_ec = error_correction_codewords(&codewords[..data_region], ec_level)?;
        if codewords[data_region..] != expected_ec[..] {
            return Err(LossReport::loss(
                "checksum",
                "the PDF417 Reed-Solomon error correction codewords do not match the data codewords",
            ));
        }
        if let Some(check) = bars.checksum {
            if usize::from(check.value) != usize::from(ec_level) {
                return Err(LossReport::loss(
                    "checksum",
                    format!(
                        "the bar symbol records PDF417 error correction level {}, the row indicators carry level {ec_level}",
                        check.value
                    ),
                ));
            }
        }
        let payload_region = &codewords[1..data_region];
        let source_length = payload_region
            .iter()
            .rposition(|&codeword| codeword != PAD_CODEWORD)
            .map_or(0, |position| position + 1);
        if source_length == 0 {
            return Err(LossReport::loss(
                "empty-data",
                "the PDF417 symbol carries no data codewords",
            ));
        }
        let source_codewords = payload_region[..source_length].to_vec();
        let bytes = decode_high_level(&source_codewords)?;
        let data = String::from_utf8(bytes).map_err(|error| {
            LossReport::loss(
                "invalid-character",
                format!("the PDF417 payload is not valid UTF-8: {error}"),
            )
        })?;
        let matrix: Vec<Vec<bool>> = (0..rows)
            .map(|row| bars.modules[row * width..(row + 1) * width].to_vec())
            .collect();
        Ok(Pdf417 {
            data,
            columns,
            rows: rows_u8,
            ec_level,
            source_codewords,
            data_codewords: codewords[..data_region].to_vec(),
            ec_codewords: codewords[data_region..].to_vec(),
            matrix,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_pattern_table() {
        let mut seen = std::collections::BTreeSet::new();
        for table in &CODEWORD_PATTERNS {
            assert_eq!(table.len(), usize::from(CODEWORD_COUNT));
            for &pattern in table {
                assert!((1u32 << 16..1u32 << 17).contains(&pattern));
                assert!(seen.insert(pattern));
            }
        }
        assert_eq!(seen.len(), CLUSTER_COUNT * usize::from(CODEWORD_COUNT));
        for (cluster_index, table) in CODEWORD_PATTERNS.iter().enumerate() {
            for (value, &pattern) in table.iter().enumerate() {
                let modules = bits_to_modules(pattern, CODEWORD_MODULES);
                let mut runs: Vec<usize> = Vec::new();
                let mut previous: Option<bool> = None;
                for &dark in &modules {
                    if previous == Some(dark) {
                        if let Some(last) = runs.last_mut() {
                            *last += 1;
                        }
                    } else {
                        runs.push(1);
                        previous = Some(dark);
                    }
                }
                assert!(modules[0]);
                assert!(!modules[CODEWORD_MODULES - 1]);
                assert_eq!(runs.len(), 8, "value {value} cluster {cluster_index}");
                assert!(runs.iter().all(|&run| (1..=6).contains(&run)));
                assert_eq!(runs.iter().sum::<usize>(), CODEWORD_MODULES);
                let cluster = (runs[0] as isize - runs[2] as isize + runs[4] as isize
                    - runs[6] as isize)
                    .rem_euclid(9);
                assert_eq!(cluster as usize, cluster_index * 3);
                assert_eq!(
                    codeword_pattern((cluster_index * 3) as u8, value as u16),
                    Some(pattern)
                );
                assert_eq!(
                    codeword_value((cluster_index * 3) as u8, pattern),
                    Some(value as u16)
                );
            }
        }
        assert_eq!(CODEWORD_PATTERNS[0][0], 0x1D5C0);
        assert_eq!(CODEWORD_PATTERNS[0][1], 0x1EAF0);
        assert_eq!(CODEWORD_PATTERNS[1][0], 0x1F560);
        assert_eq!(CODEWORD_PATTERNS[2][0], 0x1ABE0);
        assert_eq!(codeword_pattern(0, 929), None);
        assert_eq!(codeword_pattern(1, 0), None);
        assert_eq!(codeword_pattern(9, 0), None);
        assert_eq!(codeword_value(0, 0), None);
        assert_eq!(codeword_modules(0, 0).unwrap().len(), CODEWORD_MODULES);
    }

    #[test]
    fn codeword_table_is_the_standard_annex_a_table() {
        check_pattern_table();
    }

    #[test]
    fn start_and_stop_patterns_match_the_standard() {
        assert_eq!(module_string(&start_modules()), "11111111010101000");
        assert_eq!(module_string(&stop_modules()), "111111101000101001");
        assert_eq!(
            start_modules()[..],
            crate::bar::widths_to_modules(&START_PATTERN_WIDTHS)[..]
        );
        assert_eq!(
            stop_modules()[..],
            crate::bar::widths_to_modules(&STOP_PATTERN_WIDTHS)[..]
        );
        assert_eq!(modules_to_bits(&start_modules()), START_PATTERN);
        assert_eq!(modules_to_bits(&stop_modules()), STOP_PATTERN);
        assert_eq!(row_width(1), 86);
        assert_eq!(row_width(2), 103);
        assert_eq!(row_width(30), 579);
    }

    #[test]
    fn error_correction_counts_and_recommendations() {
        assert_eq!(
            ERROR_CORRECTION_CODEWORDS,
            [2, 4, 8, 16, 32, 64, 128, 256, 512]
        );
        for level in 0..=8u8 {
            assert_eq!(ec_codeword_count(level), Some(2usize << level));
        }
        assert_eq!(ec_codeword_count(9), None);
        assert_eq!(recommended_error_correction_level(0), None);
        assert_eq!(recommended_error_correction_level(1), Some(2));
        assert_eq!(recommended_error_correction_level(40), Some(2));
        assert_eq!(recommended_error_correction_level(41), Some(3));
        assert_eq!(recommended_error_correction_level(160), Some(3));
        assert_eq!(recommended_error_correction_level(161), Some(4));
        assert_eq!(recommended_error_correction_level(320), Some(4));
        assert_eq!(recommended_error_correction_level(321), Some(5));
        assert_eq!(recommended_error_correction_level(863), Some(5));
        assert_eq!(recommended_error_correction_level(864), None);
    }

    #[test]
    fn generator_coefficients_match_the_standard() {
        assert_eq!(generator_coefficients(0).unwrap(), vec![27, 917]);
        assert_eq!(generator_coefficients(1).unwrap(), vec![522, 568, 723, 809]);
        assert_eq!(
            generator_coefficients(2).unwrap(),
            vec![237, 308, 436, 284, 646, 653, 428, 379]
        );
        assert_eq!(
            generator_coefficients(3).unwrap(),
            vec![274, 562, 232, 755, 599, 524, 801, 132, 295, 116, 442, 428, 295, 42, 176, 65]
        );
        assert_eq!(generator_coefficients(9), None);
        for level in 0..=8u8 {
            let coefficients = generator_coefficients(level).unwrap();
            let degree = ec_codeword_count(level).unwrap();
            assert_eq!(coefficients.len(), degree);
            let mut root = 1u32;
            for exponent in 1..=degree {
                root = (root * 3) % 929;
                let mut value = 1u32;
                for &coefficient in coefficients.iter().rev() {
                    value = (value * root + u32::from(coefficient)) % 929;
                }
                assert_eq!(value, 0, "level {level} root 3^{exponent}");
            }
        }
    }

    #[test]
    fn error_correction_matches_reference_vectors() {
        let data = [6u16, 214, 341, 449, 900, 900];
        assert_eq!(
            error_correction_codewords(&data, 0).unwrap(),
            vec![872, 845]
        );
        assert_eq!(
            error_correction_codewords(&data, 1).unwrap(),
            vec![629, 800, 172, 876]
        );
        assert_eq!(
            error_correction_codewords(&data, 2).unwrap(),
            vec![755, 435, 806, 400, 502, 172, 228, 439]
        );
        for level in 0..=8u8 {
            let codewords = error_correction_codewords(&data, level).unwrap();
            let degree = ec_codeword_count(level).unwrap();
            assert_eq!(codewords.len(), degree);
            let mut full = data.to_vec();
            full.extend_from_slice(&codewords);
            let mut root = 1u32;
            for _ in 0..degree {
                root = (root * 3) % 929;
                let mut value = 0u32;
                for &codeword in &full {
                    value = (value * root + u32::from(codeword)) % 929;
                }
                assert_eq!(value, 0, "level {level}");
            }
        }
        assert_eq!(
            error_correction_codewords(&[929], 0).unwrap_err().code(),
            Some("invalid-codeword")
        );
        assert_eq!(
            error_correction_codewords(&data, 9).unwrap_err().code(),
            Some("invalid-option")
        );
    }

    #[test]
    fn high_level_compaction_matches_reference_vectors() {
        let text =
            |payload: &str| high_level_codewords(payload.as_bytes(), Compaction::Text).unwrap();
        assert_eq!(text("HELLO"), vec![214, 341, 449]);
        assert_eq!(
            text("Hello, World!"),
            vec![237, 131, 344, 853, 808, 687, 437, 333, 880]
        );
        assert_eq!(text("ABCD"), vec![1, 63]);
        assert_eq!(text("A1;;;;"), vec![28, 55, 0, 0]);
        assert_eq!(text("A"), vec![29]);
        assert_eq!(text("a"), vec![810]);

        let numeric =
            |payload: &str| high_level_codewords(payload.as_bytes(), Compaction::Numeric).unwrap();
        assert_eq!(numeric("1234"), vec![902, 12, 434]);
        assert_eq!(
            numeric("1234567890123456"),
            vec![902, 19, 23, 229, 801, 348, 256]
        );

        let bytes = |payload: &[u8]| high_level_codewords(payload, Compaction::Byte).unwrap();
        assert_eq!(bytes(b"abcd"), vec![901, 97, 98, 99, 100]);
        assert_eq!(bytes(b"HELLO"), vec![901, 72, 69, 76, 76, 79]);
        assert_eq!(bytes(b"abcdef"), vec![924, 163, 179, 507, 603, 522]);

        let auto =
            |payload: &str| high_level_codewords(payload.as_bytes(), Compaction::Auto).unwrap();
        assert_eq!(auto("HELLO"), vec![214, 341, 449]);
        assert_eq!(
            auto("Hello, World!"),
            vec![237, 131, 344, 853, 808, 687, 437, 333, 880]
        );
        assert_eq!(
            auto("1234567890123456"),
            vec![902, 19, 23, 229, 801, 348, 256]
        );
        assert_eq!(auto("A1;;;;"), vec![28, 55, 0, 0]);
        assert_eq!(
            auto("1234567890123A1;;;;"),
            vec![902, 17, 110, 836, 811, 223, 900, 28, 55, 0, 0]
        );
    }

    #[test]
    fn high_level_rejects_invalid_compaction_input() {
        assert_eq!(
            high_level_codewords(b"", Compaction::Auto)
                .unwrap_err()
                .code(),
            Some("empty-data")
        );
        assert_eq!(
            high_level_codewords(b"12A", Compaction::Numeric)
                .unwrap_err()
                .code(),
            Some("invalid-character")
        );
        assert_eq!(
            high_level_codewords(b"A\0B", Compaction::Text)
                .unwrap_err()
                .code(),
            Some("invalid-character")
        );
        assert!(high_level_codewords(&[0u8, 255], Compaction::Byte).is_ok());
        assert!(high_level_codewords(&[0u8, 0xFF], Compaction::Auto).is_ok());
    }

    #[test]
    fn text_compaction_round_trips_the_repertoire() {
        let printable: Vec<u8> = (32..=126).collect();
        let mut payload = printable.clone();
        payload.extend_from_slice(b"\t\n\r");
        let codewords = high_level_codewords(&payload, Compaction::Text).unwrap();
        assert_eq!(decode_high_level(&codewords).unwrap(), payload);
        for payload in [
            &b"HELLO"[..],
            &b"Hello, World!"[..],
            &b"a"[..],
            &b"A"[..],
            &b"A1;;;"[..],
            &b"\t\n\r ~"[..],
        ] {
            let codewords = high_level_codewords(payload, Compaction::Text).unwrap();
            assert_eq!(decode_high_level(&codewords).unwrap(), payload);
        }
    }

    #[test]
    fn compaction_round_trips_bytes_and_numbers() {
        let all_bytes: Vec<u8> = (0..=255).collect();
        let codewords = high_level_codewords(&all_bytes, Compaction::Byte).unwrap();
        assert_eq!(decode_high_level(&codewords).unwrap(), all_bytes);
        for length in 1..=20usize {
            let payload: Vec<u8> = (0..length as u8).collect();
            let codewords = high_level_codewords(&payload, Compaction::Byte).unwrap();
            assert_eq!(
                decode_high_level(&codewords).unwrap(),
                payload,
                "length {length}"
            );
        }
        for payload in [
            &b"0"[..],
            &b"1234"[..],
            &b"1234567890123456"[..],
            &b"12345678901234567890123456789012345678901234"[..],
            &b"123456789012345678901234567890123456789012345"[..],
            &b"9999999999999999999999999999999999999999999999999999999999999999999999999999999999999999"[..],
        ] {
            let codewords = high_level_codewords(payload, Compaction::Numeric).unwrap();
            assert_eq!(decode_high_level(&codewords).unwrap(), payload);
        }
    }

    #[test]
    fn row_indicator_formula_matches_the_standard() {
        assert_eq!(row_indicators(0, 4, 2, 0), Some((1, 1)));
        assert_eq!(row_indicators(3, 4, 2, 0), Some((31, 31)));
        assert_eq!(row_indicators(0, 6, 3, 2), Some((1, 2)));
        assert_eq!(row_indicators(1, 6, 3, 2), Some((8, 1)));
        assert_eq!(row_indicators(2, 6, 3, 2), Some((2, 8)));
        assert_eq!(row_indicators(3, 6, 3, 2), Some((31, 32)));
        assert_eq!(row_indicators(4, 6, 3, 2), Some((38, 31)));
        assert_eq!(row_indicators(5, 6, 3, 2), Some((32, 38)));
        assert_eq!(row_indicators(3, 4, 2, 0), Some((31, 31)));
        assert_eq!(row_indicators(4, 4, 2, 0), None);
        assert_eq!(row_indicators(0, 2, 2, 0), None);
        assert_eq!(row_indicators(0, 4, 0, 0), None);
        assert_eq!(row_indicators(0, 4, 31, 0), None);
        assert_eq!(row_indicators(0, 4, 2, 9), None);
    }

    #[test]
    fn encode_options_are_validated() {
        assert_eq!(Pdf417::encode("").unwrap_err().code(), Some("empty-data"));
        assert_eq!(
            Pdf417::encode_with("A", &Pdf417Options::default().with_ec_level(9))
                .unwrap_err()
                .code(),
            Some("invalid-option")
        );
        assert_eq!(
            Pdf417::encode_with("A", &Pdf417Options::default().with_columns(0))
                .unwrap_err()
                .code(),
            Some("invalid-option")
        );
        assert_eq!(
            Pdf417::encode_with("A", &Pdf417Options::default().with_columns(31))
                .unwrap_err()
                .code(),
            Some("invalid-option")
        );
        assert_eq!(
            Pdf417::encode_with("A", &Pdf417Options::default().with_rows(2))
                .unwrap_err()
                .code(),
            Some("invalid-option")
        );
        assert_eq!(
            Pdf417::encode_with("A", &Pdf417Options::default().with_rows(91))
                .unwrap_err()
                .code(),
            Some("invalid-option")
        );
        assert_eq!(
            Pdf417::encode_with(
                "A",
                &Pdf417Options {
                    columns: Some(1),
                    rows: Some(3),
                    ..Pdf417Options::default()
                }
            )
            .unwrap_err()
            .code(),
            Some("invalid-dimensions")
        );
        assert_eq!(
            Pdf417::encode_with(
                "A",
                &Pdf417Options {
                    columns: Some(30),
                    rows: Some(32),
                    ..Pdf417Options::default()
                }
            )
            .unwrap_err()
            .code(),
            Some("invalid-dimensions")
        );
        assert_eq!(
            Pdf417::encode_with(
                "12A",
                &Pdf417Options::default().with_compaction(Compaction::Numeric)
            )
            .unwrap_err()
            .code(),
            Some("invalid-character")
        );
    }

    #[test]
    fn encode_limits_are_enforced() {
        let max_numeric = "9".repeat(2710);
        let symbol =
            Pdf417::encode_with(&max_numeric, &Pdf417Options::default().with_ec_level(0)).unwrap();
        assert_eq!(symbol.codewords().len(), MAX_CODEWORDS);
        assert_eq!(
            Pdf417::from_bars(&symbol.to_bars().unwrap()).unwrap(),
            symbol
        );

        assert_eq!(
            Pdf417::encode(&max_numeric).unwrap_err().code(),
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
    }

    #[test]
    fn encode_decode_round_trips_through_the_super_model() {
        let payloads = [
            ("HELLO", Compaction::Text),
            ("Hello, World!", Compaction::Auto),
            ("1234567890123456", Compaction::Numeric),
            ("Hello, 世界 🌍", Compaction::Byte),
            ("1234567890123A1;;;;", Compaction::Auto),
        ];
        for (payload, compaction) in payloads {
            let options = Pdf417Options::default()
                .with_compaction(compaction)
                .with_ec_level(2);
            let symbol = Pdf417::encode_with(payload, &options).unwrap();
            let bars = symbol.to_bars().unwrap();
            assert_eq!(bars.symbology, Symbology::Pdf417);
            assert_eq!(bars.rows, usize::from(symbol.rows()));
            assert_eq!(bars.width(), symbol.row_width());
            assert_eq!(bars.data, payload);
            assert_eq!(
                bars.checksum,
                Some(Checksum::new(
                    ChecksumAlgorithm::ReedSolomon,
                    u16::from(symbol.ec_level())
                ))
            );
            assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol);
        }
    }

    #[test]
    fn every_error_correction_level_round_trips() {
        for level in 0..=8u8 {
            let options = Pdf417Options::default().with_ec_level(level);
            let symbol =
                Pdf417::encode_with("PDF417 EIKOBAR 12345678901234567890", &options).unwrap();
            assert_eq!(symbol.ec_level(), level);
            assert_eq!(symbol.ec_codeword_count(), 2usize << level);
            let bars = symbol.to_bars().unwrap();
            assert_eq!(Pdf417::from_bars(&bars).unwrap(), symbol);
        }
    }

    #[test]
    fn from_bars_reports_malformed_symbols() {
        let options = Pdf417Options::default()
            .with_compaction(Compaction::Text)
            .with_ec_level(0)
            .with_columns(2)
            .with_rows(4);
        let symbol = Pdf417::encode_with("HELLO", &options).unwrap();
        let bars = symbol.to_bars().unwrap();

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

        let mut no_check = bars.clone();
        no_check.checksum = None;
        assert_eq!(
            Pdf417::from_bars(&no_check).unwrap_err().code(),
            Some("checksum-algorithm")
        );

        let mut wrong_level = bars.clone();
        wrong_level.checksum = Some(Checksum::new(ChecksumAlgorithm::ReedSolomon, 1));
        assert_eq!(
            Pdf417::from_bars(&wrong_level).unwrap_err().code(),
            Some("checksum")
        );

        let mut short_rows = bars.clone();
        short_rows.rows = 5;
        assert_eq!(
            Pdf417::from_bars(&short_rows).unwrap_err().code(),
            Some("invalid-rows")
        );

        let mut bad_width = bars.clone();
        bad_width.modules.push(false);
        assert_eq!(
            Pdf417::from_bars(&bad_width).unwrap_err().code(),
            Some("invalid-rows")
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

        // Corrupt the first data codeword of row 0 to an all-light pattern
        // that is no cluster codeword.
        let mut bad_codeword = bars.clone();
        let width = symbol.row_width();
        for module in &mut bad_codeword.modules[2 * CODEWORD_MODULES..3 * CODEWORD_MODULES] {
            *module = false;
        }
        assert_eq!(
            Pdf417::from_bars(&bad_codeword).unwrap_err().code(),
            Some("invalid-codeword")
        );
        assert_eq!(width, 103);

        // Corrupt the left row indicator of row 1 to a different cluster
        // pattern that still decodes as a codeword.
        let mut bad_indicator = bars.clone();
        let row1 = &mut bad_indicator.modules[width..2 * width];
        let foreign_cluster = codeword_pattern(6, 0).unwrap();
        let foreign_modules = bits_to_fixed::<CODEWORD_MODULES>(foreign_cluster);
        row1[CODEWORD_MODULES..2 * CODEWORD_MODULES].copy_from_slice(&foreign_modules);
        assert_eq!(
            Pdf417::from_bars(&bad_indicator).unwrap_err().code(),
            Some("invalid-codeword")
        );

        // Replace the row 1 left indicator with the cluster 3 value 1
        // pattern: valid cluster codeword, wrong row indicator (row 1
        // expects value 0 for 4 rows at error correction level 0).
        let mut wrong_indicator = bars.clone();
        let row1 = &mut wrong_indicator.modules[width..2 * width];
        let wrong = codeword_modules(3, 1).unwrap();
        row1[CODEWORD_MODULES..2 * CODEWORD_MODULES].copy_from_slice(&wrong);
        assert_eq!(
            Pdf417::from_bars(&wrong_indicator).unwrap_err().code(),
            Some("row-indicator")
        );

        // Replace the descriptor codeword (row 0, column 0) with another
        // valid cluster 0 pattern: length descriptor mismatch.
        let mut bad_descriptor = bars.clone();
        let row0 = &mut bad_descriptor.modules[..width];
        let zero = codeword_modules(0, 0).unwrap();
        row0[2 * CODEWORD_MODULES..3 * CODEWORD_MODULES].copy_from_slice(&zero);
        assert_eq!(
            Pdf417::from_bars(&bad_descriptor).unwrap_err().code(),
            Some("length-descriptor")
        );

        // Corrupt an error correction codeword's pattern while keeping it a
        // valid cluster 0 codeword: the Reed-Solomon check fails.
        let mut bad_ec = bars.clone();
        let total = symbol.codewords().len();
        let ec_row = (total - 1) / 2;
        let ec_column = (total - 1) % 2;
        let row = &mut bad_ec.modules[ec_row * width..(ec_row + 1) * width];
        let offset = CODEWORD_MODULES * (ec_column + 2);
        let original = modules_to_bits(&row[offset..offset + CODEWORD_MODULES]);
        let replacement = codeword_pattern(0, 0).unwrap();
        if replacement != original {
            row[offset..offset + CODEWORD_MODULES]
                .copy_from_slice(&bits_to_fixed::<CODEWORD_MODULES>(replacement));
            // The row 3 cluster is 0; the codeword value 0 is a different
            // valid codeword, so the Reed-Solomon check rejects it.
            let report = Pdf417::from_bars(&bad_ec).unwrap_err();
            assert!(
                matches!(report.code(), Some("checksum") | Some("length-descriptor")),
                "{report}"
            );
        }
    }

    #[test]
    fn module_matrix_rows_are_deterministic() {
        let first = Pdf417::encode("EIKOBAR PDF417 12345678901234567890").unwrap();
        let second = Pdf417::encode("EIKOBAR PDF417 12345678901234567890").unwrap();
        assert_eq!(first, second);
        assert_eq!(first.modules(), second.modules());
        assert_eq!(first.to_module_string(), second.to_module_string());
        assert_eq!(first.to_matrix_string(), second.to_matrix_string());
        assert_eq!(first.modules().len(), first.height() * first.width());
        for row in 0..first.height() {
            assert_eq!(first.row_modules(row).unwrap().len(), first.width());
        }
        assert_eq!(first.row_modules(first.height()), None);
    }
}
