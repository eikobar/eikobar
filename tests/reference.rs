//! Reference vectors from the public bar-code specifications.
//!
//! The module strings and check values here are fixed by ISO/IEC 15417
//! (Code 128), ISO/IEC 15420 and the GS1 General Specifications (EAN-13,
//! UPC-A), and ISO/IEC 16388 (Code 39). The retail module strings were
//! cross-checked against independent published encodings of the same
//! numbers; the Code 128 strings follow from the standard's element-width
//! table and check-symbol rule.

use eikobar::code128::{
    checksum, stop_modules, symbol_modules, CODE_A, CODE_B, CODE_C, SHIFT, START_A, START_B,
    START_C, STOP,
};
use eikobar::code39::{character_modules, start_stop_modules};
use eikobar::ean::{ean13_check_digit, upca_check_digit};
use eikobar::{module_string, Code128, Code128Set, Code39, Ean13, ToBars, UpcA};

fn pattern(value: u8) -> String {
    module_string(&symbol_modules(value).unwrap())
}

fn stop() -> String {
    module_string(&stop_modules())
}

#[test]
fn code128_start_check_and_stop_symbols_match_the_standard() {
    assert_eq!(START_A, 103);
    assert_eq!(START_B, 104);
    assert_eq!(START_C, 105);
    assert_eq!(STOP, 106);
    assert_eq!(SHIFT, 98);
    assert_eq!(CODE_C, 99);
    assert_eq!(CODE_B, 100);
    assert_eq!(CODE_A, 101);

    assert_eq!(pattern(START_A), "11010000100");
    assert_eq!(pattern(START_B), "11010010000");
    assert_eq!(pattern(START_C), "11010011100");
    assert_eq!(stop(), "1100011101011");

    // Data symbol values used by the vectors below.
    assert_eq!(pattern(12), "10110011100");
    assert_eq!(pattern(17), "10011100110");
    assert_eq!(pattern(18), "11001110010");
    assert_eq!(pattern(19), "11001011100");
    assert_eq!(pattern(33), "10100011000");
    assert_eq!(pattern(34), "10001011000");
    assert_eq!(pattern(40), "11000101000");
    assert_eq!(pattern(44), "10001101110");
    assert_eq!(pattern(46), "10111000110");
    assert_eq!(pattern(47), "10001110110");
    assert_eq!(pattern(74), "10000110010");
    assert_eq!(pattern(56), "11100010110");
    assert_eq!(pattern(98), "11110100010");
    assert_eq!(pattern(99), "10111011110");
    assert_eq!(pattern(100), "10111101110");
}

#[test]
fn code128_check_symbol_rule_matches_the_standard() {
    // (start + Σ i·vᵢ) mod 103, weights counting from 1.
    assert_eq!(checksum(START_B, &[40, 37, 44, 44, 47]), 40);
    assert_eq!(checksum(START_C, &[12, 34, 56]), 44);
    assert_eq!(checksum(START_C, &[12, 34]), 82);
    assert_eq!(checksum(START_C, &[12]), 14);
    assert_eq!(checksum(START_C, &[0, 12]), 26);
    assert_eq!(checksum(START_B, &[17, 18, 19]), 8);
    assert_eq!(checksum(START_A, &[74, 17, 18, 74]), 46);
}

#[test]
fn code128_hello_vector() {
    // Start B, H=40, E=37, L=44, L=44, O=47, check 40, stop.
    // 104 + 40 + 2·37 + 3·44 + 4·44 + 5·47 = 761 = 7·103 + 40.
    let symbol = Code128::encode("HELLO").unwrap();
    assert_eq!(symbol.start_set(), Code128Set::B);
    assert_eq!(symbol.symbols(), &[40, 37, 44, 44, 47]);
    assert_eq!(symbol.checksum(), 40);
    assert_eq!(symbol.values(), vec![104, 40, 37, 44, 44, 47, 40, 106]);
    assert_eq!(symbol.width(), 90);
    assert_eq!(
        symbol.to_module_string(),
        "110100100001100010100010001101000100011011101000110111010001110110110001010001100011101011"
    );
    // The same module row assembled from the standard's symbol patterns.
    assert_eq!(
        symbol.to_module_string(),
        [
            pattern(START_B),
            pattern(40),
            pattern(37),
            pattern(44),
            pattern(44),
            pattern(47),
            pattern(40),
            stop(),
        ]
        .concat()
    );
}

#[test]
fn code128_digits_use_set_c() {
    // Start C, "12", "34", "56", check 44, stop.
    // 105 + 12 + 2·34 + 3·56 = 353 = 3·103 + 44.
    let symbol = Code128::encode("123456").unwrap();
    assert_eq!(symbol.start_set(), Code128Set::C);
    assert_eq!(symbol.symbols(), &[12, 34, 56]);
    assert_eq!(symbol.checksum(), 44);
    assert_eq!(symbol.width(), 68);
    assert_eq!(
        symbol.to_module_string(),
        "11010011100101100111001000101100011100010110100011011101100011101011"
    );

    // Start C, "12", "34", check 82, stop: 105 + 12 + 2·34 = 185 = 103 + 82.
    let four = Code128::encode("1234").unwrap();
    assert_eq!(four.start_set(), Code128Set::C);
    assert_eq!(four.symbols(), &[12, 34]);
    assert_eq!(four.checksum(), 82);
    assert_eq!(
        four.to_module_string(),
        "110100111001011001110010001011000100100111101100011101011"
    );
}

#[test]
fn code128_linefeed_digits_linefeed_vector() {
    // Start A, LF=74, "1"=17, "2"=18, LF=74, check 46, stop.
    // 103 + 74 + 2·17 + 3·18 + 4·74 = 561 = 5·103 + 46.
    // The two digits stay in set A: a latch to C and back would add a
    // symbol over encoding them directly.
    let symbol = Code128::encode("\n12\n").unwrap();
    assert_eq!(symbol.start_set(), Code128Set::A);
    assert_eq!(symbol.symbols(), &[74, 17, 18, 74]);
    assert_eq!(symbol.checksum(), 46);
    assert_eq!(symbol.width(), 79);
    assert_eq!(
        symbol.to_module_string(),
        [
            pattern(START_A),
            pattern(74),
            pattern(17),
            pattern(18),
            pattern(74),
            pattern(46),
            stop(),
        ]
        .concat()
    );
    assert_eq!(
        symbol.to_module_string(),
        "1101000010010000110010100111001101100111001010000110010101110001101100011101011"
    );
}

#[test]
fn code128_latches_and_shifts() {
    // "A123456B": set B, 'A'=33, Code C (99), 12, 34, 56, Code B (100),
    // 'B'=34, check 80.
    let mixed = Code128::encode("A123456B").unwrap();
    assert_eq!(mixed.start_set(), Code128Set::B);
    assert_eq!(mixed.symbols(), &[33, 99, 12, 34, 56, 100, 34]);
    assert_eq!(mixed.checksum(), 80);

    // "ab\0ab": set B, a=65, b=66, SHIFT (98), NUL=64 in set A, a=65,
    // b=66, check 27.
    let shifted = Code128::encode("ab\0ab").unwrap();
    assert_eq!(shifted.start_set(), Code128Set::B);
    assert_eq!(shifted.symbols(), &[65, 66, 98, 64, 65, 66]);
    assert_eq!(shifted.checksum(), 27);

    // "\0ABab\x10": best count is nine symbols for either start; the
    // documented tie-break opens in set B.
    let ties = Code128::encode("\0ABab\u{0010}").unwrap();
    assert_eq!(ties.start_set(), Code128Set::B);
    assert_eq!(ties.symbols(), &[98, 64, 33, 34, 65, 66, 98, 80]);
    assert_eq!(ties.checksum(), 37);
}

#[test]
fn ean13_check_digits_and_module_strings() {
    assert_eq!(ean13_check_digit(&[5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 5]), 7);
    assert_eq!(ean13_check_digit(&[4, 0, 0, 3, 9, 9, 4, 1, 5, 5, 4, 8]), 6);

    // 5901234123457: first digit 5 (parity LGGLLG), 95 modules.
    let ean = Ean13::encode("5901234123457").unwrap();
    assert_eq!(
        ean.to_module_string(),
        "10100010110100111011001100100110111101001110101010110011011011001000010101110010011101000100101"
    );
    assert_eq!(ean.quiet_zone().left, 11);
    assert_eq!(ean.quiet_zone().right, 7);
    assert_eq!(ean.to_bars().unwrap().total_width(), 113);

    // 4003994155486: first digit 4 (parity LGLLGG), the GS1 check-digit
    // example with check digit 6.
    let wiki = Ean13::encode("4003994155486").unwrap();
    assert_eq!(
        wiki.to_module_string(),
        "10100011010100111011110100010110010111001110101010110011010011101001110101110010010001010000101"
    );
}

#[test]
fn upca_check_digits_and_module_strings() {
    assert_eq!(upca_check_digit(&[0, 3, 6, 0, 0, 0, 2, 9, 1, 4, 5]), 2);
    assert_eq!(upca_check_digit(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1]), 2);

    // 485963095124, 95 modules.
    let sample = UpcA::encode("485963095124").unwrap();
    assert_eq!(
        sample.to_module_string(),
        "10101000110110111011000100010110101111011110101010111001011101001001110110011011011001011100101"
    );
    assert_eq!(sample.to_bars().unwrap().total_width(), 113);

    // 123456789012: eleven data digits with the computed check digit 2.
    let computed = UpcA::encode("12345678901").unwrap();
    assert_eq!(computed.as_string(), "123456789012");
    assert_eq!(
        computed.to_module_string(),
        "10100110010010011011110101000110110001010111101010100010010010001110100111001011001101101100101"
    );

    // 036000291452: the classic UPC-A example (check digit 2).
    let classic = UpcA::encode("036000291452").unwrap();
    assert_eq!(
        classic.to_module_string(),
        "10100011010111101010111100011010001101000110101010110110011101001100110101110010011101101100101"
    );
}

#[test]
fn code39_character_patterns_and_asterisk() {
    // "*A*" at a 3:1 wide-to-narrow ratio and a one-module gap.
    assert_eq!(module_string(&start_stop_modules()), "100010111011101");
    assert_eq!(
        module_string(&character_modules('A').unwrap()),
        "111010100010111"
    );
    let symbol = Code39::encode("A").unwrap();
    assert_eq!(
        symbol.to_module_string(),
        "10001011101110101110101000101110100010111011101"
    );
    assert_eq!(symbol.width(), 47);
    assert_eq!(symbol.quiet_zone().left, 10);
    assert_eq!(symbol.quiet_zone().right, 10);
    assert_eq!(symbol.to_bars().unwrap().total_width(), 67);

    // The 43-character alphabet and its nine-element, three-wide patterns.
    for ch in eikobar::code39::ALPHABET.chars() {
        let encoding = eikobar::code39::character_encoding(ch).unwrap();
        assert_eq!(encoding.count_ones(), 3, "{ch}");
        assert!(character_modules(ch).is_some(), "{ch}");
    }
    assert!(eikobar::code39::character_encoding('*').is_none());
}
