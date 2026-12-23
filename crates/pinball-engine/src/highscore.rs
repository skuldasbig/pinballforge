//! Highscore-Logik und Score-Formatierung (ohne Grafik).
//!
//! 1:1-Port des `hiscore.obj`-Teils aus `score.c` (Schritt B5).

use crate::options::Options;

pub const HIGH_SCORE_COUNT: usize = 5;
pub const EMPTY_SCORE: i32 = -999;
pub const MAX_NAME_LEN: usize = 31;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighScoreEntry {
    pub name: String,
    pub score: i32,
}

impl Default for HighScoreEntry {
    fn default() -> Self {
        Self { name: String::new(), score: EMPTY_SCORE }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighScoreTable {
    pub entries: [HighScoreEntry; HIGH_SCORE_COUNT],
}

impl Default for HighScoreTable {
    fn default() -> Self {
        Self::new()
    }
}

impl HighScoreTable {
    pub fn new() -> Self {
        Self { entries: std::array::from_fn(|_| HighScoreEntry::default()) }
    }

    /// Entspricht `pb_high_score_clear_table`.
    pub fn clear(&mut self) {
        for entry in &mut self.entries {
            entry.score = EMPTY_SCORE;
            entry.name.clear();
        }
    }

    /// Entspricht `pb_high_score_get_score_position`.
    pub fn get_score_position(&self, score: i32) -> i32 {
        if score <= 0 {
            return -1;
        }
        for (i, entry) in self.entries.iter().enumerate() {
            if score > entry.score {
                return i as i32;
            }
        }
        -1
    }

    /// Entspricht `pb_high_score_place_new_score_into` (kürzt `name` auf max. 31 Byte).
    pub fn place_new_score_into(&mut self, score: i32, name: &str, position: i32) -> i32 {
        if position < 0 {
            return position;
        }
        let pos = position as usize;
        if pos <= 4 {
            for i in (pos + 1..HIGH_SCORE_COUNT).rev() {
                self.entries[i] = self.entries[i - 1].clone();
            }
            let truncated = truncate_bytes(name, MAX_NAME_LEN);
            self.entries[pos] = HighScoreEntry { name: truncated, score };
        }
        position
    }

    /// Prüfsumme wie `pb_high_score_read`/`pb_high_score_write` (vorzeichenbehaftete Bytes + Score).
    pub fn checksum(&self) -> i32 {
        let mut sum: i32 = 0;
        for entry in &self.entries {
            for &b in entry.name.as_bytes().iter().rev() {
                sum = sum.wrapping_add((b as i8) as i32);
            }
            sum = sum.wrapping_add(entry.score);
        }
        sum
    }

    /// Entspricht `pb_high_score_read`: verwirft die Tabelle bei falscher `Verification`-Prüfsumme.
    pub fn read_from_options(&mut self, opt: &Options, section: &str) {
        self.clear();
        for i in 0..HIGH_SCORE_COUNT {
            let name_key = format!("{i}.Name");
            let score_key = format!("{i}.Score");
            let raw_name = opt.get_string(section, &name_key, "");
            self.entries[i].name = truncate_bytes(&raw_name, MAX_NAME_LEN);
            self.entries[i].score = opt.get_int(section, &score_key, 0);
        }
        let expected = scramble_number_string(self.checksum());
        let actual = opt.get_string(section, "Verification", "");
        if expected != actual {
            self.clear();
        }
    }

    /// Entspricht `pb_high_score_write`.
    pub fn write_to_options(&self, opt: &mut Options, section: &str) {
        for i in 0..HIGH_SCORE_COUNT {
            opt.set_string(section, &format!("{i}.Name"), &self.entries[i].name);
            opt.set_string(section, &format!("{i}.Score"), &self.entries[i].score.to_string());
        }
        opt.set_string(section, "Verification", &scramble_number_string(self.checksum()));
    }
}

fn truncate_bytes(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        return s.to_string();
    }
    let mut end = max_len;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// Entspricht `pb_scramble_number_string`.
pub fn scramble_number_string(value: i32) -> String {
    value.to_string()
}

/// Entspricht `pb_score_string_format` (mit Tausendertrennzeichen `sep`).
pub fn score_string_format(score: i32, sep: &str) -> String {
    if score == EMPTY_SCORE {
        return String::new();
    }
    let billions = score / 1_000_000_000;
    let millions = (score % 1_000_000_000) / 1_000_000;
    let thousands = (score % 1_000_000) / 1_000;
    let ones = score % 1_000;

    if billions > 0 {
        format!("{billions}{sep}{millions:03}{sep}{thousands:03}{sep}{ones:03}")
    } else if millions > 0 {
        format!("{millions}{sep}{thousands:03}{sep}{ones:03}")
    } else if thousands > 0 {
        format!("{thousands}{sep}{ones:03}")
    } else {
        score.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::parse;

    const SCORE_VEC: &str = include_str!("../../../tests/vectors/score.vec");

    fn decode_cstr(rec: &crate::testutil::vectors::VecLine, len_key: &str, data_key: &str) -> Vec<u8> {
        let len = rec.bits32(len_key)[0] as usize;
        if len == 0 {
            return Vec::new();
        }
        let hex = &rec.fields.iter().find(|(k, _)| k == data_key).unwrap().1[0];
        assert_eq!(hex.len(), len * 2, "{}:{} {data_key} Laenge", rec.source, rec.line);
        (0..len)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn score_vectors_match_bitwise() {
        let lines = parse("score.vec", SCORE_VEC).unwrap();
        let mut counts = [0usize; 3];
        let mut tbl = HighScoreTable::new();

        for rec in &lines {
            match rec.func.as_str() {
                "score_fmt" => {
                    counts[0] += 1;
                    let sep_byte = u8::from_str_radix(
                        &rec.fields.iter().find(|(k, _)| k == "sep").unwrap().1[0],
                        16,
                    )
                    .unwrap();
                    let sep = std::str::from_utf8(std::slice::from_ref(&sep_byte)).unwrap();
                    let score = rec.bits32("score")[0] as i32;
                    let want = decode_cstr(rec, "out_len", "out");
                    let got = score_string_format(score, sep);
                    assert_eq!(got.as_bytes(), want.as_slice(), "{}:{} score={score} sep={sep:?}", rec.source, rec.line);
                }
                "scramble" => {
                    counts[1] += 1;
                    let val = rec.bits32("val")[0] as i32;
                    let want = decode_cstr(rec, "out_len", "out");
                    assert_eq!(scramble_number_string(val).as_bytes(), want.as_slice(), "{}:{} val={val}", rec.source, rec.line);
                }
                "hs_step" => {
                    counts[2] += 1;
                    let step = rec.bits32("step")[0];
                    let score = rec.bits32("score")[0] as i32;
                    let want_pos = rec.bits32("pos")[0] as i32;
                    let want_placed = rec.bits32("placed")[0] as i32;
                    let raw_name = if step % 10 == 0 {
                        "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ012345".to_string()
                    } else {
                        format!("P{step}")
                    };
                    let pos = tbl.get_score_position(score);
                    assert_eq!(pos, want_pos, "{}:{} pos", rec.source, rec.line);
                    let placed = tbl.place_new_score_into(score, &raw_name, pos);
                    assert_eq!(placed, want_placed, "{}:{} placed", rec.source, rec.line);
                    let want_scores: Vec<i32> = rec.bits32("scores").into_iter().map(|u| u as i32).collect();
                    let got_scores: Vec<i32> = tbl.entries.iter().map(|e| e.score).collect();
                    assert_eq!(got_scores, want_scores, "{}:{} scores", rec.source, rec.line);
                    if placed >= 0 {
                        let want_name = decode_cstr(rec, "name_len", "name");
                        assert_eq!(tbl.entries[placed as usize].name.as_bytes(), want_name.as_slice(), "{}:{} name", rec.source, rec.line);
                    }
                }
                other => panic!("unbekannte Score-Vektorfunktion: {other}"),
            }
        }
        assert_eq!(counts, [2000, 500, 500]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn highscore_roundtrip_and_tamper_rejection() {
        let mut tbl = HighScoreTable::new();
        tbl.place_new_score_into(1_234_567, "Alice", tbl.get_score_position(1_234_567));
        tbl.place_new_score_into(500_000, "Bob", tbl.get_score_position(500_000));

        let mut opt = Options::new();
        tbl.write_to_options(&mut opt, "SpaceCadet");
        let ini = opt.to_ini();

        let reloaded_opt = Options::from_ini(&ini);
        let mut reloaded = HighScoreTable::new();
        reloaded.read_from_options(&reloaded_opt, "SpaceCadet");
        assert_eq!(reloaded, tbl);

        // Manipulierte Zahl -> Tabelle muss verworfen werden.
        let mut tampered_opt = reloaded_opt;
        tampered_opt.set_int("SpaceCadet", "0.Score", 9_999_999);
        let mut rejected = HighScoreTable::new();
        rejected.read_from_options(&tampered_opt, "SpaceCadet");
        assert_eq!(rejected, HighScoreTable::new());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn c_written_highscore_ini_roundtrips_with_identical_checksum() {
        // Exakt vom C-Referenzcode (pb_high_score_write) erzeugte INI-Datei.
        let c_ini = "\
[SpaceCadet]\r\n\
0.Name=Alice\r\n\
0.Score=9876543\r\n\
1.Name=Bob\r\n\
1.Score=456789\r\n\
2.Name=Charlie_Max_Length_Test_1234567\r\n\
2.Score=12345\r\n\
3.Name=\r\n\
3.Score=-999\r\n\
4.Name=\r\n\
4.Score=-999\r\n\
Verification=10347192\r\n";

        let opt = Options::from_ini(c_ini);
        let mut tbl = HighScoreTable::new();
        tbl.read_from_options(&opt, "SpaceCadet");
        assert_eq!(tbl.entries[0].name, "Alice");
        assert_eq!(tbl.entries[0].score, 9_876_543);
        assert_eq!(tbl.entries[1].name, "Bob");
        assert_eq!(tbl.entries[1].score, 456_789);
        assert_eq!(tbl.entries[2].name, "Charlie_Max_Length_Test_1234567");
        assert_eq!(tbl.entries[2].score, 12_345);
        assert_eq!(tbl.entries[3].score, EMPTY_SCORE);
        assert_eq!(tbl.entries[4].score, EMPTY_SCORE);
        assert_eq!(tbl.checksum(), 10_347_192);

        // Rust schreibt neu -> identische Zeilen & Prüfsumme.
        let mut out_opt = Options::new();
        tbl.write_to_options(&mut out_opt, "SpaceCadet");
        assert_eq!(out_opt.to_ini().replace("\r\n", "\n"), format!("{}\n", c_ini.replace("\r\n", "\n")));

        // Manipulierte Datei -> verwerfen.
        let bad = Options::from_ini(&c_ini.replace("9876543", "9876544"));
        let mut bad_tbl = HighScoreTable::new();
        bad_tbl.read_from_options(&bad, "SpaceCadet");
        assert_eq!(bad_tbl, HighScoreTable::new());

        // Nicht-ASCII-Bytes muessen vorzeichenbehaftet (i8) in die Pruefsumme eingehen.
        let mut u_tbl = HighScoreTable::new();
        u_tbl.place_new_score_into(100, "ü", 0); // UTF-8: 0xC3 (-61), 0xBC (-68)
        assert_eq!(u_tbl.checksum(), 100 + (-61) + (-68) + 4 * EMPTY_SCORE);
    }
}
