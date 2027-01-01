# eikobar

The **Eikobar Bar Symbol Model** — the format-neutral linear (1-D) bar-code
super-model. One internal model for *bar-symbol* semantics, of which
symbologies are encodings: the crate carries the `Bars` super-model, the
`ToBars` / `FromBars` projection traits, the shared `LossReport`, and the
first symbology encoders — **Code 128**, **EAN-13**, **UPC-A** and
**Code 39**.

The drawing projection of a bar symbol is the Eikogram Drawing Model
([eikogram](https://github.com/eikogram)); its raster projection is the
Eikogram Pixel Model ([eikopixel](https://github.com/eikopixel)); the
two-dimensional matrix family is [eikomatrix](https://github.com/eikomatrix).
The [claricle](https://github.com/claricle) organization is the suite and
hub. The project site is <https://www.eikobar.org>.

## What the model holds

Format-free bar-symbol semantics, in `eikobar::Bars`:

* **symbology** — `Symbology::{Code128, Ean13, UpcA, Code39}`, each with its
  title, its public standard and its minimum quiet zone;
* **data** — the payload text the symbol was encoded from;
* **module and element structure** — the resolved dark/light module row
  (`true` for a dark module) and, derived from it by run-length encoding,
  the `Element` runs (`dark`, `modules`);
* **quiet zones** — `QuietZone { left, right }` in modules; metadata that
  projections apply around the module row, not part of the buffer;
* **checksum and diagnostics** — the `Checksum { algorithm, value }` the
  symbol carries (`Modulo10` for the retail symbols, `Modulo103` for Code
  128, none for basic Code 39) and the `LossReport` every projection answers
  with.

`Bars::new` validates its parts: the module row must be non-empty, the quiet
zone must cover the symbology's minimum, and the checksum algorithm must be
the one the symbology carries.

`BarDocument` collects bar symbols with optional captions into a label
sheet; `BarItem` is one symbol with its caption.

## The projection contract

Format models implement `ToBars` / `FromBars` in their own `eikobar.rs`
module, and every projection carries a `LossReport` (faithful or loud). The
hub composes `format -> bars -> format`.

* `ToBars` — projects a format model into the format-free `Bars`, reporting
  any loss;
* `FromBars` — builds the format model from a `Bars`, reporting any loss;
* `LossReport` / `LossEntry` — empty when faithful, one entry per loss when
  loud, each with a machine-readable `code` and a human-readable `detail`;
  it doubles as the projection error.

The symbology encoders in this crate implement the same contract: each
encoded symbol projects into a `Bars` and `FromBars` validates and decodes
it back (symbology, quiet zone, symbol structure, guards, check value and
payload).

## Symbologies

| symbology | standard | encoding | check | quiet zone (modules) | width |
|-----------|----------|----------|-------|----------------------|-------|
| `Code128` | ISO/IEC 15417 | sets A, B, C; automatic set selection | modulo-103 check symbol | 10 / 10 | 11·(data symbols + 2) + 13 |
| `Ean13` | ISO/IEC 15420; GS1 General Specifications | 13 digits, L/G parity on the left half | GS1 modulo-10 check digit | 11 / 7 | 95 |
| `UpcA` | GS1 General Specifications | 12 digits | GS1 modulo-10 check digit | 9 / 9 | 95 |
| `Code39` | ISO/IEC 16388 | 43 characters, basic form, 3:1 wide-to-narrow | none | 10 / 10 | 16·n + 31 |

* **Code 128** — the full 0–105 symbol pattern table plus the 13-module
  stop pattern. The automatic encoder runs a backward dynamic program over
  sets A, B and C: SHIFT for an isolated character of the other set, a
  latch for a run, set C for digit runs of two or more digits. On an equal
  symbol count it prefers Start B, then Start A, then Start C, and within a
  set it prefers staying in the set, then SHIFT, then a latch. The decoder
  reads Start A/B/C, data symbols, SHIFT and the Code A/B/C latches; FNC
  symbols are reported as `unsupported-symbol` rather than guessed.
* **EAN-13 / UPC-A** — the ten L digit patterns are the standard's table;
  the R pattern is the seven-bit complement of L and the G pattern is the
  reverse of R. Check digits are the GS1 modulo-10 rule (3, 1, 3, 1, …
  from the rightmost data digit). Constructors accept the data digits
  (computing the check digit) or the full digits (verifying it).
* **Code 39** — the 43-character basic alphabet, nine elements per
  character (three wide, six narrow), one-module inter-character gap and
  `*` delimiters. Wide elements are 3 modules and narrow elements 1 module.
  The optional modulo-43 check character and the extended (full ASCII)
  mapping are not applied.

## Quickstart

```toml
[dependencies]
eikobar = "0.1"
```

```rust
use eikobar::{to_svg, Code128, FromBars, SvgOptions, ToBars};

let symbol = Code128::encode("HELLO").unwrap();
let bars = symbol.to_bars().unwrap();
assert_eq!(bars.width(), 90);
assert_eq!(bars.quiet_zone, eikobar::QuietZone::symmetric(10));
assert_eq!(bars.checksum.unwrap().value, 40);

let decoded = Code128::from_bars(&bars).unwrap();
assert_eq!(decoded, symbol);

let svg = to_svg(&bars, &SvgOptions::default()).unwrap();
assert!(svg.starts_with("<svg"));
```

```rust
use eikobar::{Code39, Ean13, FromBars, ToBars, UpcA};

let ean = Ean13::encode("590123412345").unwrap();   // data digits: check digit computed
assert_eq!(ean.as_string(), "5901234123457");
assert_eq!(Ean13::from_bars(&ean.to_bars().unwrap()).unwrap(), ean);

let upc = UpcA::encode("03600029145").unwrap();
assert_eq!(upc.as_string(), "036000291452");

let code39 = Code39::encode("EIKOBAR").unwrap();
assert_eq!(Code39::from_bars(&code39.to_bars().unwrap()).unwrap(), code39);

// Invalid input is reported, not guessed.
let report = Ean13::encode("5901234123458").unwrap_err();
assert_eq!(report.code(), Some("checksum"));
```

`cargo run --example svg -- ean13 590123412345` prints an SVG document for
any supported symbology.

## Projections

* **SVG** — `to_svg(&bars, &SvgOptions)` renders one `<rect>` per dark
  element on a module-unit `viewBox` (quiet zones included), scaled by
  `module_size`, at `bar_height` modules tall. `document_to_svg` renders a
  `BarDocument` label sheet with a title and captions. The output is
  deterministic: the same model and options always produce the same bytes.
* **Eikogram** (`eikogram` feature) — `Bars` projects into an
  `eikogram::Drawing` (`eikobar::eikogram::to_drawing` and the
  `eikogram::ToDrawing` implementation): a module-unit canvas, a light
  background rectangle and one dark rectangle per dark element. The drawing
  carries no symbology vocabulary, so the reverse direction is not defined
  on `Bars`.
* **Serde** (`serde` feature) — `Serialize` / `Deserialize` derives for
  `Bars`, `BarDocument`, `BarItem`, `Symbology`, `QuietZone`, `Element`,
  `Checksum`, `ChecksumAlgorithm`, `LossReport` and `SvgOptions`.

## Validation and diagnostics

Encoders and decoders never guess. A failure is a `LossReport` whose first
entry carries a stable `code`:

| code | meaning |
|------|---------|
| `empty-data` | no data symbols / empty payload |
| `invalid-character` | character outside the symbology's repertoire |
| `invalid-length` | wrong digit count, module count or element count |
| `checksum` | check digit or check symbol disagrees with the computed value |
| `symbology` | the `Bars` belongs to another symbology |
| `quiet-zone` | quiet zone narrower than the standard's minimum |
| `empty-modules` | `Bars::new` given an empty module row |
| `checksum-algorithm` | `Bars::new` given a check value the symbology does not carry |
| `guard` | missing EAN-13 / UPC-A start, centre or end guard |
| `invalid-digit` | seven modules that are no digit pattern |
| `invalid-parity` | EAN-13 left parity that encodes no first digit |
| `start-symbol`, `stop-symbol` | Code 128 start/stop pattern not found |
| `start-stop` | Code 39 `*` delimiter missing |
| `invalid-symbol`, `unsupported-symbol` | Code 128 symbol value invalid or an FNC the model does not carry |
| `shift` | Code 128 SHIFT not followed by a data symbol |
| `invalid-element`, `intercharacter-gap` | Code 39 element width or gap outside the basic form |
| `invalid-option`, `invalid-colour` | invalid SVG / drawing option |

## Feature flags

No feature is enabled by default; the super-model and the encoders have no
dependencies.

| feature | effect |
|---------|--------|
| `serde` | `Serialize` / `Deserialize` derives for the super-model types |
| `eikogram` | the `Bars` → `eikogram::Drawing` projection (`eikobar::eikogram`) |

## Minimum supported Rust version

Rust **1.73**, edition 2021. The MSRV job in CI builds and tests with
Rust 1.73 (all features) and is verified locally with the 1.73 toolchain.

## Provenance

`eikobar` is a clean-room implementation of the public bar-code symbology
specifications:

* **Code 128** — ISO/IEC 15417
* **EAN-13 / UPC-A** — ISO/IEC 15420 and the GS1 General Specifications
* **Code 39** — ISO/IEC 16388

The element-width and character-pattern tables are the numeric encodation
tables those standards define; the crate contains no third-party source
code. The reference vectors under `tests/reference.rs` are the module
strings and check values the standards fix for the example payloads.

## Roadmap

* **PDF417** — not yet implemented; it is a stacked two-dimensional symbol
  whose codeword/row structure is a separate model, planned alongside the
  stacked and 2-D family or as its own crate projecting through the
  super-model.
* Code 128: FNC1–FNC4 function symbols and GS1-128 semantics; forced set
  selection.
* Code 39: optional modulo-43 check character and extended (full ASCII)
  mapping.
* EAN-8, Code 93, Interleaved 2 of 5, Codabar.
* Runtime bindings (Ruby, Python, TypeScript) and a `eikobar` command, in
  the sibling repositories of the family.

## Links

* Repository: <https://github.com/eikobar/eikobar>
* Site: <https://www.eikobar.org>
* Vector super-model: <https://github.com/eikogram/eikogram-rs>
* Raster super-model: <https://github.com/eikopixel/eikopixel-png>
* Matrix super-model: <https://github.com/eikomatrix/eikomatrix>
* Suite and hub: <https://github.com/claricle>
* License: BSD-2-Clause (see `LICENSE` and `NOTICE`)
