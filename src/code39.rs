//! Code 39 (ISO/IEC 16388): the format model, the basic 43-character
//! encoder and decoder, and the module patterns.
//!
//! Basic Code 39 encodes 43 characters — digits, uppercase letters and
//! `- . space $ / + %` — as nine elements per character (five bars and four
//! spaces), three of them wide and six narrow, with a one-module
//! inter-character gap. The `*` character delimit the symbol at both ends
//! and is not a data character. This crate implements the basic form: the
//! optional modulo-43 check character and the extended (full ASCII) mapping
//! are not applied.
//!
//! The wide-to-narrow ratio is 3:1 (three modules to one), inside the
//! 2.0–3.0 range ISO/IEC 16388 permits.

use crate::bar::{module_string, Bars, QuietZone, Symbology};
use crate::projection::{FromBars, LossReport, ToBars};

/// The 43 data characters of basic Code 39, in encoding-table order.
pub const ALPHABET: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";

/// The nine-element wide/narrow patterns of [`ALPHABET`], in the same order.
///
/// The nine least-significant bits correspond to the nine elements (bar,
/// space, bar, space, bar, space, bar, space, bar), most-significant bit
/// first; a set bit is a wide element and a clear bit a narrow one. Each
/// pattern has exactly three wide elements.
pub const CHARACTER_ENCODINGS: [u16; 43] = [
    0x034, 0x121, 0x061, 0x160, 0x031, 0x130, 0x070, 0x025, 0x124, 0x064, // 0-9
    0x109, 0x049, 0x148, 0x019, 0x118, 0x058, 0x00D, 0x10C, 0x04C, 0x01C, // A-J
    0x103, 0x043, 0x142, 0x013, 0x112, 0x052, 0x007, 0x106, 0x046, 0x016, // K-T
    0x181, 0x0C1, 0x1C0, 0x091, 0x190, 0x0D0, 0x085, 0x184, 0x0C4, 0x0A8, // U-$
    0x0A2, 0x08A, 0x02A, // /-%
];

/// The nine-element pattern of the `*` start/stop character.
pub const ASTERISK_ENCODING: u16 = 0x094;

/// The width of a narrow element, in modules.
pub const NARROW_MODULES: u8 = 1;
/// The width of a wide element, in modules (a 3:1 ratio).
pub const WIDE_MODULES: u8 = 3;
/// The width of the inter-character gap, in modules.
pub const INTERCHARACTER_GAP: u8 = 1;
/// The quiet zone required on each side of a Code 39 symbol, in modules.
pub const QUIET_ZONE: QuietZone = QuietZone::symmetric(10);

/// The modules one character spans at the crate's 3:1 wide-to-narrow ratio:
/// six narrow elements and three wide elements.
const CHARACTER_MODULES: usize = 15;

/// The nine wide/narrow element pattern of a basic Code 39 data character
/// (`true` = wide, in bar/space order starting with a bar), or `None` when
/// the character is outside the 43-character alphabet.
#[must_use]
pub fn character_encoding(ch: char) -> Option<u16> {
    if !ch.is_ascii() {
        return None;
    }
    ALPHABET
        .find(ch)
        .and_then(|index| CHARACTER_ENCODINGS.get(index).copied())
}

/// The nine wide/narrow element pattern of the `*` start/stop character.
#[must_use]
pub const fn asterisk_encoding() -> u16 {
    ASTERISK_ENCODING
}

/// Expands a nine-element wide/narrow pattern into its modules at the
/// crate's narrow and wide widths: elements alternate dark and light from a
/// dark bar.
fn pattern_modules(pattern: u16) -> [bool; CHARACTER_MODULES] {
    let mut modules = [false; CHARACTER_MODULES];
    let mut offset = 0;
    for element in 0..9 {
        let wide = (pattern >> (8 - element)) & 1 == 1;
        let width = usize::from(if wide { WIDE_MODULES } else { NARROW_MODULES });
        let dark = element % 2 == 0;
        for slot in &mut modules[offset..offset + width] {
            *slot = dark;
        }
        offset += width;
    }
    debug_assert_eq!(offset, CHARACTER_MODULES);
    modules
}

/// The 15-module pattern of a data character at the crate's 3:1
/// wide-to-narrow ratio, or `None` when the character is outside the basic
/// Code 39 alphabet.
#[must_use]
pub fn character_modules(ch: char) -> Option<[bool; CHARACTER_MODULES]> {
    character_encoding(ch).map(pattern_modules)
}

/// The 15-module pattern of the `*` start/stop character.
#[must_use]
pub fn start_stop_modules() -> [bool; CHARACTER_MODULES] {
    pattern_modules(ASTERISK_ENCODING)
}

/// An encoded basic Code 39 symbol: the data characters between the `*`
/// delimiters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code39 {
    data: String,
}

impl Code39 {
    /// Encodes `data` as basic Code 39.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when `data` is empty (`empty-data`) or
    /// holds a character outside the basic 43-character alphabet — including
    /// lowercase letters and `*` (`invalid-character`).
    pub fn encode(data: &str) -> Result<Self, LossReport> {
        if data.is_empty() {
            return Err(LossReport::loss(
                "empty-data",
                "Code 39 needs at least one data character",
            ));
        }
        for (index, ch) in data.chars().enumerate() {
            if character_encoding(ch).is_none() {
                return Err(LossReport::loss(
                    "invalid-character",
                    format!(
                        "character {ch:?} at position {index} is outside the basic Code 39 alphabet (0-9, A-Z, space, -, ., $, /, +, %)"
                    ),
                ));
            }
        }
        Ok(Code39 {
            data: data.to_string(),
        })
    }

    /// The data characters (the `*` delimiters are not part of the data).
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }

    /// The symbol width in modules, without the quiet zone: 15 modules per
    /// character (including both `*` delimiters: 16·n + 31 for n data
    /// characters) plus the one-module inter-character gaps.
    #[must_use]
    pub fn width(&self) -> usize {
        let characters = self.data.chars().count();
        16 * characters + 31
    }

    /// The resolved module row (`true` dark), without the quiet zone.
    #[must_use]
    pub fn modules(&self) -> Vec<bool> {
        let mut modules = Vec::with_capacity(self.width());
        let gap = std::iter::repeat(false).take(usize::from(INTERCHARACTER_GAP));
        modules.extend_from_slice(&start_stop_modules());
        for ch in self.data.chars() {
            modules.extend(gap.clone());
            if let Some(pattern) = character_modules(ch) {
                modules.extend_from_slice(&pattern);
            }
        }
        modules.extend(gap);
        modules.extend_from_slice(&start_stop_modules());
        modules
    }

    /// The module row as a `1`/`0` string (`1` dark, `0` light).
    #[must_use]
    pub fn to_module_string(&self) -> String {
        module_string(&self.modules())
    }

    /// The quiet zone a Code 39 symbol requires on each side.
    #[must_use]
    pub fn quiet_zone(&self) -> QuietZone {
        QUIET_ZONE
    }
}

impl ToBars for Code39 {
    fn to_bars(&self) -> Result<Bars, LossReport> {
        Bars::new(
            Symbology::Code39,
            self.data.clone(),
            self.modules(),
            QUIET_ZONE,
            None,
        )
    }
}

impl FromBars for Code39 {
    fn from_bars(bars: &Bars) -> Result<Self, LossReport> {
        if bars.symbology != Symbology::Code39 {
            return Err(LossReport::loss(
                "symbology",
                format!(
                    "a {} symbol cannot be read as Code 39",
                    bars.symbology.title()
                ),
            ));
        }
        if !bars.quiet_zone.covers(QUIET_ZONE) {
            return Err(LossReport::loss(
                "quiet-zone",
                format!(
                    "Code 39 needs a quiet zone of at least {} modules on each side, got {}/{}",
                    QUIET_ZONE.left, bars.quiet_zone.left, bars.quiet_zone.right
                ),
            ));
        }
        let runs = element_runs(&bars.modules);
        if runs.len() < 19 || (runs.len() + 1) % 10 != 0 {
            return Err(LossReport::loss(
                "invalid-length",
                format!(
                    "a Code 39 symbol is 9-element characters joined by one-module gaps, not {} elements",
                    runs.len()
                ),
            ));
        }
        let character_count = (runs.len() + 1) / 10;
        let narrow = usize::from(NARROW_MODULES);
        let wide = usize::from(WIDE_MODULES);
        let gap = usize::from(INTERCHARACTER_GAP);
        let mut text = String::with_capacity(character_count);
        for character_index in 0..character_count {
            let start = character_index * 10;
            let mut pattern = 0u16;
            for (element, &(dark, width)) in runs[start..start + 9].iter().enumerate() {
                if dark != (element % 2 == 0) {
                    return Err(LossReport::loss(
                        "invalid-element",
                        format!(
                            "Code 39 element {} of character {character_index} does not alternate bar and space",
                            element + 1
                        ),
                    ));
                }
                if width == narrow {
                    continue;
                }
                if width == wide {
                    pattern |= 1 << (8 - element);
                } else {
                    return Err(LossReport::loss(
                        "invalid-element",
                        format!(
                            "Code 39 element {} of character {character_index} is {width} modules wide; expected {narrow} or {wide}",
                            element + 1
                        ),
                    ));
                }
            }
            let ch = if pattern == ASTERISK_ENCODING {
                '*'
            } else {
                CHARACTER_ENCODINGS
                    .iter()
                    .position(|&encoding| encoding == pattern)
                    .map(|index| char::from(ALPHABET.as_bytes()[index]))
                    .ok_or_else(|| {
                        LossReport::loss(
                            "invalid-character",
                            format!("wide/narrow pattern {pattern:09b} is not a Code 39 character"),
                        )
                    })?
            };
            text.push(ch);
            if character_index + 1 < character_count {
                let (dark, width) = runs[start + 9];
                if dark || width != gap {
                    return Err(LossReport::loss(
                        "intercharacter-gap",
                        format!(
                            "the inter-character gap after character {character_index} is {width} {} modules, not {gap} light modules",
                            if dark { "dark" } else { "light" }
                        ),
                    ));
                }
            }
        }
        if !text.starts_with('*') {
            return Err(LossReport::loss(
                "start-stop",
                "a Code 39 symbol starts with the * character",
            ));
        }
        if !text.ends_with('*') {
            return Err(LossReport::loss(
                "start-stop",
                "a Code 39 symbol ends with the * character",
            ));
        }
        let data = &text[1..text.len() - 1];
        if data.contains('*') {
            return Err(LossReport::loss(
                "invalid-structure",
                "an inner * is not a Code 39 data character",
            ));
        }
        if data.is_empty() {
            return Err(LossReport::loss(
                "empty-data",
                "the Code 39 symbol carries no data characters",
            ));
        }
        Ok(Code39 {
            data: data.to_string(),
        })
    }
}

/// Run-length encodes a module row into `(dark, width)` runs.
fn element_runs(modules: &[bool]) -> Vec<(bool, usize)> {
    let mut runs: Vec<(bool, usize)> = Vec::new();
    for &dark in modules {
        match runs.last_mut() {
            Some(last) if last.0 == dark => last.1 += 1,
            _ => runs.push((dark, 1)),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphabet_and_table_are_consistent() {
        assert_eq!(ALPHABET.chars().count(), 43);
        assert_eq!(CHARACTER_ENCODINGS.len(), 43);
        assert!(ALPHABET.is_ascii());
        assert_eq!(&ALPHABET[..10], "0123456789");
        assert_eq!(&ALPHABET[10..36], "ABCDEFGHIJKLMNOPQRSTUVWXYZ");

        let mut seen = std::collections::BTreeSet::new();
        for (index, &encoding) in CHARACTER_ENCODINGS.iter().enumerate() {
            assert!(
                encoding < 0x200,
                "encoding of {} fits in nine bits",
                ALPHABET.as_bytes()[index] as char
            );
            assert_eq!(
                encoding.count_ones(),
                3,
                "encoding of {} has three wide elements",
                ALPHABET.as_bytes()[index] as char
            );
            assert!(seen.insert(encoding), "encodings are distinct");
        }
        assert_eq!(seen.len(), 43);
        assert!(
            seen.insert(ASTERISK_ENCODING),
            "* is distinct from the data characters"
        );
        assert_eq!(ASTERISK_ENCODING.count_ones(), 3);
        assert_eq!(asterisk_encoding(), 0x094);

        // Spot checks against the standard's table.
        assert_eq!(character_encoding('0'), Some(0x034));
        assert_eq!(character_encoding('9'), Some(0x064));
        assert_eq!(character_encoding('A'), Some(0x109));
        assert_eq!(character_encoding('-'), Some(0x085));
        assert_eq!(character_encoding('%'), Some(0x02A));
        assert_eq!(character_encoding('*'), None);
        assert_eq!(character_encoding('a'), None);
        assert_eq!(character_encoding('\u{00e9}'), None);
        assert_eq!(character_encoding(' '), Some(0x0C4));
    }

    #[test]
    fn character_modules_expand_wide_and_narrow_elements() {
        // 'A' = 100001001: wide bar, narrow space, narrow bar, narrow space,
        // narrow bar, wide space, narrow bar, narrow space, wide bar.
        let a = character_modules('A').unwrap();
        assert_eq!(module_string(&a), "111010100010111");
        // '0' = 000110100.
        assert_eq!(
            module_string(&character_modules('0').unwrap()),
            "101000111011101"
        );
        // '*' = 010010100.
        assert_eq!(module_string(&start_stop_modules()), "100010111011101");
        assert_eq!(start_stop_modules().len(), 15);
        assert!(character_modules('*').is_none());
        assert!(character_modules('a').is_none());
    }

    #[test]
    fn width_formula_matches_the_module_row() {
        for (payload, expected_width) in [("A", 47), ("HELLO", 111), ("0", 47)] {
            let symbol = Code39::encode(payload).unwrap();
            assert_eq!(symbol.width(), expected_width, "{payload}");
            assert_eq!(symbol.modules().len(), expected_width, "{payload}");
            assert_eq!(symbol.to_module_string().len(), expected_width, "{payload}");
            assert_eq!(symbol.quiet_zone(), QuietZone::symmetric(10));
        }
        // The single-character vector "*A*".
        let symbol = Code39::encode("A").unwrap();
        assert_eq!(
            symbol.to_module_string(),
            "10001011101110101110101000101110100010111011101"
        );
    }

    #[test]
    fn encode_rejects_empty_and_out_of_alphabet_input() {
        assert_eq!(
            Code39::encode("").expect_err("empty data").code(),
            Some("empty-data")
        );
        for payload in ["abc", "A*B", "*", "A_B", "A\u{00e9}"] {
            let error = Code39::encode(payload).expect_err("outside the alphabet");
            assert_eq!(error.code(), Some("invalid-character"), "{payload}");
        }
    }

    #[test]
    fn every_alphabet_character_round_trips_through_the_super_model() {
        let symbol = Code39::encode(ALPHABET).unwrap();
        let bars = symbol.to_bars().unwrap();
        assert_eq!(bars.symbology, Symbology::Code39);
        assert_eq!(bars.data, ALPHABET);
        assert_eq!(bars.modules, symbol.modules());
        assert_eq!(bars.quiet_zone, QuietZone::symmetric(10));
        assert_eq!(bars.checksum, None);
        assert_eq!(bars.width(), 16 * 43 + 31);
        let decoded = Code39::from_bars(&bars).unwrap();
        assert_eq!(decoded, symbol);
    }

    #[test]
    fn from_bars_reports_malformed_symbols() {
        let bars = Code39::encode("AB").unwrap().to_bars().unwrap();

        let mut foreign = bars.clone();
        foreign.symbology = Symbology::Code128;
        assert_eq!(
            Code39::from_bars(&foreign).unwrap_err().code(),
            Some("symbology")
        );

        let mut narrow = bars.clone();
        narrow.quiet_zone = QuietZone::symmetric(9);
        assert_eq!(
            Code39::from_bars(&narrow).unwrap_err().code(),
            Some("quiet-zone")
        );

        let mut short = bars.clone();
        short.modules.truncate(bars.modules.len() - 5);
        assert_eq!(
            Code39::from_bars(&short).unwrap_err().code(),
            Some("invalid-length")
        );

        // A module row that is not a sequence of 9-element characters joined
        // by one-module gaps is rejected as an invalid length.
        let mut odd_width = bars.clone();
        let mut modules = start_stop_modules().to_vec();
        modules.push(true); // extends the final 3-module bar of '*' to 4
        odd_width.modules = modules;
        assert_eq!(
            Code39::from_bars(&odd_width).unwrap_err().code(),
            Some("invalid-length")
        );

        // Stretch one element inside the first character to two modules.
        let mut stretched = bars.clone();
        let mut rebuilt = Vec::new();
        // '*' modules are 15; make its first bar (3 modules) 4 wide instead.
        let mut first = start_stop_modules().to_vec();
        first.insert(0, true);
        rebuilt.extend_from_slice(&first);
        rebuilt.extend_from_slice(&bars.modules[15..]);
        stretched.modules = rebuilt;
        assert_eq!(
            Code39::from_bars(&stretched).unwrap_err().code(),
            Some("invalid-element")
        );

        // A missing start character.
        let a_pattern = character_modules('A').unwrap();
        let mut missing_start = Vec::new();
        for ch in ['A', 'B', '*'] {
            if !missing_start.is_empty() {
                missing_start.push(false);
            }
            missing_start.extend_from_slice(&if ch == '*' {
                start_stop_modules()
            } else {
                character_modules(ch).unwrap()
            });
        }
        let no_start = Bars {
            symbology: Symbology::Code39,
            data: String::new(),
            modules: missing_start,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: None,
        };
        assert_eq!(
            Code39::from_bars(&no_start).unwrap_err().code(),
            Some("start-stop")
        );

        // A missing stop character.
        let mut missing_stop = Vec::new();
        for (index, ch) in ['*', 'A', 'B'].into_iter().enumerate() {
            if index > 0 {
                missing_stop.push(false);
            }
            if ch == '*' {
                missing_stop.extend_from_slice(&start_stop_modules());
            } else {
                missing_stop.extend_from_slice(&character_modules(ch).unwrap());
            }
        }
        let no_stop = Bars {
            symbology: Symbology::Code39,
            data: String::new(),
            modules: missing_stop,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: None,
        };
        assert_eq!(
            Code39::from_bars(&no_stop).unwrap_err().code(),
            Some("start-stop")
        );

        // An inner '*' is not a data character.
        let mut inner = Vec::new();
        for (index, ch) in ['*', 'A', '*', 'B', '*'].into_iter().enumerate() {
            if index > 0 {
                inner.push(false);
            }
            if ch == '*' {
                inner.extend_from_slice(&start_stop_modules());
            } else {
                inner.extend_from_slice(&character_modules(ch).unwrap());
            }
        }
        let inner_star = Bars {
            symbology: Symbology::Code39,
            data: String::new(),
            modules: inner,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: None,
        };
        assert_eq!(
            Code39::from_bars(&inner_star).unwrap_err().code(),
            Some("invalid-structure")
        );

        // Two '*' delimiters with no data between them.
        let mut empty = Vec::new();
        empty.extend_from_slice(&start_stop_modules());
        empty.push(false);
        empty.extend_from_slice(&start_stop_modules());
        let empty_data = Bars {
            symbology: Symbology::Code39,
            data: String::new(),
            modules: empty,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: None,
        };
        assert_eq!(
            Code39::from_bars(&empty_data).unwrap_err().code(),
            Some("empty-data")
        );

        // A 9-element pattern that is not a character.
        let mut unknown = Vec::new();
        unknown.extend_from_slice(&start_stop_modules());
        unknown.push(false);
        // 111111111 would be nine wide elements; build nine elements with
        // six wide ones (not a Code 39 character).
        for element in 0..9 {
            let wide = element < 6;
            let dark = element % 2 == 0;
            let width = if wide { 3 } else { 1 };
            unknown.extend(std::iter::repeat(dark).take(width));
        }
        unknown.push(false);
        unknown.extend_from_slice(&start_stop_modules());
        let unknown_char = Bars {
            symbology: Symbology::Code39,
            data: String::new(),
            modules: unknown,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: None,
        };
        assert_eq!(
            Code39::from_bars(&unknown_char).unwrap_err().code(),
            Some("invalid-character")
        );

        // A two-module inter-character gap is not one module.
        let mut gap = Vec::new();
        gap.extend_from_slice(&start_stop_modules());
        gap.extend(std::iter::repeat(false).take(2));
        gap.extend_from_slice(&a_pattern);
        gap.push(false);
        gap.extend_from_slice(&start_stop_modules());
        let bad_gap = Bars {
            symbology: Symbology::Code39,
            data: String::new(),
            modules: gap,
            rows: 1,
            quiet_zone: QUIET_ZONE,
            checksum: None,
        };
        assert_eq!(
            Code39::from_bars(&bad_gap).unwrap_err().code(),
            Some("intercharacter-gap")
        );
    }
}
