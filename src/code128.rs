//! Code 128 (ISO/IEC 15417): the format model, the sets A/B/C encoder with
//! automatic set selection, the check symbol and the module patterns.
//!
//! A Code 128 symbol is a start symbol (Start A, Start B or Start C),
//! data symbol values, a mandatory modulo-103 check symbol and a 13-module
//! stop pattern. Each symbol value other than the stop pattern is three
//! bars and three spaces (six elements, 11 modules). The three character
//! sets encode:
//!
//! * **Set A** — ASCII 32–95 at values 0–63 and ASCII 0–31 at values 64–95;
//! * **Set B** — ASCII 32–127 at values 0–95;
//! * **Set C** — digit pairs `00`–`99` at values 0–99.
//!
//! Values 96–102 are function symbols (FNC3, FNC2, SHIFT, Code C, Code B /
//! FNC4, Code A / FNC4, FNC1). The encoder emits SHIFT (98) and the Code A,
//! Code B and Code C latches (101, 100, 99); the FNC symbols are not part
//! of the basic data model.

use crate::bar::{widths_to_modules, Bars, Checksum, ChecksumAlgorithm, QuietZone, Symbology};
use crate::projection::{FromBars, LossReport, ToBars};

/// Symbol value of Start A.
pub const START_A: u8 = 103;
/// Symbol value of Start B.
pub const START_B: u8 = 104;
/// Symbol value of Start C.
pub const START_C: u8 = 105;
/// Symbol value of the stop pattern (13 modules, seven elements).
pub const STOP: u8 = 106;
/// The modulus of the Code 128 check symbol.
pub const CHECKSUM_MODULUS: u8 = 103;
/// The SHIFT symbol value: the next symbol is read in the other character
/// set (A to B, or B to A) without changing the active set.
pub const SHIFT: u8 = 98;
/// The Code C latch symbol value.
pub const CODE_C: u8 = 99;
/// The Code B latch symbol value.
pub const CODE_B: u8 = 100;
/// The Code A latch symbol value.
pub const CODE_A: u8 = 101;
/// The FNC1 symbol value.
pub const FNC1: u8 = 102;

/// The element-width patterns of Code 128 symbol values 0–105, in modules:
/// three bars and three spaces alternating, starting with a bar, 11 modules
/// per symbol (ISO/IEC 15417). The stop pattern (value 106) is
/// [`STOP_PATTERN`].
pub const SYMBOL_PATTERNS: [[u8; 6]; 106] = [
    [2, 1, 2, 2, 2, 2], // 0
    [2, 2, 2, 1, 2, 2], // 1
    [2, 2, 2, 2, 2, 1], // 2
    [1, 2, 1, 2, 2, 3], // 3
    [1, 2, 1, 3, 2, 2], // 4
    [1, 3, 1, 2, 2, 2], // 5
    [1, 2, 2, 2, 1, 3], // 6
    [1, 2, 2, 3, 1, 2], // 7
    [1, 3, 2, 2, 1, 2], // 8
    [2, 2, 1, 2, 1, 3], // 9
    [2, 2, 1, 3, 1, 2], // 10
    [2, 3, 1, 2, 1, 2], // 11
    [1, 1, 2, 2, 3, 2], // 12
    [1, 2, 2, 1, 3, 2], // 13
    [1, 2, 2, 2, 3, 1], // 14
    [1, 1, 3, 2, 2, 2], // 15
    [1, 2, 3, 1, 2, 2], // 16
    [1, 2, 3, 2, 2, 1], // 17
    [2, 2, 3, 2, 1, 1], // 18
    [2, 2, 1, 1, 3, 2], // 19
    [2, 2, 1, 2, 3, 1], // 20
    [2, 1, 3, 2, 1, 2], // 21
    [2, 2, 3, 1, 1, 2], // 22
    [3, 1, 2, 1, 3, 1], // 23
    [3, 1, 1, 2, 2, 2], // 24
    [3, 2, 1, 1, 2, 2], // 25
    [3, 2, 1, 2, 2, 1], // 26
    [3, 1, 2, 2, 1, 2], // 27
    [3, 2, 2, 1, 1, 2], // 28
    [3, 2, 2, 2, 1, 1], // 29
    [2, 1, 2, 1, 2, 3], // 30
    [2, 1, 2, 3, 2, 1], // 31
    [2, 3, 2, 1, 2, 1], // 32
    [1, 1, 1, 3, 2, 3], // 33
    [1, 3, 1, 1, 2, 3], // 34
    [1, 3, 1, 3, 2, 1], // 35
    [1, 1, 2, 3, 1, 3], // 36
    [1, 3, 2, 1, 1, 3], // 37
    [1, 3, 2, 3, 1, 1], // 38
    [2, 1, 1, 3, 1, 3], // 39
    [2, 3, 1, 1, 1, 3], // 40
    [2, 3, 1, 3, 1, 1], // 41
    [1, 1, 2, 1, 3, 3], // 42
    [1, 1, 2, 3, 3, 1], // 43
    [1, 3, 2, 1, 3, 1], // 44
    [1, 1, 3, 1, 2, 3], // 45
    [1, 1, 3, 3, 2, 1], // 46
    [1, 3, 3, 1, 2, 1], // 47
    [3, 1, 3, 1, 2, 1], // 48
    [2, 1, 1, 3, 3, 1], // 49
    [2, 3, 1, 1, 3, 1], // 50
    [2, 1, 3, 1, 1, 3], // 51
    [2, 1, 3, 3, 1, 1], // 52
    [2, 1, 3, 1, 3, 1], // 53
    [3, 1, 1, 1, 2, 3], // 54
    [3, 1, 1, 3, 2, 1], // 55
    [3, 3, 1, 1, 2, 1], // 56
    [3, 1, 2, 1, 1, 3], // 57
    [3, 1, 2, 3, 1, 1], // 58
    [3, 3, 2, 1, 1, 1], // 59
    [3, 1, 4, 1, 1, 1], // 60
    [2, 2, 1, 4, 1, 1], // 61
    [4, 3, 1, 1, 1, 1], // 62
    [1, 1, 1, 2, 2, 4], // 63
    [1, 1, 1, 4, 2, 2], // 64
    [1, 2, 1, 1, 2, 4], // 65
    [1, 2, 1, 4, 2, 1], // 66
    [1, 4, 1, 1, 2, 2], // 67
    [1, 4, 1, 2, 2, 1], // 68
    [1, 1, 2, 2, 1, 4], // 69
    [1, 1, 2, 4, 1, 2], // 70
    [1, 2, 2, 1, 1, 4], // 71
    [1, 2, 2, 4, 1, 1], // 72
    [1, 4, 2, 1, 1, 2], // 73
    [1, 4, 2, 2, 1, 1], // 74
    [2, 4, 1, 2, 1, 1], // 75
    [2, 2, 1, 1, 1, 4], // 76
    [4, 1, 3, 1, 1, 1], // 77
    [2, 4, 1, 1, 1, 2], // 78
    [1, 3, 4, 1, 1, 1], // 79
    [1, 1, 1, 2, 4, 2], // 80
    [1, 2, 1, 1, 4, 2], // 81
    [1, 2, 1, 2, 4, 1], // 82
    [1, 1, 4, 2, 1, 2], // 83
    [1, 2, 4, 1, 1, 2], // 84
    [1, 2, 4, 2, 1, 1], // 85
    [4, 1, 1, 2, 1, 2], // 86
    [4, 2, 1, 1, 1, 2], // 87
    [4, 2, 1, 2, 1, 1], // 88
    [2, 1, 2, 1, 4, 1], // 89
    [2, 1, 4, 1, 2, 1], // 90
    [4, 1, 2, 1, 2, 1], // 91
    [1, 1, 1, 1, 4, 3], // 92
    [1, 1, 1, 3, 4, 1], // 93
    [1, 3, 1, 1, 4, 1], // 94
    [1, 1, 4, 1, 1, 3], // 95
    [1, 1, 4, 3, 1, 1], // 96
    [4, 1, 1, 1, 1, 3], // 97
    [4, 1, 1, 3, 1, 1], // 98
    [1, 1, 3, 1, 4, 1], // 99
    [1, 1, 4, 1, 3, 1], // 100
    [3, 1, 1, 1, 4, 1], // 101
    [4, 1, 1, 1, 3, 1], // 102
    [2, 1, 1, 4, 1, 2], // 103 Start A
    [2, 1, 1, 2, 1, 4], // 104 Start B
    [2, 1, 1, 2, 3, 2], // 105 Start C
];

/// The seven-element stop pattern (symbol value 106): 13 modules, starting
/// and ending with a bar.
pub const STOP_PATTERN: [u8; 7] = [2, 3, 3, 1, 1, 1, 2];

/// The quiet zone required on each side of a Code 128 symbol, in modules.
pub const QUIET_ZONE: QuietZone = QuietZone::symmetric(10);

/// The 11-module pattern of a Code 128 symbol value (0–105), or `None` when
/// the value is not a data or start symbol (the stop pattern is
/// [`stop_modules`]).
#[must_use]
pub fn symbol_modules(value: u8) -> Option<[bool; 11]> {
    let widths = SYMBOL_PATTERNS.get(usize::from(value))?;
    let modules = widths_to_modules(widths);
    let mut pattern = [false; 11];
    pattern.copy_from_slice(&modules);
    Some(pattern)
}

/// The 13-module stop pattern (symbol value 106).
#[must_use]
pub fn stop_modules() -> [bool; 13] {
    let modules = widths_to_modules(&STOP_PATTERN);
    let mut pattern = [false; 13];
    pattern.copy_from_slice(&modules);
    pattern
}

/// Computes the Code 128 check symbol for a start symbol value and the data
/// symbol values that follow it: `(start + Σ i · vᵢ) mod 103`, with `i`
/// counting from 1 (ISO/IEC 15417).
#[must_use]
pub fn checksum(start: u8, symbols: &[u8]) -> u8 {
    let modulus = u64::from(CHECKSUM_MODULUS);
    let mut total = u64::from(start) % modulus;
    for (index, &value) in symbols.iter().enumerate() {
        let weight = (index as u64 + 1) % modulus;
        total = (total + weight * u64::from(value)) % modulus;
    }
    total as u8
}

/// The three Code 128 character sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code128Set {
    /// ASCII 32–95 (values 0–63) and ASCII 0–31 (values 64–95).
    A,
    /// ASCII 32–127 (values 0–95).
    B,
    /// Digit pairs `00`–`99` (values 0–99).
    C,
}

impl Code128Set {
    /// The set letter (`A`, `B`, `C`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Code128Set::A => "A",
            Code128Set::B => "B",
            Code128Set::C => "C",
        }
    }

    /// The start symbol value of this set (103, 104 or 105).
    #[must_use]
    pub const fn start_value(self) -> u8 {
        match self {
            Code128Set::A => START_A,
            Code128Set::B => START_B,
            Code128Set::C => START_C,
        }
    }

    /// The symbol value of the ASCII byte `byte` in set A or set B, or
    /// `None` when the byte is outside the set. Set C encodes digit pairs
    /// rather than single bytes and always answers `None`.
    #[must_use]
    pub const fn value_of(self, byte: u8) -> Option<u8> {
        match self {
            Code128Set::A => match byte {
                0..=31 => Some(byte + 64),
                32..=95 => Some(byte - 32),
                _ => None,
            },
            Code128Set::B => match byte {
                32..=127 => Some(byte - 32),
                _ => None,
            },
            Code128Set::C => None,
        }
    }
}

/// The latch symbol value that switches to `target`: Code C (99), Code B
/// (100) or Code A (101).
const fn latch_value(target: Code128Set) -> u8 {
    match target {
        Code128Set::A => CODE_A,
        Code128Set::B => CODE_B,
        Code128Set::C => CODE_C,
    }
}

/// An encoded Code 128 symbol: the payload, the start set, the symbol
/// values between the start symbol and the check symbol (including SHIFT
/// and latch values), and the check symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code128 {
    data: String,
    start: Code128Set,
    symbols: Vec<u8>,
    checksum: u8,
}

impl Code128 {
    /// Encodes `data` with automatic set selection: the symbol sequence with
    /// the fewest symbols.
    ///
    /// The search runs over the three character sets at once, so any mix of
    /// control characters (set A), printable ASCII (set B) and digit pairs
    /// (set C) is encoded optimally: SHIFT is used for an isolated character
    /// of the other set, a latch for a run, and set C for digit runs of two
    /// or more digits. On an equal symbol count the encoder prefers, in
    /// order, Start B, Start A and Start C, and within a set it prefers
    /// staying in the set, then SHIFT, then a latch.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when `data` is empty (`empty-data`) or holds
    /// a byte outside the ASCII repertoire 0–127 (`invalid-character`).
    pub fn encode(data: &str) -> Result<Self, LossReport> {
        if data.is_empty() {
            return Err(LossReport::loss(
                "empty-data",
                "Code 128 needs at least one data character",
            ));
        }
        let bytes = data.as_bytes();
        if let Some((index, byte)) = bytes
            .iter()
            .copied()
            .enumerate()
            .find(|&(_, byte)| byte > 0x7F)
        {
            return Err(LossReport::loss(
                "invalid-character",
                format!(
                    "byte 0x{byte:02X} at position {index} is outside the Code 128 ASCII repertoire (0-127)"
                ),
            ));
        }
        let plan = plan(bytes);
        let checksum = checksum(plan.start.start_value(), &plan.symbols);
        Ok(Code128 {
            data: data.to_string(),
            start: plan.start,
            symbols: plan.symbols,
            checksum,
        })
    }

    /// The payload text.
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }

    /// The character set the start symbol opens.
    #[must_use]
    pub fn start_set(&self) -> Code128Set {
        self.start
    }

    /// The symbol values between the start symbol and the check symbol, in
    /// order (including SHIFT and latch values).
    #[must_use]
    pub fn symbols(&self) -> &[u8] {
        &self.symbols
    }

    /// The check symbol value (0–102).
    #[must_use]
    pub fn checksum(&self) -> u8 {
        self.checksum
    }

    /// The complete symbol value sequence: the start symbol, the data
    /// symbols, the check symbol and [`STOP`] (106).
    #[must_use]
    pub fn values(&self) -> Vec<u8> {
        let mut values = Vec::with_capacity(self.symbols.len() + 3);
        values.push(self.start.start_value());
        values.extend_from_slice(&self.symbols);
        values.push(self.checksum);
        values.push(STOP);
        values
    }

    /// The symbol width in modules, without the quiet zone.
    #[must_use]
    pub fn width(&self) -> usize {
        11 * (self.symbols.len() + 2) + 13
    }

    /// The resolved module row (`true` dark), without the quiet zone.
    #[must_use]
    pub fn modules(&self) -> Vec<bool> {
        let mut modules = Vec::with_capacity(self.width());
        for value in self.values() {
            if value == STOP {
                modules.extend_from_slice(&stop_modules());
            } else if let Some(pattern) = symbol_modules(value) {
                modules.extend_from_slice(&pattern);
            }
        }
        modules
    }

    /// The module row as a `1`/`0` string (`1` dark, `0` light).
    #[must_use]
    pub fn to_module_string(&self) -> String {
        crate::bar::module_string(&self.modules())
    }

    /// The quiet zone a Code 128 symbol requires on each side.
    #[must_use]
    pub fn quiet_zone(&self) -> QuietZone {
        QUIET_ZONE
    }
}

impl ToBars for Code128 {
    fn to_bars(&self) -> Result<Bars, LossReport> {
        Bars::new(
            Symbology::Code128,
            self.data.clone(),
            self.modules(),
            QUIET_ZONE,
            Some(Checksum::new(
                ChecksumAlgorithm::Modulo103,
                u16::from(self.checksum),
            )),
        )
    }
}

impl FromBars for Code128 {
    fn from_bars(bars: &Bars) -> Result<Self, LossReport> {
        if bars.symbology != Symbology::Code128 {
            return Err(LossReport::loss(
                "symbology",
                format!(
                    "a {} symbol cannot be read as Code 128",
                    bars.symbology.title()
                ),
            ));
        }
        if !bars.quiet_zone.covers(QUIET_ZONE) {
            return Err(LossReport::loss(
                "quiet-zone",
                format!(
                    "Code 128 needs a quiet zone of at least {} modules on each side, got {}/{}",
                    QUIET_ZONE.left, bars.quiet_zone.left, bars.quiet_zone.right
                ),
            ));
        }
        let modules = &bars.modules;
        if modules.len() < 35 || (modules.len() - 13) % 11 != 0 {
            return Err(LossReport::loss(
                "invalid-length",
                format!(
                    "a Code 128 symbol is 11-module symbols followed by a 13-module stop pattern, not {} modules",
                    modules.len()
                ),
            ));
        }
        let stop = stop_modules();
        if modules[modules.len() - 13..] != stop {
            return Err(LossReport::loss(
                "stop-symbol",
                "the symbol does not end with the Code 128 stop pattern",
            ));
        }
        let symbol_count = (modules.len() - 13) / 11;
        let mut values = Vec::with_capacity(symbol_count);
        for chunk in modules[..modules.len() - 13].chunks_exact(11) {
            let value = value_of_modules(chunk).ok_or_else(|| {
                LossReport::loss(
                    "invalid-symbol",
                    format!(
                        "module pattern {} is not a Code 128 symbol",
                        crate::bar::module_string(chunk)
                    ),
                )
            })?;
            values.push(value);
        }
        let start_value = values[0];
        let start = match start_value {
            START_A => Code128Set::A,
            START_B => Code128Set::B,
            START_C => Code128Set::C,
            _ => {
                return Err(LossReport::loss(
                    "start-symbol",
                    format!(
                    "a Code 128 symbol starts with Start A, B or C, not symbol value {start_value}"
                ),
                ))
            }
        };
        let symbols = &values[1..values.len() - 1];
        if symbols.is_empty() {
            return Err(LossReport::loss(
                "empty-data",
                "the Code 128 symbol carries no data symbols",
            ));
        }
        let check = values[values.len() - 1];
        let expected = checksum(start_value, symbols);
        if check != expected {
            return Err(LossReport::loss(
                "checksum",
                format!("Code 128 check symbol is {check}, computed {expected}"),
            ));
        }
        let data = decode_symbols(start, symbols)?;
        Ok(Code128 {
            data,
            start,
            symbols: symbols.to_vec(),
            checksum: check,
        })
    }
}

/// The symbol value of an 11-module pattern, if it is one.
fn value_of_modules(chunk: &[bool]) -> Option<u8> {
    (0..SYMBOL_PATTERNS.len() as u8)
        .find(|&value| symbol_modules(value).is_some_and(|pattern| pattern.iter().eq(chunk.iter())))
}

fn unsupported_symbol(value: u8) -> LossReport {
    LossReport::loss(
        "unsupported-symbol",
        format!(
            "Code 128 symbol value {value} is an FNC or function symbol the basic model does not carry"
        ),
    )
}

fn invalid_symbol(value: u8) -> LossReport {
    LossReport::loss(
        "invalid-symbol",
        format!("Code 128 symbol value {value} is not a data symbol in the active set"),
    )
}

/// Decodes data symbol values (start excluded, check symbol excluded) from
/// the starting character set.
fn decode_symbols(start: Code128Set, symbols: &[u8]) -> Result<String, LossReport> {
    let mut set = start;
    let mut out = Vec::with_capacity(symbols.len());
    let mut index = 0;
    while index < symbols.len() {
        let value = symbols[index];
        match set {
            Code128Set::A => match value {
                0..=63 => {
                    out.push(value + 32);
                    index += 1;
                }
                64..=95 => {
                    out.push(value - 64);
                    index += 1;
                }
                98 => {
                    let next = *symbols.get(index + 1).ok_or_else(|| {
                        LossReport::loss("shift", "SHIFT is not followed by a data symbol")
                    })?;
                    if next > 95 {
                        return Err(LossReport::loss(
                            "shift",
                            format!(
                                "SHIFT is followed by symbol value {next}, which is not a data symbol in set B"
                            ),
                        ));
                    }
                    out.push(next + 32);
                    index += 2;
                }
                99 => {
                    set = Code128Set::C;
                    index += 1;
                }
                100 => {
                    set = Code128Set::B;
                    index += 1;
                }
                96 | 97 | 101 | 102 => return Err(unsupported_symbol(value)),
                _ => return Err(invalid_symbol(value)),
            },
            Code128Set::B => match value {
                0..=95 => {
                    out.push(value + 32);
                    index += 1;
                }
                98 => {
                    let next = *symbols.get(index + 1).ok_or_else(|| {
                        LossReport::loss("shift", "SHIFT is not followed by a data symbol")
                    })?;
                    let byte = match next {
                        0..=63 => next + 32,
                        64..=95 => next - 64,
                        _ => {
                            return Err(LossReport::loss(
                                "shift",
                                format!(
                                    "SHIFT is followed by symbol value {next}, which is not a data symbol in set A"
                                ),
                            ))
                        }
                    };
                    out.push(byte);
                    index += 2;
                }
                99 => {
                    set = Code128Set::C;
                    index += 1;
                }
                101 => {
                    set = Code128Set::A;
                    index += 1;
                }
                96 | 97 | 100 | 102 => return Err(unsupported_symbol(value)),
                _ => return Err(invalid_symbol(value)),
            },
            Code128Set::C => match value {
                0..=99 => {
                    out.push(b'0' + value / 10);
                    out.push(b'0' + value % 10);
                    index += 1;
                }
                100 => {
                    set = Code128Set::B;
                    index += 1;
                }
                101 => {
                    set = Code128Set::A;
                    index += 1;
                }
                102 => return Err(unsupported_symbol(value)),
                _ => return Err(invalid_symbol(value)),
            },
        }
    }
    String::from_utf8(out)
        .map_err(|_| LossReport::loss("invalid-symbol", "decoded Code 128 data is not ASCII"))
}

/// One transition of the automatic set-selection plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Emit a data symbol value and stay in the current set, advancing one
    /// byte.
    Emit(u8),
    /// Emit SHIFT and the value in the other set; stay in the current set,
    /// advancing one byte.
    Shift(u8),
    /// Emit the latch of `target` and a data symbol value in `target`;
    /// advance one byte and switch to `target`.
    LatchEmit { target: Code128Set, value: u8 },
    /// Emit a digit pair in set C; stay in set C, advancing two bytes.
    Pair(u8),
    /// Emit the Code C latch and a digit pair; advance two bytes and switch
    /// to set C.
    LatchPair(u8),
    /// Emit the latch of `target` without consuming a byte.
    Latch { target: Code128Set },
}

/// The optimal symbol value sequence for a non-empty ASCII byte string.
struct Plan {
    start: Code128Set,
    symbols: Vec<u8>,
}

const SET_COUNT: usize = 3;
const UNREACHABLE: u32 = u32::MAX / 4;

fn set_index(set: Code128Set) -> usize {
    match set {
        Code128Set::A => 0,
        Code128Set::B => 1,
        Code128Set::C => 2,
    }
}

/// The value of the digit pair of `bytes[index]` and `bytes[index + 1]`,
/// when both are ASCII digits.
fn digit_pair(bytes: &[u8], index: usize) -> Option<u8> {
    let first = *bytes.get(index)?;
    let second = *bytes.get(index + 1)?;
    if first.is_ascii_digit() && second.is_ascii_digit() {
        Some((first - b'0') * 10 + (second - b'0'))
    } else {
        None
    }
}

/// Computes the minimum-symbol sequence over sets A, B and C by backward
/// dynamic programming: `cost[i][s]` is the fewest symbols needed to encode
/// `bytes[i..]` when the active set is `s`, and `choice[i][s]` is the
/// transition that achieves it. Ties keep the first transition considered.
fn plan(bytes: &[u8]) -> Plan {
    let length = bytes.len();
    let mut cost = vec![[UNREACHABLE; SET_COUNT]; length + 1];
    cost[length] = [0; SET_COUNT];
    let mut choice = vec![[None; SET_COUNT]; length];

    for index in (0..length).rev() {
        let byte = bytes[index];
        let pair = digit_pair(bytes, index);

        // Set A: ASCII 32-95 directly, ASCII 0-31 via SHIFT or a latch to B.
        let mut best = UNREACHABLE;
        let mut step = None;
        if let Some(value) = Code128Set::A.value_of(byte) {
            best = 1 + cost[index + 1][0];
            step = Some(Step::Emit(value));
        } else if let Some(value) = Code128Set::B.value_of(byte) {
            best = 2 + cost[index + 1][0];
            step = Some(Step::Shift(value));
            let latch = 2 + cost[index + 1][1];
            if latch < best {
                best = latch;
                step = Some(Step::LatchEmit {
                    target: Code128Set::B,
                    value,
                });
            }
        }
        if let Some(pair_value) = pair {
            let latch_pair = 2 + cost[index + 2][2];
            if latch_pair < best {
                best = latch_pair;
                step = Some(Step::LatchPair(pair_value));
            }
        }
        cost[index][0] = best;
        choice[index][0] = step;

        // Set B: ASCII 32-127 directly, ASCII 0-31 via SHIFT or a latch to A.
        let mut best = UNREACHABLE;
        let mut step = None;
        if let Some(value) = Code128Set::B.value_of(byte) {
            best = 1 + cost[index + 1][1];
            step = Some(Step::Emit(value));
        } else if let Some(value) = Code128Set::A.value_of(byte) {
            best = 2 + cost[index + 1][1];
            step = Some(Step::Shift(value));
            let latch = 2 + cost[index + 1][0];
            if latch < best {
                best = latch;
                step = Some(Step::LatchEmit {
                    target: Code128Set::A,
                    value,
                });
            }
        }
        if let Some(pair_value) = pair {
            let latch_pair = 2 + cost[index + 2][2];
            if latch_pair < best {
                best = latch_pair;
                step = Some(Step::LatchPair(pair_value));
            }
        }
        cost[index][1] = best;
        choice[index][1] = step;

        // Set C: digit pairs directly; otherwise latch to B or A.
        let mut best = UNREACHABLE;
        let mut step = None;
        if let Some(pair_value) = pair {
            best = 1 + cost[index + 2][2];
            step = Some(Step::Pair(pair_value));
        }
        let latch_b = 1 + cost[index][1];
        if latch_b < best {
            best = latch_b;
            step = Some(Step::Latch {
                target: Code128Set::B,
            });
        }
        let latch_a = 1 + cost[index][0];
        if latch_a < best {
            best = latch_a;
            step = Some(Step::Latch {
                target: Code128Set::A,
            });
        }
        cost[index][2] = best;
        choice[index][2] = step;
    }

    // Start symbols: on an equal symbol count prefer B, then A, then C.
    // Start C only opens when the payload begins with a digit pair.
    let mut best = UNREACHABLE;
    let mut start = Code128Set::B;
    for candidate in [Code128Set::B, Code128Set::A, Code128Set::C] {
        if candidate == Code128Set::C && digit_pair(bytes, 0).is_none() {
            continue;
        }
        let total = 1 + cost[0][set_index(candidate)];
        if total < best {
            best = total;
            start = candidate;
        }
    }

    let mut symbols = Vec::new();
    let mut index = 0;
    let mut set = start;
    while index < length {
        let step = choice[index][set_index(set)]
            .expect("every reachable position has a chosen transition");
        match step {
            Step::Emit(value) => {
                symbols.push(value);
                index += 1;
            }
            Step::Pair(value) => {
                symbols.push(value);
                index += 2;
            }
            Step::Shift(value) => {
                symbols.push(SHIFT);
                symbols.push(value);
                index += 1;
            }
            Step::LatchEmit { target, value } => {
                symbols.push(latch_value(target));
                symbols.push(value);
                index += 1;
                set = target;
            }
            Step::LatchPair(value) => {
                symbols.push(CODE_C);
                symbols.push(value);
                index += 2;
                set = Code128Set::C;
            }
            Step::Latch { target } => {
                symbols.push(latch_value(target));
                set = target;
            }
        }
    }
    Plan { start, symbols }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(pattern: &[bool]) -> String {
        crate::bar::module_string(pattern)
    }

    #[test]
    fn symbol_table_is_structurally_sound() {
        assert_eq!(SYMBOL_PATTERNS.len(), 106);
        let mut seen = std::collections::BTreeSet::new();
        for (value, pattern) in SYMBOL_PATTERNS.iter().enumerate() {
            assert_eq!(
                pattern.iter().map(|&w| usize::from(w)).sum::<usize>(),
                11,
                "symbol value {value} must span 11 modules"
            );
            assert!(
                pattern.iter().all(|&w| (1..=4).contains(&w)),
                "symbol value {value} uses widths 1 to 4"
            );
            assert!(
                seen.insert(*pattern),
                "symbol value {value} repeats a pattern"
            );
            let modules = symbol_modules(value as u8).unwrap();
            assert_eq!(modules.len(), 11);
            assert!(modules[0], "symbol value {value} starts with a bar");
            // Six elements — three bars and three spaces — alternating.
            let mut runs: Vec<(bool, usize)> = Vec::new();
            for &dark in &modules {
                match runs.last_mut() {
                    Some(last) if last.0 == dark => last.1 += 1,
                    _ => runs.push((dark, 1)),
                }
            }
            assert_eq!(runs.len(), 6, "symbol value {value} has six elements");
            for pair in runs.windows(2) {
                assert_ne!(
                    pair[0].0, pair[1].0,
                    "symbol value {value} must alternate bar and space"
                );
            }
        }
        assert_eq!(
            SYMBOL_PATTERNS[0..3],
            [[2, 1, 2, 2, 2, 2], [2, 2, 2, 1, 2, 2], [2, 2, 2, 2, 2, 1]]
        );
        assert_eq!(
            STOP_PATTERN.iter().map(|&w| usize::from(w)).sum::<usize>(),
            13
        );
        assert_eq!(STOP_PATTERN.len(), 7);
        assert_eq!(bits(&stop_modules()), "1100011101011");
        assert!(symbol_modules(STOP).is_none());
        assert!(symbol_modules(255).is_none());
    }

    #[test]
    fn known_symbol_module_patterns() {
        assert_eq!(bits(&symbol_modules(0).unwrap()), "11011001100");
        assert_eq!(bits(&symbol_modules(17).unwrap()), "10011100110");
        assert_eq!(bits(&symbol_modules(33).unwrap()), "10100011000");
        assert_eq!(bits(&symbol_modules(START_A).unwrap()), "11010000100");
        assert_eq!(bits(&symbol_modules(START_B).unwrap()), "11010010000");
        assert_eq!(bits(&symbol_modules(START_C).unwrap()), "11010011100");
    }

    #[test]
    fn set_value_mapping_follows_the_standard() {
        // Set B: ASCII 32 -> 0, 'A' -> 33, 'a' -> 65, DEL -> 95.
        assert_eq!(Code128Set::B.value_of(b' '), Some(0));
        assert_eq!(Code128Set::B.value_of(b'A'), Some(33));
        assert_eq!(Code128Set::B.value_of(b'a'), Some(65));
        assert_eq!(Code128Set::B.value_of(127), Some(95));
        assert_eq!(Code128Set::B.value_of(31), None);
        // Set A: control characters sit above ASCII 32-95.
        assert_eq!(Code128Set::A.value_of(0), Some(64));
        assert_eq!(Code128Set::A.value_of(31), Some(95));
        assert_eq!(Code128Set::A.value_of(b' '), Some(0));
        assert_eq!(Code128Set::A.value_of(96), None);
        assert_eq!(Code128Set::A.value_of(b'a'), None);
        // Set C has no single-byte mapping.
        assert_eq!(Code128Set::C.value_of(b'0'), None);
        assert_eq!(Code128Set::A.name(), "A");
        assert_eq!(Code128Set::B.name(), "B");
        assert_eq!(Code128Set::C.name(), "C");
        assert_eq!(Code128Set::A.start_value(), START_A);
        assert_eq!(Code128Set::B.start_value(), START_B);
        assert_eq!(Code128Set::C.start_value(), START_C);
    }

    #[test]
    fn checksum_weights_symbols_from_one() {
        // Start B + "HELLO" (H=40, E=37, L=44, L=44, O=47):
        // 104 + 40 + 2*37 + 3*44 + 4*44 + 5*47 = 761; 761 mod 103 = 40.
        assert_eq!(checksum(START_B, &[40, 37, 44, 44, 47]), 40);
        // Start C + "123456" (12, 34, 56):
        // 105 + 12 + 2*34 + 3*56 = 353; 353 mod 103 = 44.
        assert_eq!(checksum(START_C, &[12, 34, 56]), 44);
        // Start C + "1234" (12, 34): 105 + 12 + 68 = 185; 185 mod 103 = 82.
        assert_eq!(checksum(START_C, &[12, 34]), 82);
        assert_eq!(checksum(START_A, &[]), 103 % 103);
        // Large inputs fold modulo 103 without overflowing.
        let long = vec![102u8; 10_000];
        assert!(checksum(START_B, &long) < CHECKSUM_MODULUS);
    }

    #[test]
    fn auto_encoding_picks_the_shortest_set_sequence() {
        // All digits of even length go through set C.
        let digits = Code128::encode("123456").unwrap();
        assert_eq!(digits.start_set(), Code128Set::C);
        assert_eq!(digits.symbols(), &[12, 34, 56]);
        assert_eq!(digits.checksum(), 44);

        // Three digits: three symbols in set B beat C's pair-plus-switch.
        let three = Code128::encode("123").unwrap();
        assert_eq!(three.start_set(), Code128Set::B);
        assert_eq!(three.symbols(), &[17, 18, 19]);
        assert_eq!(three.checksum(), 8);

        // Printable text uses set B.
        let hello = Code128::encode("HELLO").unwrap();
        assert_eq!(hello.start_set(), Code128Set::B);
        assert_eq!(hello.symbols(), &[40, 37, 44, 44, 47]);
        assert_eq!(hello.checksum(), 40);

        // A control character switches to set A.
        let control = Code128::encode("\u{0001}A").unwrap();
        assert_eq!(control.start_set(), Code128Set::A);
        assert_eq!(control.symbols(), &[65, 33]);
        assert_eq!(control.checksum(), 28);

        // An isolated control character inside set B text is SHIFTed.
        let shifted = Code128::encode("a\u{0001}a").unwrap();
        assert_eq!(shifted.start_set(), Code128Set::B);
        assert_eq!(shifted.symbols(), &[65, 98, 65, 65]);
        assert_eq!(shifted.checksum(), 99);

        // A digit run of four inside set B text latches to C and back.
        let latched = Code128::encode("ABC1234").unwrap();
        assert_eq!(latched.start_set(), Code128Set::B);
        assert_eq!(latched.symbols(), &[33, 34, 35, 99, 12, 34]);
        assert_eq!(latched.checksum(), 43);

        // Three digits after text stay in set B.
        let stayed = Code128::encode("ABC123").unwrap();
        assert_eq!(stayed.start_set(), Code128Set::B);
        assert_eq!(stayed.symbols(), &[33, 34, 35, 17, 18, 19]);
        assert_eq!(stayed.checksum(), 67);

        // Two digits followed by text stay in set B on the symbol-count tie.
        assert_eq!(Code128::encode("12").unwrap().start_set(), Code128Set::C);
        assert_eq!(Code128::encode("12a").unwrap().start_set(), Code128Set::B);
    }

    #[test]
    fn encode_rejects_empty_and_non_ascii_input() {
        let empty = Code128::encode("").expect_err("empty data is rejected");
        assert_eq!(empty.code(), Some("empty-data"));
        let non_ascii = Code128::encode("h\u{00e9}llo").expect_err("non-ASCII is rejected");
        assert_eq!(non_ascii.code(), Some("invalid-character"));
        assert!(non_ascii.to_string().contains("0xC3"));
        let euro = Code128::encode("\u{20ac}").expect_err("non-ASCII is rejected");
        assert_eq!(euro.code(), Some("invalid-character"));
    }

    #[test]
    fn width_and_module_count_agree() {
        for payload in ["A", "HELLO", "123456", "ABC1234", "\u{0000}\u{001f}"] {
            let symbol = Code128::encode(payload).unwrap();
            let modules = symbol.modules();
            assert_eq!(modules.len(), symbol.width());
            assert_eq!(
                modules.len(),
                11 * (symbol.values().len() - 1) + 13,
                "{payload}"
            );
            let bars = symbol.to_bars().unwrap();
            assert_eq!(bars.width(), symbol.width());
            assert_eq!(bars.to_module_string(), symbol.to_module_string());
            assert_eq!(bars.quiet_zone, QuietZone::symmetric(10));
            assert_eq!(
                bars.checksum,
                Some(Checksum::new(
                    ChecksumAlgorithm::Modulo103,
                    u16::from(symbol.checksum())
                ))
            );
            assert_eq!(symbol.quiet_zone(), QuietZone::symmetric(10));
        }
    }

    #[test]
    fn full_ascii_range_round_trips_through_the_super_model() {
        let payload: String = (0u8..=127).map(char::from).collect();
        let symbol = Code128::encode(&payload).unwrap();
        let bars = symbol.to_bars().unwrap();
        assert_eq!(bars.data, payload);
        let decoded = Code128::from_bars(&bars).unwrap();
        assert_eq!(decoded, symbol);
        assert_eq!(decoded.data(), payload);
    }

    #[test]
    fn from_bars_reports_malformed_symbols() {
        let bars = Code128::encode("HELLO").unwrap().to_bars().unwrap();

        let mut foreign = bars.clone();
        foreign.symbology = Symbology::Code39;
        assert_eq!(
            Code128::from_bars(&foreign).unwrap_err().code(),
            Some("symbology")
        );

        let mut narrow = bars.clone();
        narrow.quiet_zone = QuietZone::symmetric(4);
        assert_eq!(
            Code128::from_bars(&narrow).unwrap_err().code(),
            Some("quiet-zone")
        );

        let mut short = bars.clone();
        short.modules.truncate(30);
        assert_eq!(
            Code128::from_bars(&short).unwrap_err().code(),
            Some("invalid-length")
        );

        let mut bad_stop = bars.clone();
        let last = bad_stop.modules.len() - 1;
        bad_stop.modules[last] = false;
        assert_eq!(
            Code128::from_bars(&bad_stop).unwrap_err().code(),
            Some("stop-symbol")
        );

        // Replace the check symbol with the next value so the checksum is wrong.
        let mut bad_check = bars.clone();
        let check_start = bad_check.modules.len() - 13 - 11;
        let replacement = symbol_modules((bars.checksum.unwrap().value as u8 + 1) % 103).unwrap();
        bad_check.modules[check_start..check_start + 11].copy_from_slice(&replacement);
        assert_eq!(
            Code128::from_bars(&bad_check).unwrap_err().code(),
            Some("checksum")
        );

        // Start symbol plus check symbol plus stop carries no data.
        let empty = Bars {
            symbology: Symbology::Code128,
            data: String::new(),
            modules: {
                let mut modules = Vec::new();
                modules.extend_from_slice(&symbol_modules(START_B).unwrap());
                modules.extend_from_slice(&symbol_modules(checksum(START_B, &[])).unwrap());
                modules.extend_from_slice(&stop_modules());
                modules
            },
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: Some(Checksum::new(ChecksumAlgorithm::Modulo103, 104 % 103)),
        };
        assert_eq!(
            Code128::from_bars(&empty).unwrap_err().code(),
            Some("empty-data")
        );

        // A bad start symbol is rejected.
        let mut bad_start = bars.clone();
        let reset = symbol_modules(0).unwrap();
        bad_start.modules[..11].copy_from_slice(&reset);
        assert_eq!(
            Code128::from_bars(&bad_start).unwrap_err().code(),
            Some("start-symbol")
        );

        // A pattern that is no symbol at all is rejected.
        let mut garbage = bars.clone();
        garbage.modules[..11].copy_from_slice(&[true; 11]);
        assert_eq!(
            Code128::from_bars(&garbage).unwrap_err().code(),
            Some("invalid-symbol")
        );
    }

    #[test]
    fn from_bars_rejects_function_symbols_it_does_not_model() {
        let symbols = [FNC1];
        let mut modules = Vec::new();
        modules.extend_from_slice(&symbol_modules(START_B).unwrap());
        modules.extend_from_slice(&symbol_modules(FNC1).unwrap());
        modules.extend_from_slice(&symbol_modules(checksum(START_B, &symbols)).unwrap());
        modules.extend_from_slice(&stop_modules());
        let bars = Bars {
            symbology: Symbology::Code128,
            data: String::new(),
            modules,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: Some(Checksum::new(ChecksumAlgorithm::Modulo103, 0)),
        };
        assert_eq!(
            Code128::from_bars(&bars).unwrap_err().code(),
            Some("unsupported-symbol")
        );
    }

    #[test]
    fn shift_must_be_followed_by_a_data_symbol() {
        // Start B, SHIFT, then a latch value: no data symbol follows SHIFT.
        let symbols = [SHIFT, CODE_A];
        let mut modules = Vec::new();
        modules.extend_from_slice(&symbol_modules(START_B).unwrap());
        modules.extend_from_slice(&symbol_modules(SHIFT).unwrap());
        modules.extend_from_slice(&symbol_modules(CODE_A).unwrap());
        modules.extend_from_slice(&symbol_modules(checksum(START_B, &symbols)).unwrap());
        modules.extend_from_slice(&stop_modules());
        let bars = Bars {
            symbology: Symbology::Code128,
            data: String::new(),
            modules,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: Some(Checksum::new(ChecksumAlgorithm::Modulo103, 0)),
        };
        assert_eq!(Code128::from_bars(&bars).unwrap_err().code(), Some("shift"));

        // A trailing SHIFT with nothing after it.
        let symbols = [SHIFT];
        let mut modules = Vec::new();
        modules.extend_from_slice(&symbol_modules(START_B).unwrap());
        modules.extend_from_slice(&symbol_modules(SHIFT).unwrap());
        modules.extend_from_slice(&symbol_modules(checksum(START_B, &symbols)).unwrap());
        modules.extend_from_slice(&stop_modules());
        let bars = Bars {
            symbology: Symbology::Code128,
            data: String::new(),
            modules,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: Some(Checksum::new(ChecksumAlgorithm::Modulo103, 0)),
        };
        assert_eq!(Code128::from_bars(&bars).unwrap_err().code(), Some("shift"));
    }
}
