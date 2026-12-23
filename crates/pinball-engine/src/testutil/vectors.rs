//! Leser fuer C-Referenzvektoren (Textformat, siehe unten).
//!
//! Eine Zeile pro Aufruf: `<funktion> <schluessel>=<hex>[,<hex>...] ...`. Kommentarzeilen beginnen mit `#`.
//! Floats sind 8-stellige (`f32`) bzw. 16-stellige (`f64`) Hex-Bitmuster; verglichen wird **bitweise**.
//! Die Vektordateien werden per `include_str!` eingebunden, damit die Tests auch auf wasm32 laufen.

use std::fmt;

/// Fehler beim Parsen, mit Quelle und Zeilennummer (1-basiert).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub source: String,
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.source, self.line, self.msg)
    }
}

impl std::error::Error for ParseError {}

/// Ein Aufruf aus der Vektordatei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VecLine {
    /// Dateiname (nur fuer Meldungen).
    pub source: String,
    /// Zeilennummer in der Datei (1-basiert).
    pub line: usize,
    /// Funktionsname (erstes Feld).
    pub func: String,
    /// `(schluessel, werte)` in Dateireihenfolge; Werte sind noch Hex-Strings.
    pub fields: Vec<(String, Vec<String>)>,
}

impl VecLine {
    fn raw(&self, key: &str) -> &[String] {
        match self.fields.iter().find(|(k, _)| k == key) {
            Some((_, v)) => v,
            None => panic!("{}:{} {}: Feld '{}' fehlt", self.source, self.line, self.func, key),
        }
    }

    fn parse_hex<const DIGITS: usize>(&self, key: &str) -> Result<Vec<u64>, String> {
        self.raw(key)
            .iter()
            .map(|s| {
                if s.len() != DIGITS {
                    return Err(format!("{}:{} {}: '{}' hat nicht {} Hex-Ziffern: '{}'", self.source, self.line, self.func, key, DIGITS, s));
                }
                u64::from_str_radix(s, 16).map_err(|_| format!("{}:{} {}: '{}' ist kein Hex: '{}'", self.source, self.line, self.func, key, s))
            })
            .collect()
    }

    /// Wie [`bits32`](Self::bits32), aber mit Fehlermeldung statt Panic.
    pub fn try_bits32(&self, key: &str) -> Result<Vec<u32>, String> {
        Ok(self.parse_hex::<8>(key)?.into_iter().map(|v| v as u32).collect())
    }

    /// Wie [`bits64`](Self::bits64), aber mit Fehlermeldung statt Panic.
    pub fn try_bits64(&self, key: &str) -> Result<Vec<u64>, String> {
        self.parse_hex::<16>(key)
    }

    /// Alle Werte des Feldes als `u32`-Bitmuster (genau 8 Hex-Ziffern je Wert).
    pub fn bits32(&self, key: &str) -> Vec<u32> {
        self.try_bits32(key).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Alle Werte des Feldes als `u64`-Bitmuster (genau 16 Hex-Ziffern je Wert).
    pub fn bits64(&self, key: &str) -> Vec<u64> {
        self.try_bits64(key).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Wie [`bits32`](Self::bits32), aber als `f32`.
    pub fn f32s(&self, key: &str) -> Vec<f32> {
        self.bits32(key).into_iter().map(f32::from_bits).collect()
    }

    /// Wie [`bits64`](Self::bits64), aber als `f64`.
    pub fn f64s(&self, key: &str) -> Vec<f64> {
        self.bits64(key).into_iter().map(f64::from_bits).collect()
    }

    /// Einzelner `f32`-Wert (Feld muss genau einen Wert haben).
    pub fn f32(&self, key: &str) -> f32 {
        let v = self.f32s(key);
        assert_eq!(v.len(), 1, "{}:{} {}: '{}' hat {} Werte, erwartet 1", self.source, self.line, self.func, key, v.len());
        v[0]
    }

    /// Vergleicht `actual` bitweise mit Wert `idx` des Feldes `key`; `Err` enthaelt die lesbare Meldung.
    pub fn check32(&self, key: &str, idx: usize, actual: u32) -> Result<(), String> {
        let expected = self.bits32(key)[idx];
        if expected == actual { Ok(()) } else { Err(self.mismatch32(key, idx, expected, actual)) }
    }

    /// `f64`-Variante von [`check32`](Self::check32).
    pub fn check64(&self, key: &str, idx: usize, actual: u64) -> Result<(), String> {
        let expected = self.bits64(key)[idx];
        if expected == actual { Ok(()) } else { Err(self.mismatch64(key, idx, expected, actual)) }
    }

    /// Meldung bei Abweichung: Ort, Funktion, Feld, erwartet/ist als Hex **und** dezimal.
    pub fn mismatch32(&self, key: &str, idx: usize, expected: u32, actual: u32) -> String {
        format!(
            "{}:{} {} {}[{}]: erwartet {:08X} ({:?}), ist {:08X} ({:?})",
            self.source,
            self.line,
            self.func,
            key,
            idx,
            expected,
            f32::from_bits(expected),
            actual,
            f32::from_bits(actual)
        )
    }

    /// `f64`-Variante von [`mismatch32`](Self::mismatch32).
    pub fn mismatch64(&self, key: &str, idx: usize, expected: u64, actual: u64) -> String {
        format!(
            "{}:{} {} {}[{}]: erwartet {:016X} ({:?}), ist {:016X} ({:?})",
            self.source,
            self.line,
            self.func,
            key,
            idx,
            expected,
            f64::from_bits(expected),
            actual,
            f64::from_bits(actual)
        )
    }
}

/// Parst eine komplette Vektordatei. `source` ist nur der Name fuer Meldungen (z. B. `"maths.vec"`).
pub fn parse(source: &str, text: &str) -> Result<Vec<VecLine>, ParseError> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = |msg: String| ParseError { source: source.to_string(), line: line_no, msg };
        let mut parts = line.split_whitespace();
        let func = parts.next().expect("nicht leer").to_string();
        if func.contains('=') {
            return Err(err(format!("Zeile beginnt mit einem Feld statt einem Funktionsnamen: '{func}'")));
        }
        let mut fields = Vec::new();
        for part in parts {
            let Some((key, vals)) = part.split_once('=') else {
                return Err(err(format!("Feld ohne '=': '{part}'")));
            };
            if key.is_empty() {
                return Err(err(format!("Feld ohne Namen: '{part}'")));
            }
            if fields.iter().any(|(k, _): &(String, Vec<String>)| k == key) {
                return Err(err(format!("Feld '{key}' doppelt")));
            }
            let vals: Vec<String> = vals.split(',').map(str::to_string).collect();
            if let Some(bad) = vals.iter().find(|v| v.is_empty() || !v.bytes().all(|b| b.is_ascii_hexdigit())) {
                return Err(err(format!("Wert '{bad}' in '{key}' ist kein Hex-Bitmuster")));
            }
            fields.push((key.to_string(), vals));
        }
        if fields.is_empty() {
            return Err(err(format!("Zeile '{func}' ohne Felder")));
        }
        out.push(VecLine { source: source.to_string(), line: line_no, func, fields });
    }
    Ok(out)
}

/// `f32` -> Bitmuster (Gegenstueck zu `from_bits`; nur der Lesbarkeit der Tests halber).
pub fn f32_bits(f: f32) -> u32 {
    f.to_bits()
}

/// Vergleicht `actual` bitweise mit dem Wert `idx` des Feldes `key`.
/// Bei Abweichung Panic mit Datei:Zeile, Funktion, Feld, erwartet/ist (hex + dezimal).
///
/// ```ignore
/// assert_bits_eq!(rec, "ret", 0, pb_magnitude(&v));
/// ```
macro_rules! assert_bits_eq {
    ($rec:expr, $key:expr, $idx:expr, $actual:expr) => {{
        let rec: &$crate::testutil::vectors::VecLine = &$rec;
        if let Err(msg) = rec.check32($key, $idx, ($actual).to_bits()) {
            panic!("{msg}");
        }
    }};
}
// Re-Export fuer die Modul-Tests ab B1; in A2 nutzt nur dieses Modul die Makros (textuelle Sichtbarkeit).
#[allow(unused_imports)]
pub(crate) use assert_bits_eq;

/// `f64`-Variante von [`assert_bits_eq!`] (16-stellige Hex-Felder).
macro_rules! assert_bits_eq64 {
    ($rec:expr, $key:expr, $idx:expr, $actual:expr) => {{
        let rec: &$crate::testutil::vectors::VecLine = &$rec;
        if let Err(msg) = rec.check64($key, $idx, ($actual).to_bits()) {
            panic!("{msg}");
        }
    }};
}
#[allow(unused_imports)] // siehe oben
pub(crate) use assert_bits_eq64;

#[cfg(test)]
mod tests {
    use super::*;

    const SELFTEST: &str = include_str!("selftest.vec");
    const MATHS: &str = include_str!("../../../../tests/vectors/maths.vec");

    macro_rules! xtest {
        ($(#[$m:meta])* fn $name:ident() $body:block) => {
            #[cfg_attr(not(target_arch = "wasm32"), test)]
            #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
            $(#[$m])* fn $name() $body
        };
    }

    xtest! { fn parses_three_lines_skipping_comments_and_blanks() {
        let v = parse("selftest.vec", SELFTEST).unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].func, "pb_magnitude");
        assert_eq!(v[0].line, 2);
        assert_eq!(v[2].func, "sin_cos");
        assert_eq!(v[2].line, 5, "Zeilennummer zaehlt Kommentare und Leerzeilen mit");
        assert_eq!(v[1].bits32("in"), [0x4040_0000, 0x4080_0000, 0]);
        assert_eq!(v[1].f32("ret"), 5.0);
        assert_eq!(v[2].bits64("out_cos"), [0x3FF0_0000_0000_0000]);
        assert_eq!(v[2].f64s("in"), [0.0]);
    }}

    xtest! { fn selftest_lines_compare_bitwise() {
        let v = parse("selftest.vec", SELFTEST).unwrap();
        assert_bits_eq!(v[0], "ret", 0, 1.0f32);
        assert_bits_eq!(v[1], "ret", 0, 5.0f32);
        assert_bits_eq64!(v[2], "out_cos", 0, 1.0f64);
        // Erste Zeile in der Datei steht auf 1.0; 1 ULP daneben muss auffallen.
        let off = f32::from_bits(f32_bits(1.0) + 1);
        assert!(v[0].check32("ret", 0, f32_bits(off)).is_err());
        // -0.0 ist bitweise nicht 0.0.
        assert!(v[2].check64("out_sin", 0, (-0.0f64).to_bits()).is_err());
    }}

    xtest! { fn mismatch_message_is_readable() {
        let v = parse("selftest.vec", SELFTEST).unwrap();
        let off = f32::from_bits(1.0f32.to_bits() + 1);
        let msg = v[0].check32("ret", 0, off.to_bits()).unwrap_err();
        assert_eq!(msg, "selftest.vec:2 pb_magnitude ret[0]: erwartet 3F800000 (1.0), ist 3F800001 (1.0000001)");
    }}

    xtest! { fn wrong_digit_counts_are_rejected() {
        let v = parse("w.vec", "f a=3F8,3F800000 b=3F800000 c=3F80000000000000 d=3F800000000000000\n").unwrap();
        assert_eq!(v[0].try_bits32("a").unwrap_err(), "w.vec:1 f: 'a' hat nicht 8 Hex-Ziffern: '3F8'");
        assert_eq!(v[0].try_bits32("b").unwrap(), [0x3F80_0000]);
        assert!(v[0].try_bits32("c").unwrap_err().contains("nicht 8 Hex-Ziffern"), "16 Ziffern sind kein f32");
        assert!(v[0].try_bits32("d").unwrap_err().contains("nicht 8 Hex-Ziffern"), "zu lang");
        assert!(v[0].try_bits64("b").unwrap_err().contains("nicht 16 Hex-Ziffern"), "8 Ziffern sind kein f64");
        assert_eq!(v[0].try_bits64("c").unwrap(), [0x3F80_0000_0000_0000]);
        assert!(v[0].try_bits64("d").unwrap_err().contains("nicht 16 Hex-Ziffern"), "17 Ziffern");
    }}

    xtest! { fn broken_lines_give_clear_errors() {
        let cases: [(&str, &str); 7] = [
            ("f in=ZZ", "kein Hex-Bitmuster"),
            ("f in", "ohne '='"),
            ("in=00000000", "statt einem Funktionsnamen"),
            ("f", "ohne Felder"),
            ("f in=00000000 in=00000001", "doppelt"),
            ("f =00000000", "ohne Namen"),
            ("f in=00000000,", "kein Hex-Bitmuster"),
        ];
        for (text, want) in cases {
            let e = parse("x.vec", &format!("# kopf

{text}
")).unwrap_err();
            assert_eq!((e.source.as_str(), e.line), ("x.vec", 3), "{text}");
            assert!(e.msg.contains(want), "'{text}': Meldung '{}' enthaelt nicht '{want}'", e.msg);
            assert!(e.to_string().starts_with("x.vec:3: "));
        }
    }}

    // ---- A1: Nachweis, dass der C-Harness und der Leser zusammenpassen -------------------------

    /// Rust-Referenz fuer `pb_magnitude` (nur fuer diesen Test; die echte Version entsteht in B1).
    fn magnitude(v: [f32; 3]) -> f32 {
        let (x, y, z) = (f64::from(v[0]), f64::from(v[1]), f64::from(v[2]));
        let sq = x * x + y * y + z * z;
        if sq == 0.0 { 0.0 } else { sq.sqrt() as f32 }
    }

    /// Prueft alle `pb_magnitude`-Zeilen; liefert die Zeilennummern der Abweichungen.
    fn magnitude_failures(source: &str, text: &str) -> (usize, Vec<usize>) {
        let mut checked = 0;
        let mut bad = Vec::new();
        for rec in parse(source, text).unwrap().iter().filter(|r| r.func == "pb_magnitude") {
            let i = rec.f32s("in");
            checked += 1;
            if rec.check32("ret", 0, magnitude([i[0], i[1], i[2]]).to_bits()).is_err() {
                bad.push(rec.line);
            }
        }
        (checked, bad)
    }

    xtest! { fn c_magnitude_vectors_match_rust_reference() {
        let (n, bad) = magnitude_failures("maths.vec", MATHS);
        assert_eq!(n, 1000);
        assert!(bad.is_empty(), "Abweichungen in Zeilen {bad:?}");
    }}

    xtest! { fn one_ulp_corruption_is_reported_on_exactly_that_line() {
        let target_line = 500; // 1-basiert in der Datei
        let mut lines: Vec<String> = MATHS.lines().map(str::to_string).collect();
        let l = &mut lines[target_line - 1];
        assert!(l.starts_with("pb_magnitude"), "{l}");
        let pos = l.find("ret=").unwrap() + 4;
        let bits = u32::from_str_radix(&l[pos..pos + 8], 16).unwrap();
        l.replace_range(pos..pos + 8, &format!("{:08X}", bits + 1)); // genau 1 ULP daneben
        let (_, bad) = magnitude_failures("maths.vec", &lines.join("
"));
        assert_eq!(bad, [target_line]);
    }}
}
