//! H3: Langlauf und Robustheit (nur nativ, ausdruecklich im Release-Build):
//!
//! ```powershell
//! $env:PB_ASSETS = "<org>"; cargo test -p pinball-sim --release -- --ignored --nocapture h3_
//! ```
//!
//! Demo-Modus ueber `PB_LONGRUN_FRAMES` Frames (Standard 1 000 000) a 16 ms: keine Panik, alle Listen bleiben
//! beschraenkt (die zweite Haelfte des Laufs erreicht kein hoeheres Maximum als die erste), mittlere Frame-Zeit < 1 ms.
use std::time::{Duration, Instant};

use crate::runner::{SimAssets, Simulator};
use pinball_engine::table::Comp;
use pinball_platform::AssetSource;

/// Groessen, die beschraenkt bleiben muessen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Sizes {
    timers: usize,
    balls: usize,
    active_balls: usize,
    sprites: usize,
    sprite_slots: usize,
    dirty: usize,
    render_balls: usize,
    text_msgs: usize,
    events: usize,
}

impl Sizes {
    fn max(self, o: Sizes) -> Sizes {
        Sizes {
            timers: self.timers.max(o.timers),
            balls: self.balls.max(o.balls),
            active_balls: self.active_balls.max(o.active_balls),
            sprites: self.sprites.max(o.sprites),
            sprite_slots: self.sprite_slots.max(o.sprite_slots),
            dirty: self.dirty.max(o.dirty),
            render_balls: self.render_balls.max(o.render_balls),
            text_msgs: self.text_msgs.max(o.text_msgs),
            events: self.events.max(o.events),
        }
    }

    /// Jede Groesse hoechstens so gross wie in `limit`.
    fn within(self, limit: Sizes) -> bool {
        self.max(limit) == limit
    }
}

fn sizes(sim: &Simulator, events: usize) -> Sizes {
    let t = &sim.game.table;
    let (sprites, sprite_slots) = t.renderer.sprite_counts();
    let text_msgs = t
        .comps
        .iter()
        .map(|c| if let Comp::TextBox(tb) = c { tb.text_box.messages.len() } else { 0 })
        .sum();
    Sizes {
        timers: t.timers.active_count(),
        balls: t.ball_list.len(),
        active_balls: t
            .ball_list
            .iter()
            .filter(|id| matches!(&t.comps[id.0], Comp::Ball(b) if b.base.active_flag))
            .count(),
        sprites,
        sprite_slots,
        dirty: t.renderer.dirty_list.len(),
        render_balls: t.renderer.ball_list.len(),
        text_msgs,
        events,
    }
}

fn load_assets(test: &str) -> Option<SimAssets> {
    let a = pinball_assets::testing::test_assets_or_skip(test)?;
    let files: Vec<(String, Vec<u8>)> = a.list().into_iter().map(|n| (n.clone(), a.read(&n).unwrap())).collect();
    Some(SimAssets::from_files(files.iter().map(|(n, b)| (n.as_str(), b.as_slice()))).unwrap())
}

#[test]
#[ignore = "Langlauf H3: nur ausdruecklich und im Release-Build (--release -- --ignored)"]
fn h3_demo_long_run_stays_bounded_and_fast() {
    let Some(assets) = load_assets("h3_demo_long_run_stays_bounded_and_fast") else { return };
    let frames: u64 = std::env::var("PB_LONGRUN_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    assert!(frames >= 10, "mindestens 10 Frames");

    let mut sim = Simulator::new(&assets).unwrap();
    sim.exec_line("seed 3");
    sim.exec_line("demo");

    let half = frames / 2;
    let (mut max_first, mut max_second) = (Sizes::default(), Sizes::default());
    let mut busy = Duration::ZERO;
    let mut worst = Duration::ZERO;
    let (mut games, mut last_mode, mut max_score) = (0u32, sim.game.state.game_mode, 0i32);
    let start = Instant::now();
    for f in 0..frames {
        let t0 = Instant::now();
        sim.game.frame(16);
        let dt = t0.elapsed();
        busy += dt;
        worst = worst.max(dt);
        let events = sim.game.take_events().len();
        let s = sizes(&sim, events);
        if f < half {
            max_first = max_first.max(s);
        } else {
            max_second = max_second.max(s);
        }
        let mode = sim.game.state.game_mode;
        if mode != last_mode {
            if mode == pinball_engine::game::MODE_GAME_OVER {
                games += 1;
            }
            last_mode = mode;
        }
        max_score = max_score.max(sim.game.table.cur_score);
    }
    let wall = start.elapsed();
    let avg_us = busy.as_secs_f64() * 1e6 / frames as f64;
    let t = &sim.game.table;
    println!("H3: {frames} Frames, Wanduhr {:.1} s, Spielzeit {:.0} s", wall.as_secs_f64(), f64::from(t.time_now));
    println!("H3: Frame-Zeit Mittel {avg_us:.1} us, schlechtester Frame {:.2} ms", worst.as_secs_f64() * 1e3);
    println!("H3: beendete Demo-Spiele {games}, hoechster Punktestand {max_score}, RNG-Aufrufe {}", t.rng.calls());
    println!("H3: Maxima erste Haelfte  {max_first:?}");
    println!("H3: Maxima zweite Haelfte {max_second:?}");
    let max_all = max_first.max(max_second);

    // Kein Wachstum: die zweite Haelfte uebertrifft die erste in keiner Groesse.
    assert!(max_second.within(max_first), "Wachstum: zweite Haelfte {max_second:?} > erste {max_first:?}");
    // Harte Grenzen: Timer-Pool (150, `pb.c:784`) und die 20 Ball-Bitmaps des Renderers.
    // Ein voller Pool heisst: `timer_set` hat still 0 geliefert und Timer gingen verloren (Leck oder Fehler).
    assert!(max_all.timers < t.timers.max_count(), "Timer-Pool voll ({} von {})", max_all.timers, t.timers.max_count());
    assert!(max_all.render_balls <= 20, "mehr als 20 Baelle im Renderer");
    // Die Demo muss wirklich spielen, nicht haengen bleiben.
    assert!(max_score > 0, "Demo hat keine Punkte gemacht");
    if frames >= 100_000 {
        assert!(games >= 2, "Demo startet nicht neu (nur {games} Spielende)");
    }
    if !cfg!(debug_assertions) {
        assert!(avg_us < 1000.0, "mittlere Frame-Zeit {avg_us:.1} us >= 1 ms");
    }
}
