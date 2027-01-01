//! The GS1 retail symbols EAN-13 and UPC-A (ISO/IEC 15420 and the GS1 General
//! Specifications): check digits, guard patterns, digit encodings and the
//! `ToBars` / `FromBars` projection.
//!
//! Both symbols are 95 modules wide: a three-module start guard (`101`), six
//! seven-module digits, a five-module centre guard (`01010`), six
//! seven-module digits and a three-module end guard (`101`). EAN-13 adds a
//! thirteenth digit encoded as the L/G parity of the six left digits; UPC-A
//! has no parity digit.
//!
//! The ten L (odd parity) digit patterns are the standard's binary table;
//! the R (even parity) pattern of a digit is the complement of its L
//! pattern, and the G pattern is the reverse of the R pattern. The tables
//! are therefore computed from one ten-entry table rather than stored three
//! times.

use crate::bar::{module_string, Bars, Checksum, ChecksumAlgorithm, QuietZone, Symbology};
use crate::projection::{FromBars, LossReport, ToBars};

/// The width of an EAN-13 or UPC-A symbol in modules, quiet zones excluded.
pub const WIDTH: usize = 95;

/// The start and end guard pattern of EAN-13 and UPC-A (`101`).
pub const START_END_GUARD: [bool; 3] = [true, false, true];

/// The centre guard pattern of EAN-13 and UPC-A (`01010`).
pub const CENTRE_GUARD: [bool; 5] = [false, true, false, true, false];

/// The L/G parity pattern of the six left digits of EAN-13 for each first
/// digit 0–9 (`L` = odd parity, `G` = even parity).
pub const EAN13_PARITY: [&str; 10] = [
    "LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL",
    "LGGLGL",
];

/// The ten L (odd parity) digit patterns, seven bits each with the first
/// module in bit 6 (GS1 General Specifications). Every L pattern begins
/// with a light module and ends with a dark module.
const L_CODES: [u8; 10] = [
    0b0001101, 0b0011001, 0b0010011, 0b0111101, 0b0100011, 0b0110001, 0b0101111, 0b0111011,
    0b0110111, 0b0001011,
];

/// The seven-module encoding of an EAN/UPC digit: L (odd parity, left
/// half), G (even parity, left half of EAN-13) or R (even parity, right
/// half).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DigitEncoding {
    /// Odd parity, left half.
    L,
    /// Even parity, left half of EAN-13 (the reverse of the R pattern).
    G,
    /// Even parity, right half (the complement of the L pattern).
    R,
}

impl DigitEncoding {
    /// The encoding letter (`L`, `G`, `R`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            DigitEncoding::L => "L",
            DigitEncoding::G => "G",
            DigitEncoding::R => "R",
        }
    }
}

/// Reverses the seven bits of `code`.
fn reverse7(code: u8) -> u8 {
    let mut reversed = 0u8;
    for bit in 0..7 {
        if (code >> bit) & 1 == 1 {
            reversed |= 1 << (6 - bit);
        }
    }
    reversed
}

/// The seven-bit code of `digit` in `encoding`: L from the table, R as the
/// seven-bit complement of L, G as the reverse of R.
fn code_for(digit: u8, encoding: DigitEncoding) -> u8 {
    let l = L_CODES[usize::from(digit)];
    let r = l ^ 0x7F;
    match encoding {
        DigitEncoding::L => l,
        DigitEncoding::R => r,
        DigitEncoding::G => reverse7(r),
    }
}

fn expand7(code: u8) -> [bool; 7] {
    let mut modules = [false; 7];
    for (index, slot) in modules.iter_mut().enumerate() {
        *slot = (code >> (6 - index)) & 1 == 1;
    }
    modules
}

/// The seven-module pattern of `digit` (0–9) in the L, G or R encoding, or
/// `None` when `digit` is not a decimal digit.
#[must_use]
pub fn digit_modules(digit: u8, encoding: DigitEncoding) -> Option<[bool; 7]> {
    if digit > 9 {
        return None;
    }
    Some(expand7(code_for(digit, encoding)))
}

/// The GS1 modulo-10 check digit of a run of data digits: from the
/// rightmost data digit the weights alternate 3, 1, 3, 1, …
fn gs1_check_digit(data: &[u8]) -> u8 {
    let mut sum = 0u32;
    for (index, &digit) in data.iter().enumerate() {
        let weight = if (data.len() - 1 - index) % 2 == 0 {
            3
        } else {
            1
        };
        sum += u32::from(digit) * weight;
    }
    ((10 - sum % 10) % 10) as u8
}

/// The EAN-13 check digit of twelve data digits (0–9), as a digit 0–9.
///
/// The weights run 1, 3, 1, 3, … from the leftmost digit; the check digit
/// is the value that makes the weighted sum a multiple of ten.
#[must_use]
pub fn ean13_check_digit(data: &[u8; 12]) -> u8 {
    gs1_check_digit(data)
}

/// The UPC-A check digit of eleven data digits (0–9), as a digit 0–9.
///
/// The weights run 3, 1, 3, 1, … from the leftmost digit; the check digit
/// is the value that makes the weighted sum a multiple of ten.
#[must_use]
pub fn upca_check_digit(data: &[u8; 11]) -> u8 {
    gs1_check_digit(data)
}

/// Parses `N` or `N - 1` decimal digits from `text`, computing the last
/// digit with the GS1 modulo-10 rule when it is omitted and verifying it
/// when it is present.
fn parse_digits<const N: usize>(text: &str, title: &str) -> Result<[u8; N], LossReport> {
    let chars: Vec<char> = text.chars().collect();
    let length = chars.len();
    if length != N && length != N - 1 {
        return Err(LossReport::loss(
            "invalid-length",
            format!("{title} takes {} or {N} digits, got {length}", N - 1),
        ));
    }
    let mut digits = [0u8; N];
    for (index, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_digit() {
            return Err(LossReport::loss(
                "invalid-character",
                format!("{title} character {index} is {ch:?}, not a decimal digit"),
            ));
        }
        digits[index] = ch as u8 - b'0';
    }
    let check = gs1_check_digit(&digits[..N - 1]);
    if length == N {
        if digits[N - 1] != check {
            return Err(LossReport::loss(
                "checksum",
                format!("{title} check digit is {}, computed {check}", digits[N - 1]),
            ));
        }
    } else {
        digits[N - 1] = check;
    }
    Ok(digits)
}

/// An EAN-13 symbol: thirteen digits (the twelfth data digit plus the
/// check digit) and the 95-module encoding derived from them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ean13 {
    digits: [u8; 13],
}

impl Ean13 {
    /// The width of an EAN-13 symbol in modules, quiet zones excluded.
    pub const WIDTH: usize = WIDTH;

    /// The quiet zone EAN-13 requires: 11 modules on the left (under which
    /// the outside first digit is printed) and 7 on the right.
    pub const QUIET_ZONE: QuietZone = Symbology::Ean13.quiet_zone();

    /// Encodes a 12-digit GTIN-13 data string (computing the check digit) or
    /// a 13-digit string (verifying the check digit).
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when the string is not 12 or 13 digits
    /// (`invalid-length`), holds a non-digit (`invalid-character`), or a
    /// 13th digit disagrees with the computed check digit (`checksum`).
    pub fn encode(digits: &str) -> Result<Self, LossReport> {
        let digits = parse_digits::<13>(digits, "EAN-13")?;
        Self::from_digits(digits)
    }

    /// Builds an EAN-13 symbol from thirteen digits, verifying the check
    /// digit.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when a digit is above 9
    /// (`invalid-character`) or the check digit disagrees with the computed
    /// value (`checksum`).
    pub fn from_digits(digits: [u8; 13]) -> Result<Self, LossReport> {
        if let Some((index, digit)) = digits
            .iter()
            .copied()
            .enumerate()
            .find(|&(_, digit)| digit > 9)
        {
            return Err(LossReport::loss(
                "invalid-character",
                format!("EAN-13 digit {index} is {digit}, not a decimal digit"),
            ));
        }
        let check = gs1_check_digit(&digits[..12]);
        if digits[12] != check {
            return Err(LossReport::loss(
                "checksum",
                format!("EAN-13 check digit is {}, computed {check}", digits[12]),
            ));
        }
        Ok(Ean13 { digits })
    }

    /// The thirteen digits, check digit last.
    #[must_use]
    pub fn digits(&self) -> &[u8; 13] {
        &self.digits
    }

    /// The digits as a thirteen-character string.
    #[must_use]
    pub fn as_string(&self) -> String {
        digits_string(&self.digits)
    }

    /// The check digit (the thirteenth digit).
    #[must_use]
    pub fn check_digit(&self) -> u8 {
        self.digits[12]
    }

    /// The L/G parity pattern of the six left digits, which encodes the
    /// first digit.
    #[must_use]
    pub fn parity(&self) -> &'static str {
        EAN13_PARITY[usize::from(self.digits[0])]
    }

    /// The 95-module pattern of the symbol, quiet zones excluded.
    #[must_use]
    pub fn modules(&self) -> [bool; WIDTH] {
        let mut modules = [false; WIDTH];
        let mut offset = 0;
        modules[offset..offset + 3].copy_from_slice(&START_END_GUARD);
        offset += 3;
        let parity = self.parity().as_bytes();
        for (index, &par) in parity.iter().enumerate() {
            let encoding = if par == b'G' {
                DigitEncoding::G
            } else {
                DigitEncoding::L
            };
            modules[offset..offset + 7]
                .copy_from_slice(&expand7(code_for(self.digits[1 + index], encoding)));
            offset += 7;
        }
        modules[offset..offset + 5].copy_from_slice(&CENTRE_GUARD);
        offset += 5;
        for index in 0..6 {
            modules[offset..offset + 7]
                .copy_from_slice(&expand7(code_for(self.digits[7 + index], DigitEncoding::R)));
            offset += 7;
        }
        modules[offset..offset + 3].copy_from_slice(&START_END_GUARD);
        offset += 3;
        debug_assert_eq!(offset, WIDTH);
        modules
    }

    /// The 95-module pattern as a `1`/`0` string (`1` dark, `0` light).
    #[must_use]
    pub fn to_module_string(&self) -> String {
        module_string(&self.modules())
    }

    /// The quiet zone an EAN-13 symbol requires.
    #[must_use]
    pub fn quiet_zone(&self) -> QuietZone {
        Self::QUIET_ZONE
    }
}

/// A UPC-A symbol: twelve digits (eleven data digits plus the check digit)
/// and the 95-module encoding derived from them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpcA {
    digits: [u8; 12],
}

impl UpcA {
    /// The width of a UPC-A symbol in modules, quiet zones excluded.
    pub const WIDTH: usize = WIDTH;

    /// The quiet zone UPC-A requires: nine modules on each side.
    pub const QUIET_ZONE: QuietZone = Symbology::UpcA.quiet_zone();

    /// Encodes an 11-digit GTIN-12 data string (computing the check digit)
    /// or a 12-digit string (verifying the check digit).
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when the string is not 11 or 12 digits
    /// (`invalid-length`), holds a non-digit (`invalid-character`), or a
    /// 12th digit disagrees with the computed check digit (`checksum`).
    pub fn encode(digits: &str) -> Result<Self, LossReport> {
        let digits = parse_digits::<12>(digits, "UPC-A")?;
        Self::from_digits(digits)
    }

    /// Builds a UPC-A symbol from twelve digits, verifying the check digit.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] when a digit is above 9
    /// (`invalid-character`) or the check digit disagrees with the computed
    /// value (`checksum`).
    pub fn from_digits(digits: [u8; 12]) -> Result<Self, LossReport> {
        if let Some((index, digit)) = digits
            .iter()
            .copied()
            .enumerate()
            .find(|&(_, digit)| digit > 9)
        {
            return Err(LossReport::loss(
                "invalid-character",
                format!("UPC-A digit {index} is {digit}, not a decimal digit"),
            ));
        }
        let check = gs1_check_digit(&digits[..11]);
        if digits[11] != check {
            return Err(LossReport::loss(
                "checksum",
                format!("UPC-A check digit is {}, computed {check}", digits[11]),
            ));
        }
        Ok(UpcA { digits })
    }

    /// The twelve digits, check digit last.
    #[must_use]
    pub fn digits(&self) -> &[u8; 12] {
        &self.digits
    }

    /// The digits as a twelve-character string.
    #[must_use]
    pub fn as_string(&self) -> String {
        digits_string(&self.digits)
    }

    /// The check digit (the twelfth digit).
    #[must_use]
    pub fn check_digit(&self) -> u8 {
        self.digits[11]
    }

    /// The 95-module pattern of the symbol, quiet zones excluded: the start
    /// guard, six L digits, the centre guard, six R digits and the end
    /// guard.
    #[must_use]
    pub fn modules(&self) -> [bool; WIDTH] {
        let mut modules = [false; WIDTH];
        let mut offset = 0;
        modules[offset..offset + 3].copy_from_slice(&START_END_GUARD);
        offset += 3;
        for index in 0..6 {
            modules[offset..offset + 7]
                .copy_from_slice(&expand7(code_for(self.digits[index], DigitEncoding::L)));
            offset += 7;
        }
        modules[offset..offset + 5].copy_from_slice(&CENTRE_GUARD);
        offset += 5;
        for index in 0..6 {
            modules[offset..offset + 7]
                .copy_from_slice(&expand7(code_for(self.digits[6 + index], DigitEncoding::R)));
            offset += 7;
        }
        modules[offset..offset + 3].copy_from_slice(&START_END_GUARD);
        offset += 3;
        debug_assert_eq!(offset, WIDTH);
        modules
    }

    /// The 95-module pattern as a `1`/`0` string (`1` dark, `0` light).
    #[must_use]
    pub fn to_module_string(&self) -> String {
        module_string(&self.modules())
    }

    /// The quiet zone a UPC-A symbol requires.
    #[must_use]
    pub fn quiet_zone(&self) -> QuietZone {
        Self::QUIET_ZONE
    }
}

fn digits_string(digits: &[u8]) -> String {
    digits
        .iter()
        .map(|&digit| char::from(b'0' + digit))
        .collect()
}

impl ToBars for Ean13 {
    fn to_bars(&self) -> Result<Bars, LossReport> {
        Bars::new(
            Symbology::Ean13,
            self.as_string(),
            self.modules().to_vec(),
            Self::QUIET_ZONE,
            Some(Checksum::new(
                ChecksumAlgorithm::Modulo10,
                u16::from(self.check_digit()),
            )),
        )
    }
}

impl FromBars for Ean13 {
    fn from_bars(bars: &Bars) -> Result<Self, LossReport> {
        check_retail_bars(bars, Symbology::Ean13, "EAN-13")?;
        let mut digits = [0u8; 13];
        let mut parity = String::with_capacity(6);
        for (index, slot) in digits[1..7].iter_mut().enumerate() {
            let chunk = &bars.modules[3 + 7 * index..10 + 7 * index];
            if let Some(digit) = digit_of(chunk, DigitEncoding::L) {
                *slot = digit;
                parity.push('L');
            } else if let Some(digit) = digit_of(chunk, DigitEncoding::G) {
                *slot = digit;
                parity.push('G');
            } else {
                return Err(LossReport::loss(
                    "invalid-digit",
                    format!("EAN-13 left digit {} is not an L or G pattern", index + 1),
                ));
            }
        }
        let first = EAN13_PARITY
            .iter()
            .position(|&pattern| pattern == parity)
            .ok_or_else(|| {
                LossReport::loss(
                    "invalid-parity",
                    format!("EAN-13 left parity {parity} encodes no first digit"),
                )
            })?;
        digits[0] = first as u8;
        for (index, slot) in digits[7..].iter_mut().enumerate() {
            let chunk = &bars.modules[50 + 7 * index..57 + 7 * index];
            *slot = digit_of(chunk, DigitEncoding::R).ok_or_else(|| {
                LossReport::loss(
                    "invalid-digit",
                    format!("EAN-13 right digit {} is not an R pattern", 7 + index),
                )
            })?;
        }
        Self::from_digits(digits)
    }
}

impl ToBars for UpcA {
    fn to_bars(&self) -> Result<Bars, LossReport> {
        Bars::new(
            Symbology::UpcA,
            self.as_string(),
            self.modules().to_vec(),
            Self::QUIET_ZONE,
            Some(Checksum::new(
                ChecksumAlgorithm::Modulo10,
                u16::from(self.check_digit()),
            )),
        )
    }
}

impl FromBars for UpcA {
    fn from_bars(bars: &Bars) -> Result<Self, LossReport> {
        check_retail_bars(bars, Symbology::UpcA, "UPC-A")?;
        let mut digits = [0u8; 12];
        for (index, slot) in digits[..6].iter_mut().enumerate() {
            let chunk = &bars.modules[3 + 7 * index..10 + 7 * index];
            *slot = digit_of(chunk, DigitEncoding::L).ok_or_else(|| {
                LossReport::loss(
                    "invalid-digit",
                    format!("UPC-A left digit {} is not an L pattern", index + 1),
                )
            })?;
        }
        for (index, slot) in digits[6..].iter_mut().enumerate() {
            let chunk = &bars.modules[50 + 7 * index..57 + 7 * index];
            *slot = digit_of(chunk, DigitEncoding::R).ok_or_else(|| {
                LossReport::loss(
                    "invalid-digit",
                    format!("UPC-A right digit {} is not an R pattern", 6 + index + 1),
                )
            })?;
        }
        Self::from_digits(digits)
    }
}

/// The digit whose encoding is `chunk`, or `None` when the seven modules
/// are no digit pattern in the given encoding.
fn digit_of(chunk: &[bool], encoding: DigitEncoding) -> Option<u8> {
    let mut code = 0u8;
    for &dark in chunk {
        code = (code << 1) | u8::from(dark);
    }
    (0u8..=9).find(|&digit| code_for(digit, encoding) == code)
}

/// Validates the parts of a `Bars` that EAN-13 and UPC-A share: the
/// symbology, the quiet zone, the 95-module length and the three guard
/// patterns.
fn check_retail_bars(bars: &Bars, symbology: Symbology, title: &str) -> Result<(), LossReport> {
    if bars.symbology != symbology {
        return Err(LossReport::loss(
            "symbology",
            format!(
                "a {} symbol cannot be read as {title}",
                bars.symbology.title()
            ),
        ));
    }
    let required = symbology.quiet_zone();
    if !bars.quiet_zone.covers(required) {
        return Err(LossReport::loss(
            "quiet-zone",
            format!(
                "{title} needs a quiet zone of at least {}/{} modules, got {}/{}",
                required.left, required.right, bars.quiet_zone.left, bars.quiet_zone.right
            ),
        ));
    }
    if bars.modules.len() != WIDTH {
        return Err(LossReport::loss(
            "invalid-length",
            format!(
                "{title} is {WIDTH} modules long, not {} modules",
                bars.modules.len()
            ),
        ));
    }
    let guards = bars.modules[..3] == START_END_GUARD[..]
        && bars.modules[45..50] == CENTRE_GUARD[..]
        && bars.modules[92..95] == START_END_GUARD[..];
    if !guards {
        return Err(LossReport::loss(
            "guard",
            format!("{title} is missing its start, centre or end guard pattern"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digit_code_tables_follow_the_standard() {
        // L codes from the GS1 table.
        let l: Vec<String> = (0u8..=9)
            .map(|d| module_string(&digit_modules(d, DigitEncoding::L).unwrap()))
            .collect();
        assert_eq!(
            l,
            vec![
                "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111",
                "0111011", "0110111", "0001011"
            ]
        );
        // R is the complement of L.
        let r: Vec<String> = (0u8..=9)
            .map(|d| module_string(&digit_modules(d, DigitEncoding::R).unwrap()))
            .collect();
        assert_eq!(
            r,
            vec![
                "1110010", "1100110", "1101100", "1000010", "1011100", "1001110", "1010000",
                "1000100", "1001000", "1110100"
            ]
        );
        // G is the reverse of R.
        let g: Vec<String> = (0u8..=9)
            .map(|d| module_string(&digit_modules(d, DigitEncoding::G).unwrap()))
            .collect();
        assert_eq!(
            g,
            vec![
                "0100111", "0110011", "0011011", "0100001", "0011101", "0111001", "0000101",
                "0010001", "0001001", "0010111"
            ]
        );
        assert!(digit_modules(10, DigitEncoding::L).is_none());
        assert_eq!(DigitEncoding::L.name(), "L");
        assert_eq!(DigitEncoding::G.name(), "G");
        assert_eq!(DigitEncoding::R.name(), "R");

        // The twenty left patterns and the ten right patterns are distinct.
        let mut left = std::collections::BTreeSet::new();
        for digit in 0..=9 {
            left.insert(code_for(digit, DigitEncoding::L));
            left.insert(code_for(digit, DigitEncoding::G));
            let right = code_for(digit, DigitEncoding::R);
            assert!(!left.contains(&right), "R{digit} collides with a left code");
        }
        assert_eq!(left.len(), 20);
    }

    #[test]
    fn parity_table_encodes_each_first_digit_once() {
        assert_eq!(EAN13_PARITY.len(), 10);
        let unique: std::collections::BTreeSet<&str> = EAN13_PARITY.iter().copied().collect();
        assert_eq!(unique.len(), 10);
        for pattern in EAN13_PARITY {
            assert_eq!(pattern.len(), 6);
            assert!(pattern.bytes().all(|byte| byte == b'L' || byte == b'G'));
        }
        assert_eq!(EAN13_PARITY[0], "LLLLLL");
        assert_eq!(EAN13_PARITY[9], "LGGLGL");
    }

    #[test]
    fn check_digits_follow_gs1() {
        // GTIN-13 reference example: 590123412345 -> check digit 7.
        assert_eq!(ean13_check_digit(&[5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 5]), 7);
        // The GS1 check-digit example 400399415548 -> 6.
        assert_eq!(ean13_check_digit(&[4, 0, 0, 3, 9, 9, 4, 1, 5, 5, 4, 8]), 6);
        // GTIN-12 reference example: 03600029145 -> check digit 2.
        assert_eq!(upca_check_digit(&[0, 3, 6, 0, 0, 0, 2, 9, 1, 4, 5]), 2);
        // 12345678901 -> check digit 2.
        assert_eq!(upca_check_digit(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1]), 2);
    }

    #[test]
    fn encode_accepts_data_or_full_digits_and_verifies_the_check() {
        let from_data = Ean13::encode("590123412345").unwrap();
        let from_full = Ean13::encode("5901234123457").unwrap();
        assert_eq!(from_data, from_full);
        assert_eq!(from_full.as_string(), "5901234123457");
        assert_eq!(from_full.check_digit(), 7);
        assert_eq!(from_full.digits()[0], 5);
        assert_eq!(from_full.parity(), "LGGLLG");
        assert_eq!(from_full.quiet_zone(), QuietZone::new(11, 7));

        let upc = UpcA::encode("03600029145").unwrap();
        assert_eq!(upc, UpcA::encode("036000291452").unwrap());
        assert_eq!(upc.as_string(), "036000291452");
        assert_eq!(upc.check_digit(), 2);
        assert_eq!(upc.quiet_zone(), QuietZone::symmetric(9));
    }

    #[test]
    fn encode_rejects_bad_lengths_characters_and_checksums() {
        let short = Ean13::encode("59012341234").expect_err("11 digits are too short");
        assert_eq!(short.code(), Some("invalid-length"));
        let long = Ean13::encode("59012341234578").expect_err("14 digits are too long");
        assert_eq!(long.code(), Some("invalid-length"));

        let letter = Ean13::encode("59012341234a").expect_err("letters are rejected");
        assert_eq!(letter.code(), Some("invalid-character"));
        let byte = Ean13::encode("59012341234\u{00e9}").expect_err("non-ASCII is rejected");
        assert_eq!(byte.code(), Some("invalid-character"));

        let wrong = Ean13::encode("5901234123458").expect_err("a wrong check digit is loud");
        assert_eq!(wrong.code(), Some("checksum"));
        assert!(wrong.to_string().contains("8"));
        assert!(wrong.to_string().contains("7"));

        assert_eq!(
            UpcA::encode("0360002914")
                .expect_err("10 digits are too short")
                .code(),
            Some("invalid-length")
        );
        assert_eq!(
            UpcA::encode("03600029145x")
                .expect_err("letters are rejected")
                .code(),
            Some("invalid-character")
        );
        assert_eq!(
            UpcA::encode("036000291453")
                .expect_err("wrong check digit")
                .code(),
            Some("checksum")
        );
        assert_eq!(
            UpcA::encode("03600029145\u{00e9}")
                .expect_err("non-ASCII")
                .code(),
            Some("invalid-character")
        );
        let over = Ean13::from_digits([5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 15, 7])
            .expect_err("a digit above 9 is not a digit");
        assert_eq!(over.code(), Some("invalid-character"));
        let bad = UpcA::from_digits([0, 3, 6, 0, 0, 0, 2, 9, 1, 4, 15, 2])
            .expect_err("a digit above 9 is not a digit");
        assert_eq!(bad.code(), Some("invalid-character"));
        let bad_check = Ean13::from_digits([5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 5, 0])
            .expect_err("wrong check digit");
        assert_eq!(bad_check.code(), Some("checksum"));
        let bad_upc_check =
            UpcA::from_digits([0, 3, 6, 0, 0, 0, 2, 9, 1, 4, 5, 0]).expect_err("wrong check digit");
        assert_eq!(bad_upc_check.code(), Some("checksum"));
    }

    #[test]
    fn modules_have_guards_and_span_ninety_five_modules() {
        let ean = Ean13::encode("5901234123457").unwrap();
        let modules = ean.modules();
        assert_eq!(modules.len(), 95);
        assert_eq!(modules[..3], START_END_GUARD[..]);
        assert_eq!(modules[45..50], CENTRE_GUARD[..]);
        assert_eq!(modules[92..95], START_END_GUARD[..]);
        assert_eq!(ean.to_module_string().len(), 95);
        // The left half of digit 1 in "5901234123457": first digit 5 gives
        // parity LGGLLG, so digit 9 is L(9) = 0001011.
        assert_eq!(&ean.to_module_string()[3..10], "0001011");

        let upc = UpcA::encode("036000291452").unwrap();
        let modules = upc.modules();
        assert_eq!(modules.len(), 95);
        assert_eq!(modules[..3], START_END_GUARD[..]);
        assert_eq!(modules[45..50], CENTRE_GUARD[..]);
        assert_eq!(modules[92..95], START_END_GUARD[..]);
        // UPC-A left digits are all L: 0 -> 0001101, 3 -> 0111101.
        assert_eq!(&upc.to_module_string()[3..10], "0001101");
        assert_eq!(&upc.to_module_string()[10..17], "0111101");
    }

    #[test]
    fn ean13_round_trips_through_the_super_model() {
        for code in [
            "5901234123457",
            "4003994155486",
            "0000000000000",
            "9780201379624",
        ] {
            let symbol = Ean13::encode(code).unwrap();
            let bars = symbol.to_bars().unwrap();
            assert_eq!(bars.symbology, Symbology::Ean13);
            assert_eq!(bars.data, code);
            assert_eq!(bars.modules, symbol.modules().to_vec());
            assert_eq!(bars.quiet_zone, QuietZone::new(11, 7));
            assert_eq!(
                bars.checksum,
                Some(Checksum::new(
                    ChecksumAlgorithm::Modulo10,
                    u16::from(symbol.check_digit())
                ))
            );
            let decoded = Ean13::from_bars(&bars).unwrap();
            assert_eq!(decoded, symbol);
        }
    }

    #[test]
    fn upca_round_trips_through_the_super_model() {
        for code in [
            "036000291452",
            "485963095124",
            "123456789012",
            "000000000000",
        ] {
            let symbol = UpcA::encode(code).unwrap();
            let bars = symbol.to_bars().unwrap();
            assert_eq!(bars.symbology, Symbology::UpcA);
            assert_eq!(bars.data, code);
            assert_eq!(bars.modules, symbol.modules().to_vec());
            assert_eq!(bars.quiet_zone, QuietZone::symmetric(9));
            assert_eq!(
                bars.checksum,
                Some(Checksum::new(
                    ChecksumAlgorithm::Modulo10,
                    u16::from(symbol.check_digit())
                ))
            );
            let decoded = UpcA::from_bars(&bars).unwrap();
            assert_eq!(decoded, symbol);
        }
    }

    #[test]
    fn from_bars_reports_malformed_retail_symbols() {
        let ean = Ean13::encode("5901234123457").unwrap().to_bars().unwrap();

        let mut foreign = ean.clone();
        foreign.symbology = Symbology::UpcA;
        assert_eq!(
            Ean13::from_bars(&foreign).unwrap_err().code(),
            Some("symbology")
        );
        assert_eq!(UpcA::from_bars(&ean).unwrap_err().code(), Some("symbology"));

        let mut narrow = ean.clone();
        narrow.quiet_zone = QuietZone::new(10, 7);
        assert_eq!(
            Ean13::from_bars(&narrow).unwrap_err().code(),
            Some("quiet-zone")
        );
        let mut narrow_right = ean.clone();
        narrow_right.quiet_zone = QuietZone::new(11, 6);
        assert_eq!(
            Ean13::from_bars(&narrow_right).unwrap_err().code(),
            Some("quiet-zone")
        );

        let mut short = ean.clone();
        short.modules.pop();
        assert_eq!(
            Ean13::from_bars(&short).unwrap_err().code(),
            Some("invalid-length")
        );

        let mut bad_guard = ean.clone();
        bad_guard.modules[0] = false;
        assert_eq!(
            Ean13::from_bars(&bad_guard).unwrap_err().code(),
            Some("guard")
        );
        let mut bad_centre = ean.clone();
        bad_centre.modules[45] = true;
        assert_eq!(
            Ean13::from_bars(&bad_centre).unwrap_err().code(),
            Some("guard")
        );
        let mut bad_end = ean.clone();
        bad_end.modules[94] = false;
        assert_eq!(
            Ean13::from_bars(&bad_end).unwrap_err().code(),
            Some("guard")
        );

        // Corrupt the first left digit's pattern into an invalid code.
        let mut bad_digit = ean.clone();
        bad_digit.modules[3..10].copy_from_slice(&[false; 7]);
        assert_eq!(
            Ean13::from_bars(&bad_digit).unwrap_err().code(),
            Some("invalid-digit")
        );

        // A valid left digit in the right half is not an R pattern.
        let mut bad_right = ean.clone();
        let left_0 = digit_modules(0, DigitEncoding::L).unwrap();
        bad_right.modules[50..57].copy_from_slice(&left_0);
        assert_eq!(
            Ean13::from_bars(&bad_right).unwrap_err().code(),
            Some("invalid-digit")
        );

        // Parity pattern GGGGGG encodes no first digit.
        let mut bad_parity = ean.clone();
        for index in 0..6 {
            let g = digit_modules(0, DigitEncoding::G).unwrap();
            bad_parity.modules[3 + 7 * index..10 + 7 * index].copy_from_slice(&g);
        }
        assert_eq!(
            Ean13::from_bars(&bad_parity).unwrap_err().code(),
            Some("invalid-parity")
        );

        // A wrong check digit in the data is reported as a checksum loss.
        let mut bad_check = ean.clone();
        let last_r = digit_modules(8, DigitEncoding::R).unwrap();
        bad_check.modules[85..92].copy_from_slice(&last_r);
        assert_eq!(
            Ean13::from_bars(&bad_check).unwrap_err().code(),
            Some("checksum")
        );

        // UPC-A with a G code in its left half is not an L pattern.
        let upc = UpcA::encode("036000291452").unwrap().to_bars().unwrap();
        let mut upc_bad = upc.clone();
        let g0 = digit_modules(0, DigitEncoding::G).unwrap();
        upc_bad.modules[3..10].copy_from_slice(&g0);
        assert_eq!(
            UpcA::from_bars(&upc_bad).unwrap_err().code(),
            Some("invalid-digit")
        );
        let mut upc_right = upc.clone();
        let l0 = digit_modules(0, DigitEncoding::L).unwrap();
        upc_right.modules[50..57].copy_from_slice(&l0);
        assert_eq!(
            UpcA::from_bars(&upc_right).unwrap_err().code(),
            Some("invalid-digit")
        );
    }
}
