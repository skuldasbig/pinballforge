//! Trace-Format von `sim_runner.c`: Parser, Ausgabe (Display) und Diff.
//!
//! Zeilenarten: `# Kommentar`, `INIT`, `CMD`, `EVENT`, `CHECKPOINT`, `F=` (Frame), `FINAL`, `SHUTDOWN`.
//! Der C-Build schreibt unter Windows CRLF; der Parser akzeptiert LF und CRLF, die Ausgabe (`Display`)
//! enthaelt **keine** Zeilenenden - `Trace::to_text` haengt `\r\n` an, wie der C-Build.
//!
//! Gleitkommazahlen bleiben als **Text** erhalten (`%.5f` bzw. Hex-Bits): der Vergleich ist byteweise,
//! und Parsen -> Ausgeben ergibt wieder exakt dieselbe Zeile.

use std::fmt;

/// Zeilenende des C-Builds (MSVC, Textmodus).
pub const EOL: &str = "\r\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ball {
    pub index: u32,
    pub active: u32,
    pub pos: [String; 3],
    pub dir: [String; 3],
    pub spd: String,
    pub col: i32,
    pub fld: i32,
}

/// Spielerzustand (` pl=<aktuell>/<anzahl> ps=<s0>,<s1>,..`): nur in Traces mit mehr als einem Spieler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Players {
    pub current: i32,
    pub count: i32,
    pub scores: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub frame: i32,
    /// Zeit als Text (`%.4f`), z. B. `0.4000`.
    pub t: String,
    /// Bitmuster der Zeit (`f32`).
    pub t_bits: u32,
    pub ticks: i32,
    pub mode: i32,
    pub pause: i32,
    pub score: i32,
    pub e9: i32,
    pub mult: i32,
    pub tilt: i32,
    /// `%.3f`
    pub nudge: String,
    pub timers: i32,
    pub rng: u32,
    /// `None` bei Ein-Spieler-Traces (Format unveraendert).
    pub players: Option<Players>,
    pub balls: Vec<Ball>,
    pub vscreen_crc: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// `# ...` (ohne fuehrendes `# `-Praefix-Verlust: der ganze Rest nach `#`)
    Comment(String),
    Init { seed: u32, width: u32, height: u32, table_ok: i32 },
    /// Rest der Zeile nach `CMD `.
    Cmd(String),
    /// Rest der Zeile nach `EVENT `.
    Event(String),
    /// Name (kann leer sein).
    Checkpoint(String),
    Frame(Box<Frame>),
    Final,
    Shutdown { frames: i32, rand_calls: u32 },
}

/// Fehler beim Parsen mit Zeilennummer (1-basiert).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceError {
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for TraceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Trace Zeile {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for TraceError {}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trace {
    pub lines: Vec<Line>,
}

impl Trace {
    pub fn parse(text: &str) -> Result<Trace, TraceError> {
        let mut lines = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            lines.push(parse_line(raw).map_err(|msg| TraceError { line: i + 1, msg })?);
        }
        Ok(Trace { lines })
    }

    /// Wie vom C-Build geschrieben: jede Zeile mit `\r\n`.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for l in &self.lines {
            s.push_str(&l.to_string());
            s.push_str(EOL);
        }
        s
    }
}

// ---------------------------------------------------------------------------------------------
// Parser

fn parse_line(raw: &str) -> Result<Line, String> {
    if let Some(rest) = raw.strip_prefix('#') {
        return Ok(Line::Comment(rest.to_string()));
    }
    if raw == "FINAL" {
        return Ok(Line::Final);
    }
    if let Some(rest) = raw.strip_prefix("CMD ") {
        return Ok(Line::Cmd(rest.to_string()));
    }
    if let Some(rest) = raw.strip_prefix("EVENT ") {
        return Ok(Line::Event(rest.to_string()));
    }
    if raw == "CHECKPOINT" {
        return Ok(Line::Checkpoint(String::new()));
    }
    if let Some(rest) = raw.strip_prefix("CHECKPOINT ") {
        return Ok(Line::Checkpoint(rest.to_string()));
    }
    if let Some(rest) = raw.strip_prefix("INIT ") {
        return parse_init(rest);
    }
    if let Some(rest) = raw.strip_prefix("SHUTDOWN ") {
        return parse_shutdown(rest);
    }
    if raw.starts_with("F=") {
        return parse_frame(raw).map(|f| Line::Frame(Box::new(f)));
    }
    Err(format!("unbekannte Zeilenart: '{}'", raw.chars().take(40).collect::<String>()))
}

/// Zerlegt `key=value`-Token der Reihe nach; `expect` gibt die erwarteten Schluessel vor.
fn kv<'a>(tokens: &mut impl Iterator<Item = &'a str>, expect: &str) -> Result<&'a str, String> {
    let tok = tokens.next().ok_or_else(|| format!("Feld '{expect}' fehlt"))?;
    match tok.split_once('=') {
        Some((k, v)) if k == expect => Ok(v),
        _ => Err(format!("erwartet Feld '{expect}=', gefunden '{tok}'")),
    }
}

fn num<T: std::str::FromStr>(key: &str, v: &str) -> Result<T, String> {
    v.parse().map_err(|_| format!("Feld '{key}': ungueltige Zahl '{v}'"))
}

fn hex32(key: &str, v: &str) -> Result<u32, String> {
    if v.len() != 8 {
        return Err(format!("Feld '{key}': erwartet 8 Hex-Ziffern, gefunden '{v}'"));
    }
    u32::from_str_radix(v, 16).map_err(|_| format!("Feld '{key}': kein Hex '{v}'"))
}

fn no_more<'a>(tokens: &mut impl Iterator<Item = &'a str>) -> Result<(), String> {
    match tokens.next() {
        None => Ok(()),
        Some(t) => Err(format!("unerwartetes Token '{t}' am Zeilenende")),
    }
}

fn parse_init(rest: &str) -> Result<Line, String> {
    let mut t = rest.split(' ');
    let seed = num("seed", kv(&mut t, "seed")?)?;
    let vs = kv(&mut t, "vscreen")?;
    let (w, h) = vs.split_once('x').ok_or_else(|| format!("Feld 'vscreen': erwartet BxH, gefunden '{vs}'"))?;
    let table_ok = num("table_ok", kv(&mut t, "table_ok")?)?;
    no_more(&mut t)?;
    Ok(Line::Init { seed, width: num("vscreen", w)?, height: num("vscreen", h)?, table_ok })
}

fn parse_shutdown(rest: &str) -> Result<Line, String> {
    let mut t = rest.split(' ');
    let frames = num("frames", kv(&mut t, "frames")?)?;
    let rand_calls = num("rand_calls", kv(&mut t, "rand_calls")?)?;
    no_more(&mut t)?;
    Ok(Line::Shutdown { frames, rand_calls })
}

fn parse_triple(key: &str, v: &str) -> Result<[String; 3], String> {
    let inner = v
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| format!("Feld '{key}': erwartet (x,y,z), gefunden '{v}'"))?;
    let p: Vec<&str> = inner.split(',').collect();
    if p.len() != 3 || p.iter().any(|s| s.is_empty()) {
        return Err(format!("Feld '{key}': erwartet 3 Werte, gefunden '{v}'"));
    }
    Ok([p[0].to_string(), p[1].to_string(), p[2].to_string()])
}

fn parse_frame(raw: &str) -> Result<Frame, String> {
    let mut segs = raw.split(" | ");
    let head = segs.next().expect("split liefert mind. 1 Teil");
    let mut t = head.split(' ');
    let frame = num("F", kv(&mut t, "F")?)?;
    let tv = kv(&mut t, "t")?;
    let (t_text, bits) = tv
        .strip_suffix(')')
        .and_then(|s| s.split_once('('))
        .ok_or_else(|| format!("Feld 't': erwartet Text(HEX), gefunden '{tv}'"))?;
    let t_bits = hex32("t", bits)?;
    let ticks = num("ticks", kv(&mut t, "ticks")?)?;
    let mode = num("mode", kv(&mut t, "mode")?)?;
    let pause = num("pause", kv(&mut t, "pause")?)?;
    let score = num("score", kv(&mut t, "score")?)?;
    let e9 = num("e9", kv(&mut t, "e9")?)?;
    let mult = num("mult", kv(&mut t, "mult")?)?;
    let tilt = num("tilt", kv(&mut t, "tilt")?)?;
    let nudge = kv(&mut t, "nudge")?.to_string();
    let timers = num("timers", kv(&mut t, "timers")?)?;
    let rng = num("rng", kv(&mut t, "rng")?)?;
    let players = match t.next() {
        None => None,
        Some(tok) => {
            let pl = tok
                .strip_prefix("pl=")
                .ok_or_else(|| format!("unerwartetes Token '{tok}' am Zeilenende"))?;
            let (cur, cnt) = pl
                .split_once('/')
                .ok_or_else(|| format!("Feld 'pl': erwartet <aktuell>/<anzahl>, gefunden '{pl}'"))?;
            let ps = kv(&mut t, "ps")?;
            let scores = ps.split(',').map(|v| num("ps", v)).collect::<Result<Vec<i32>, String>>()?;
            no_more(&mut t)?;
            Some(Players { current: num("pl", cur)?, count: num("pl", cnt)?, scores })
        }
    };

    let mut balls = Vec::new();
    let mut vscreen_crc = None;
    for seg in segs {
        if vscreen_crc.is_some() {
            return Err("Segment nach vscreen_crc".into());
        }
        if let Some(v) = seg.strip_prefix("vscreen_crc=") {
            vscreen_crc = Some(hex32("vscreen_crc", v)?);
            continue;
        }
        let mut t = seg.split(' ');
        let name = t.next().unwrap_or("");
        let index: u32 = name
            .strip_prefix('B')
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("Segment '{}': erwartet Ball 'B<n>' oder 'vscreen_crc='", seg.chars().take(20).collect::<String>()))?;
        if index as usize != balls.len() {
            return Err(format!("Ball B{index} an Position {} (Reihenfolge)", balls.len()));
        }
        let active = num("a", kv(&mut t, "a")?)?;
        let pos = parse_triple("pos", kv(&mut t, "pos")?)?;
        let dir = parse_triple("dir", kv(&mut t, "dir")?)?;
        let spd = kv(&mut t, "spd")?.to_string();
        let col = num("col", kv(&mut t, "col")?)?;
        let fld = num("fld", kv(&mut t, "fld")?)?;
        no_more(&mut t)?;
        balls.push(Ball { index, active, pos, dir, spd, col, fld });
    }
    Ok(Frame { frame, t: t_text.to_string(), t_bits, ticks, mode, pause, score, e9, mult, tilt, nudge, timers, rng, players, balls, vscreen_crc })
}

// ---------------------------------------------------------------------------------------------
// Ausgabe (genau das Format von sim_runner.c)

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Line::Comment(c) => write!(f, "#{c}"),
            Line::Init { seed, width, height, table_ok } => write!(f, "INIT seed={seed} vscreen={width}x{height} table_ok={table_ok}"),
            Line::Cmd(c) => write!(f, "CMD {c}"),
            Line::Event(e) => write!(f, "EVENT {e}"),
            Line::Checkpoint(n) if n.is_empty() => write!(f, "CHECKPOINT"),
            Line::Checkpoint(n) => write!(f, "CHECKPOINT {n}"),
            Line::Frame(fr) => fr.fmt(f),
            Line::Final => write!(f, "FINAL"),
            Line::Shutdown { frames, rand_calls } => write!(f, "SHUTDOWN frames={frames} rand_calls={rand_calls}"),
        }
    }
}

impl fmt::Display for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "F={:05} t={}({:08X}) ticks={} mode={} pause={} score={} e9={} mult={} tilt={} nudge={} timers={} rng={}",
            self.frame, self.t, self.t_bits, self.ticks, self.mode, self.pause, self.score, self.e9, self.mult, self.tilt, self.nudge,
            self.timers, self.rng
        )?;
        if let Some(p) = &self.players {
            write!(f, " pl={}/{} ps=", p.current, p.count)?;
            for (i, s) in p.scores.iter().enumerate() {
                if i > 0 {
                    write!(f, ",")?;
                }
                write!(f, "{s}")?;
            }
        }
        for b in &self.balls {
            write!(
                f,
                " | B{} a={} pos=({},{},{}) dir=({},{},{}) spd={} col={} fld={}",
                b.index, b.active, b.pos[0], b.pos[1], b.pos[2], b.dir[0], b.dir[1], b.dir[2], b.spd, b.col, b.fld
            )?;
        }
        if let Some(crc) = self.vscreen_crc {
            write!(f, " | vscreen_crc={crc:08X}")?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Diff

/// Erste Abweichung zwischen zwei Traces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deviation {
    /// 1-basierte Zeilennummer (bei unterschiedlicher Laenge: erste Zeile, die nur eine Seite hat).
    pub line: usize,
    /// Kurzbezeichnung der Zeile, z. B. `F=00450` oder `CMD`.
    pub context: String,
    /// Abweichendes Feld, z. B. `B0.pos.x`; `"<zeile>"` bei verschiedener Zeilenart/-laenge.
    pub field: String,
    pub expected: String,
    pub actual: String,
}

impl fmt::Display for Deviation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Zeile {} ({}) {}: erwartet {}, ist {}", self.line, self.context, self.field, self.expected, self.actual)
    }
}

/// Geordnete `(feldname, wert)`-Liste einer Zeile (Grundlage des Diffs).
fn fields(l: &Line) -> (String, Vec<(String, String)>) {
    let p = |k: &str, v: String| (k.to_string(), v);
    match l {
        Line::Comment(c) => ("#".into(), vec![p("text", c.clone())]),
        Line::Init { seed, width, height, table_ok } => (
            "INIT".into(),
            vec![p("seed", seed.to_string()), p("width", width.to_string()), p("height", height.to_string()), p("table_ok", table_ok.to_string())],
        ),
        Line::Cmd(c) => ("CMD".into(), vec![p("text", c.clone())]),
        Line::Event(e) => ("EVENT".into(), vec![p("text", e.clone())]),
        Line::Checkpoint(n) => ("CHECKPOINT".into(), vec![p("name", n.clone())]),
        Line::Final => ("FINAL".into(), vec![]),
        Line::Shutdown { frames, rand_calls } => ("SHUTDOWN".into(), vec![p("frames", frames.to_string()), p("rand_calls", rand_calls.to_string())]),
        Line::Frame(fr) => {
            let mut v = vec![
                p("t", fr.t.clone()),
                p("t_bits", format!("{:08X}", fr.t_bits)),
                p("ticks", fr.ticks.to_string()),
                p("mode", fr.mode.to_string()),
                p("pause", fr.pause.to_string()),
                p("score", fr.score.to_string()),
                p("e9", fr.e9.to_string()),
                p("mult", fr.mult.to_string()),
                p("tilt", fr.tilt.to_string()),
                p("nudge", fr.nudge.clone()),
                p("timers", fr.timers.to_string()),
                p("rng", fr.rng.to_string()),
            ];
            if let Some(pl) = &fr.players {
                v.push(p("pl", format!("{}/{}", pl.current, pl.count)));
                v.push(p("ps", pl.scores.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(",")));
            }
            v.push(p("balls", fr.balls.len().to_string()));
            for b in &fr.balls {
                let n = format!("B{}", b.index);
                v.push(p(&format!("{n}.a"), b.active.to_string()));
                for (axis, i) in [("x", 0), ("y", 1), ("z", 2)] {
                    v.push(p(&format!("{n}.pos.{axis}"), b.pos[i].clone()));
                }
                for (axis, i) in [("x", 0), ("y", 1), ("z", 2)] {
                    v.push(p(&format!("{n}.dir.{axis}"), b.dir[i].clone()));
                }
                v.push(p(&format!("{n}.spd"), b.spd.clone()));
                v.push(p(&format!("{n}.col"), b.col.to_string()));
                v.push(p(&format!("{n}.fld"), b.fld.to_string()));
            }
            v.push(p("vscreen_crc", fr.vscreen_crc.map_or("-".to_string(), |c| format!("{c:08X}"))));
            (format!("F={:05}", fr.frame), v)
        }
    }
}

/// Erste abweichende Zeile **und** Feld, oder `None` bei Gleichheit.
///
/// Reihenfolge der Pruefung je Zeile: Frame-Nummer (nur Frames), Zeilenart, dann Felder in Dateireihenfolge.
pub fn diff(expected: &Trace, actual: &Trace) -> Option<Deviation> {
    for (i, (e, a)) in expected.lines.iter().zip(&actual.lines).enumerate() {
        if e == a {
            continue;
        }
        let (ectx, efields) = fields(e);
        let (actx, afields) = fields(a);
        let line = i + 1;
        if ectx != actx {
            // Frame-Nummer oder Zeilenart verschieden
            let field = if matches!((e, a), (Line::Frame(_), Line::Frame(_))) { "frame" } else { "<zeile>" };
            return Some(Deviation { line, context: ectx.clone(), field: field.into(), expected: ectx, actual: actx });
        }
        for ((name, ev), (_, av)) in efields.iter().zip(&afields) {
            if ev != av {
                return Some(Deviation { line, context: ectx, field: name.clone(), expected: ev.clone(), actual: av.clone() });
            }
        }
        // gleiche Feldwerte bis zum Ende der kuerzeren Liste -> Ballanzahl hat `balls` schon erfasst
        return Some(Deviation { line, context: ectx, field: "<zeile>".into(), expected: e.to_string(), actual: a.to_string() });
    }
    let (n_e, n_a) = (expected.lines.len(), actual.lines.len());
    if n_e != n_a {
        let line = n_e.min(n_a) + 1;
        let describe = |t: &Trace, n: usize| t.lines.get(n_e.min(n_a)).map_or("<ende>".to_string(), |l| l.to_string()).chars().take(n).collect::<String>();
        return Some(Deviation {
            line,
            context: "Zeilenanzahl".into(),
            field: "<zeile>".into(),
            expected: if n_e > n_a { describe(expected, 60) } else { "<ende>".into() },
            actual: if n_a > n_e { describe(actual, 60) } else { "<ende>".into() },
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAUNCH: &str = include_str!("../../../tests/golden/launch_and_flip.trace");
    const DEMO: &str = include_str!("../../../tests/golden/demo_full_table.trace");
    const MODES: &str = include_str!("../../../tests/golden/modes_and_reset.trace");
    const PLAYERS2: &str = include_str!("../../../tests/golden/players_2.trace");
    const PLAY4: &str = include_str!("../../../tests/golden/gameplay_4p_s12.trace");

    macro_rules! xtest {
        (fn $name:ident() $body:block) => {
            #[cfg_attr(not(target_arch = "wasm32"), test)]
            #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
            fn $name() $body
        };
    }

    fn lf(s: &str) -> String {
        s.replace("\r\n", "\n")
    }

    /// Ersetzt in Zeile `line` (1-basiert) das erste Vorkommen von `from` durch `to`.
    fn tweak(text: &str, line: usize, from: &str, to: &str) -> String {
        let mut v: Vec<String> = lf(text).lines().map(str::to_string).collect();
        assert!(v[line - 1].contains(from), "Zeile {line} enthaelt '{from}' nicht: {}", v[line - 1]);
        v[line - 1] = v[line - 1].replacen(from, to, 1);
        v.join("\n") + "\n"
    }

    xtest! { fn golden_traces_parse_with_expected_line_counts() {
        for (name, text, n) in [("launch_and_flip", LAUNCH, 94), ("demo_full_table", DEMO, 127), ("modes_and_reset", MODES, 65)] {
            let t = Trace::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(t.lines.len(), n, "{name}");
        }
    }}

    xtest! { fn golden_traces_roundtrip_byte_identical() {
        for (name, text) in [("launch_and_flip", LAUNCH), ("demo_full_table", DEMO), ("modes_and_reset", MODES)] {
            let t = Trace::parse(text).unwrap();
            let out = t.to_text();
            assert!(out.ends_with("\r\n") && !lf(&out).contains('\r'), "{name}: Ausgabe nutzt CRLF wie der C-Build");
            assert_eq!(lf(&out), lf(text), "{name}");
        }
    }}

    xtest! { fn multi_player_traces_roundtrip_and_carry_player_state() {
        for (name, text) in [("players_2", PLAYERS2), ("gameplay_4p_s12", PLAY4)] {
            let t = Trace::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(lf(&t.to_text()), lf(text), "{name}: Roundtrip");
            let with_pl = t.lines.iter().filter(|l| matches!(l, Line::Frame(f) if f.players.is_some())).count();
            assert!(with_pl > 0, "{name}: Frames mit pl=/ps=");
        }
        let Some(Line::Frame(f)) = Trace::parse(PLAY4).unwrap().lines.into_iter().find(|l| matches!(l, Line::Frame(f) if f.players.is_some())) else { panic!() };
        let p = f.players.expect("4-Spieler-Trace hat Spielerzustand");
        assert_eq!((p.count, p.scores.len()), (4, 4));
    }}

    xtest! { fn player_score_deviation_is_named() {
        let line = PLAYERS2.lines().position(|l| l.starts_with("F=") && l.contains(" ps=")).unwrap() + 1;
        let f = PLAYERS2.lines().nth(line - 1).unwrap();
        let from = f.split(" ps=").nth(1).unwrap().split(' ').next().unwrap().to_string();
        let d = dev(PLAYERS2, line, &format!("ps={from}"), "ps=999,999");
        assert_eq!(d.field, "ps");
        assert_eq!(d.line, line);
    }}

    xtest! { fn golden_traces_have_expected_structure() {
        let t = Trace::parse(LAUNCH).unwrap();
        assert!(matches!(t.lines[0], Line::Comment(_)));
        assert_eq!(t.lines[1], Line::Init { seed: 1337, width: 600, height: 416, table_ok: 1 });
        assert_eq!(t.lines[2], Line::Cmd("seed 1337".into()));
        let Line::Frame(f) = &t.lines[4] else { panic!("Zeile 5 ist kein Frame") };
        assert_eq!((f.frame, f.t.as_str(), f.t_bits, f.ticks, f.timers, f.rng), (0, "0.0000", 0, 0, 48, 183));
        assert_eq!(f.balls.len(), 1);
        assert_eq!(f.balls[0].pos, ["0.00000", "0.00000", "-0.80000"]);
        assert_eq!(f.vscreen_crc, Some(0x5EA3_38E3));
        let n = t.lines.len();
        assert_eq!(t.lines[n - 1], Line::Shutdown { frames: 1228, rand_calls: 5200 });
    }}

    xtest! { fn self_comparison_has_no_deviation() {
        for text in [LAUNCH, DEMO, MODES] {
            let t = Trace::parse(text).unwrap();
            assert_eq!(diff(&t, &t.clone()), None);
        }
    }}

    xtest! { fn crlf_and_lf_inputs_parse_equal() {
        assert_eq!(Trace::parse(LAUNCH).unwrap(), Trace::parse(&lf(LAUNCH)).unwrap());
    }}

    fn dev(text: &str, line: usize, from: &str, to: &str) -> Deviation {
        let a = Trace::parse(text).unwrap();
        let b = Trace::parse(&tweak(text, line, from, to)).unwrap();
        diff(&a, &b).expect("Abweichung erwartet")
    }

    xtest! { fn altered_ball_position_names_line_and_field() {
        // Zeile 5 = erster Frame: pos.z -0.80000 -> -0.80001
        let d = dev(LAUNCH, 5, "-0.80000)", "-0.80001)");
        assert_eq!((d.line, d.context.as_str(), d.field.as_str()), (5, "F=00000", "B0.pos.z"));
        assert_eq!((d.expected.as_str(), d.actual.as_str()), ("-0.80000", "-0.80001"));
        assert_eq!(d.to_string(), "Zeile 5 (F=00000) B0.pos.z: erwartet -0.80000, ist -0.80001");
    }}

    xtest! { fn altered_time_bits_one_ulp() {
        let d = dev(LAUNCH, 6, "(3ECCCCCE)", "(3ECCCCCF)");
        assert_eq!((d.line, d.field.as_str(), d.expected.as_str(), d.actual.as_str()), (6, "t_bits", "3ECCCCCE", "3ECCCCCF"));
    }}

    xtest! { fn altered_crc_score_and_rng_fields() {
        let d = dev(LAUNCH, 5, "vscreen_crc=5EA338E3", "vscreen_crc=5EA338E4");
        assert_eq!((d.line, d.field.as_str(), d.expected.as_str(), d.actual.as_str()), (5, "vscreen_crc", "5EA338E3", "5EA338E4"));
        let d = dev(LAUNCH, 6, "rng=367", "rng=368");
        assert_eq!((d.line, d.field.as_str()), (6, "rng"));
        let d = dev(MODES, 21, "CHECKPOINT while_paused", "CHECKPOINT while_pausee");
        assert_eq!((d.line, d.context.as_str(), d.field.as_str()), (21, "CHECKPOINT", "name"));
    }}

    xtest! { fn only_the_first_deviation_is_reported() {
        // zwei Aenderungen: Zeile 6 (frueher) und Zeile 8 (spaeter) -> Zeile 6 gemeldet
        let once = tweak(LAUNCH, 8, "score=0", "score=5");
        let twice = tweak(&once, 6, "mode=1", "mode=2");
        let d = diff(&Trace::parse(LAUNCH).unwrap(), &Trace::parse(&twice).unwrap()).unwrap();
        assert_eq!((d.line, d.field.as_str()), (6, "mode"));
    }}

    xtest! { fn different_cmd_and_line_kind_and_frame_number() {
        let d = dev(LAUNCH, 7, "keydown PLUNGER(0x20)", "keydown PLUNGER(0x21)");
        assert_eq!((d.line, d.context.as_str(), d.field.as_str()), (7, "CMD", "text"));
        let d = dev(LAUNCH, 6, "F=00025", "F=00026");
        assert_eq!((d.line, d.field.as_str(), d.expected.as_str(), d.actual.as_str()), (6, "frame", "F=00025", "F=00026"));
        let d = dev(LAUNCH, 7, "CMD keydown", "EVENT keydown");
        assert_eq!((d.line, d.field.as_str(), d.expected.as_str(), d.actual.as_str()), (7, "<zeile>", "CMD", "EVENT"));
    }}

    xtest! { fn different_length_is_reported_at_first_extra_line() {
        let full = Trace::parse(MODES).unwrap();
        let mut short = full.clone();
        short.lines.truncate(60);
        let d = diff(&full, &short).unwrap();
        assert_eq!((d.line, d.context.as_str()), (61, "Zeilenanzahl"));
        assert_eq!(d.actual, "<ende>");
        let d = diff(&short, &full).unwrap();
        assert_eq!((d.line, d.expected.as_str()), (61, "<ende>"));
    }}

    xtest! { fn multiball_event_and_odd_lines_roundtrip() {
        let text = "# x\nINIT seed=1 vscreen=600x416 table_ok=1\nEVENT msgbox cap=\"a\" text=\"b c\"\nEVENT dialog_skipped\n\
CHECKPOINT\nF=00007 t=0.1120(3DE56042) ticks=112 mode=1 pause=0 score=-5 e9=1 mult=2 tilt=0 nudge=0.125 timers=9 rng=4294967295 \
| B0 a=1 pos=(1.00000,-2.00000,0.30000) dir=(0.00000,-1.00000,0.00000) spd=3.50000 col=-2 fld=1 \
| B1 a=0 pos=(0.00000,0.00000,0.00000) dir=(0.00000,0.00000,0.00000) spd=0.00000 col=-1 fld=0 | vscreen_crc=0000ABCD\nFINAL\nSHUTDOWN frames=7 rand_calls=3\n";
        let t = Trace::parse(text).unwrap();
        assert_eq!(t.lines.len(), 8);
        assert_eq!(lf(&t.to_text()), text);
        let Line::Frame(f) = &t.lines[5] else { panic!() };
        assert_eq!((f.balls.len(), f.balls[1].index, f.score, f.rng), (2, 1, -5, u32::MAX));
        // Ballanzahl unterschiedlich -> Feld 'balls'
        let b = Trace::parse(&text.replace(" | B1 a=0 pos=(0.00000,0.00000,0.00000) dir=(0.00000,0.00000,0.00000) spd=0.00000 col=-1 fld=0", "")).unwrap();
        let d = diff(&t, &b).unwrap();
        assert_eq!((d.line, d.field.as_str(), d.expected.as_str(), d.actual.as_str()), (6, "balls", "2", "1"));
    }}

    xtest! { fn broken_lines_report_line_number_and_reason() {
        let cases: [(&str, &str); 9] = [
            ("BLA", "unbekannte Zeilenart"),
            ("INIT seed=x vscreen=600x416 table_ok=1", "ungueltige Zahl"),
            ("INIT seed=1 vscreen=600 table_ok=1", "BxH"),
            ("INIT seed=1 vscreen=600x416", "table_ok"),
            ("SHUTDOWN frames=1 rand_calls=2 extra", "unerwartetes Token"),
            ("F=00001 t=0.0000(0000) ticks=0", "8 Hex-Ziffern"),
            ("F=00001 t=0.0000(00000000) ticks=0 mode=1", "pause"),
            ("F=00001 t=0.0000(00000000) ticks=0 mode=1 pause=0 score=0 e9=0 mult=0 tilt=0 nudge=0.000 timers=1 rng=1 | B1 a=0", "Reihenfolge"),
            ("F=00001 t=0.0000(00000000) ticks=0 mode=1 pause=0 score=0 e9=0 mult=0 tilt=0 nudge=0.000 timers=1 rng=1 | vscreen_crc=00000000 | B0", "nach vscreen_crc"),
        ];
        for (line, want) in cases {
            let e = Trace::parse(&format!("# kopf\nFINAL\n{line}\n")).unwrap_err();
            assert_eq!(e.line, 3, "{line}");
            assert!(e.msg.contains(want), "'{line}': '{}' enthaelt nicht '{want}'", e.msg);
            assert!(e.to_string().starts_with("Trace Zeile 3: "));
        }
    }}
}
