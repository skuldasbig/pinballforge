//! `TPinballTable`: Arena aller Tisch-Komponenten, Konstruktion aus `PINBALL.DAT`, Punkte/Ball-Verwaltung.
//!
//! 1:1-Port von `table.c` (Schritt G1), vollständig ohne `unsafe`.
//! Architektur: flache Arena `Vec<Comp>`, `ComponentId` = Index in
//! Konstruktionsreihenfolge (= `TPinballTable::ComponentList` des Originals).

use std::collections::HashMap;

use pinball_assets::dat::DatFile;

use crate::components::active::{Bumper, Hole, Kickback, Kickout};
use crate::components::ball::Ball;
use crate::components::base::{CollisionBase, ComponentBase, ComponentId, install_wall};
use crate::components::basic::{ComponentGroup, SoundComponent, TimerComponent};
use crate::components::demo::Demo;
use crate::components::gates::{Blocker, Drain, Gate, Sink};
use crate::components::light::{Light, LightBargraph, LightGroup};
use crate::components::plunger::Plunger;
use crate::components::ramp::Ramp;
use crate::components::rollover::{LightRollover, Rollover, Tripwire};
use crate::components::table_layer::TableLayer;
use crate::components::targets::{FlagSpinner, PopupTarget, SoloTarget};
use crate::components::wall::{Oneway, Wall};
use crate::gfx::bitmap::{Bitmap8, ZMap};
use crate::gfx::render::{BitmapId, RENDER_MAX_BALLS, Renderer, ZMapId};
use crate::gfx::score::ScoreDisplay;
use crate::gfx::textbox::TextBox;
use crate::loader::{Loader, VisualStruct};
use crate::math::{Matrix4, Rect, Vec3, enclosing_box, proj_init, proj_recenter};
use crate::physics::edges::{Edge, EdgeId, EdgeManager, EdgeSegment, FieldEffect, FieldId};
use crate::physics::flipper::{Flipper, FlipperEdge};
use crate::rng::MsvcRng;
use crate::timer::TimerQueue;

/// `g_pb_score_multipliers` (`pb_runtime.c`).
pub const SCORE_MULTIPLIERS: [i32; 5] = [1, 2, 3, 5, 10];
pub const SCORE_SPECIAL_CAP: i32 = 5_000_000;
pub const SCORE_E9: i32 = 1_000_000_000;
pub const TABLE_MAX_PLAYERS: usize = 4;
pub const TABLE_DEFAULT_MAX_BALLS: i32 = 3;
const TABLE_OBJECTS_ATTR: i32 = 0x401;
const TABLE_FIRST_OBJECT_TYPE: i32 = 1000;

/// Indizes in `Table::scores` (Anzeigen): Spieler 1..4, Ballzähler, Spielernummer.
pub const SCORE_BALLCOUNT: usize = 4;
pub const SCORE_PLAYER_NUMBER: usize = 5;

/// `pb_table_component_kind` (`table.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ball,
    TableLayer,
    LightGroup,
    Wall,
    Plunger,
    Light,
    Flipper,
    Bumper,
    PopupTarget,
    Drain,
    Blocker,
    Kickout,
    Gate,
    Kickback,
    Rollover,
    Oneway,
    Sink,
    FlagSpinner,
    SoloTarget,
    LightRollover,
    Ramp,
    Hole,
    Demo,
    Tripwire,
    ComponentGroup,
    LightBargraph,
    Sound,
    Timer,
    TextBox,
}

/// Wo das Ergebnis im Tisch gemerkt wird (`table_object_slot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    None,
    Plunger,
    FlipperL,
    FlipperR,
    Drain,
    LightGroupList,
}

/// `k_table_object_classes` (`table.c:293`): `(Kind, Slot, extra)` je Typ `1000 + index`.
const OBJECT_CLASSES: [Option<(Kind, Slot, i32)>; 34] = [
    Some((Kind::Wall, Slot::None, 0)),            // 1000
    Some((Kind::Plunger, Slot::Plunger, 0)),      // 1001
    Some((Kind::Light, Slot::LightGroupList, 0)), // 1002
    Some((Kind::Flipper, Slot::FlipperL, 0)),     // 1003
    Some((Kind::Flipper, Slot::FlipperR, 0)),     // 1004
    Some((Kind::Bumper, Slot::None, 0)),          // 1005
    Some((Kind::PopupTarget, Slot::None, 0)),     // 1006
    Some((Kind::Drain, Slot::Drain, 0)),          // 1007
    None,                                         // 1008
    None,                                         // 1009
    Some((Kind::Wall, Slot::None, 0)),            // 1010
    Some((Kind::Blocker, Slot::None, 0)),         // 1011
    Some((Kind::Kickout, Slot::None, 1)),         // 1012
    Some((Kind::Gate, Slot::None, 0)),            // 1013
    Some((Kind::Kickback, Slot::None, 0)),        // 1014
    Some((Kind::Rollover, Slot::None, 0)),        // 1015
    Some((Kind::Oneway, Slot::None, 0)),          // 1016
    Some((Kind::Sink, Slot::None, 0)),            // 1017
    Some((Kind::FlagSpinner, Slot::None, 0)),     // 1018
    Some((Kind::SoloTarget, Slot::None, 0)),      // 1019
    Some((Kind::LightRollover, Slot::None, 0)),   // 1020
    Some((Kind::Ramp, Slot::None, 0)),            // 1021
    Some((Kind::Hole, Slot::None, 0)),            // 1022
    Some((Kind::Demo, Slot::None, 0)),            // 1023
    Some((Kind::Tripwire, Slot::None, 0)),        // 1024
    None,                                         // 1025
    Some((Kind::LightGroup, Slot::None, 0)),      // 1026
    None,                                         // 1027
    Some((Kind::ComponentGroup, Slot::None, 0)),  // 1028
    Some((Kind::Kickout, Slot::None, 0)),         // 1029
    Some((Kind::LightBargraph, Slot::None, 0)),   // 1030
    Some((Kind::Sound, Slot::None, 0)),           // 1031
    Some((Kind::Timer, Slot::None, 0)),           // 1032
    Some((Kind::TextBox, Slot::None, 0)),         // 1033
];

/// `TBall` als Komponente (Basis + Ballzustand).
#[derive(Debug, Clone)]
pub struct BallComp {
    pub base: ComponentBase,
    pub ball: Ball,
}

/// `TTableLayer` als Komponente.
#[derive(Debug, Clone)]
pub struct TableLayerComp {
    pub coll: CollisionBase,
    pub layer: TableLayer,
}

/// `TFlipper` als Komponente (`edge_id` = Platzhalter im Kantenraster).
#[derive(Debug, Clone)]
pub struct FlipperComp {
    pub coll: CollisionBase,
    pub flipper: Flipper,
    pub edge_id: EdgeId,
}

/// `TTextBox` als Komponente.
#[derive(Debug, Clone)]
pub struct TextBoxComp {
    pub base: ComponentBase,
    pub text_box: TextBox,
}

/// Die 29 Komponenten-Varianten der Arena (Groessenunterschied ist gewollt: flache Arena statt Boxing).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum Comp {
    Ball(BallComp),
    TableLayer(TableLayerComp),
    LightGroup(LightGroup),
    Wall(Wall),
    Plunger(Plunger),
    Light(Light),
    Flipper(FlipperComp),
    Bumper(Bumper),
    PopupTarget(PopupTarget),
    Drain(Drain),
    Blocker(Blocker),
    Kickout(Kickout),
    Gate(Gate),
    Kickback(Kickback),
    Rollover(Rollover),
    Oneway(Oneway),
    Sink(Sink),
    FlagSpinner(FlagSpinner),
    SoloTarget(SoloTarget),
    LightRollover(LightRollover),
    Ramp(Ramp),
    Hole(Hole),
    Demo(Demo),
    Tripwire(Tripwire),
    ComponentGroup(ComponentGroup),
    LightBargraph(LightBargraph),
    Sound(SoundComponent),
    Timer(TimerComponent),
    TextBox(TextBoxComp),
}

impl Comp {
    /// Gemeinsamer Kern (`TPinballComponent`).
    pub fn base(&self) -> &ComponentBase {
        match self {
            Comp::Ball(c) => &c.base,
            Comp::TableLayer(c) => &c.coll.base,
            Comp::LightGroup(c) => &c.base,
            Comp::Wall(c) => &c.coll.base,
            Comp::Plunger(c) => &c.coll.base,
            Comp::Light(c) => &c.base,
            Comp::Flipper(c) => &c.coll.base,
            Comp::Bumper(c) => &c.coll.base,
            Comp::PopupTarget(c) => &c.coll.base,
            Comp::Drain(c) => &c.coll.base,
            Comp::Blocker(c) => &c.coll.base,
            Comp::Kickout(c) => &c.coll.base,
            Comp::Gate(c) => &c.coll.base,
            Comp::Kickback(c) => &c.coll.base,
            Comp::Rollover(c) => &c.coll.base,
            Comp::Oneway(c) => &c.coll.base,
            Comp::Sink(c) => &c.coll.base,
            Comp::FlagSpinner(c) => &c.coll.base,
            Comp::SoloTarget(c) => &c.coll.base,
            Comp::LightRollover(c) => &c.base.coll.base,
            Comp::Ramp(c) => &c.coll.base,
            Comp::Hole(c) => &c.coll.base,
            Comp::Demo(c) => &c.coll.base,
            Comp::Tripwire(c) => &c.base.coll.base,
            Comp::ComponentGroup(c) => &c.base,
            Comp::LightBargraph(c) => &c.group.base,
            Comp::Sound(c) => &c.base,
            Comp::Timer(c) => &c.base,
            Comp::TextBox(c) => &c.base,
        }
    }

    pub fn base_mut(&mut self) -> &mut ComponentBase {
        match self {
            Comp::Ball(c) => &mut c.base,
            Comp::TableLayer(c) => &mut c.coll.base,
            Comp::LightGroup(c) => &mut c.base,
            Comp::Wall(c) => &mut c.coll.base,
            Comp::Plunger(c) => &mut c.coll.base,
            Comp::Light(c) => &mut c.base,
            Comp::Flipper(c) => &mut c.coll.base,
            Comp::Bumper(c) => &mut c.coll.base,
            Comp::PopupTarget(c) => &mut c.coll.base,
            Comp::Drain(c) => &mut c.coll.base,
            Comp::Blocker(c) => &mut c.coll.base,
            Comp::Kickout(c) => &mut c.coll.base,
            Comp::Gate(c) => &mut c.coll.base,
            Comp::Kickback(c) => &mut c.coll.base,
            Comp::Rollover(c) => &mut c.coll.base,
            Comp::Oneway(c) => &mut c.coll.base,
            Comp::Sink(c) => &mut c.coll.base,
            Comp::FlagSpinner(c) => &mut c.coll.base,
            Comp::SoloTarget(c) => &mut c.coll.base,
            Comp::LightRollover(c) => &mut c.base.coll.base,
            Comp::Ramp(c) => &mut c.coll.base,
            Comp::Hole(c) => &mut c.coll.base,
            Comp::Demo(c) => &mut c.coll.base,
            Comp::Tripwire(c) => &mut c.base.coll.base,
            Comp::ComponentGroup(c) => &mut c.base,
            Comp::LightBargraph(c) => &mut c.group.base,
            Comp::Sound(c) => &mut c.base,
            Comp::Timer(c) => &mut c.base,
            Comp::TextBox(c) => &mut c.base,
        }
    }

    /// `TCollisionComponent`-Teil, falls die Komponente davon abgeleitet ist.
    pub fn coll(&self) -> Option<&CollisionBase> {
        Some(match self {
            Comp::TableLayer(c) => &c.coll,
            Comp::Wall(c) => &c.coll,
            Comp::Plunger(c) => &c.coll,
            Comp::Flipper(c) => &c.coll,
            Comp::Bumper(c) => &c.coll,
            Comp::PopupTarget(c) => &c.coll,
            Comp::Drain(c) => &c.coll,
            Comp::Blocker(c) => &c.coll,
            Comp::Kickout(c) => &c.coll,
            Comp::Gate(c) => &c.coll,
            Comp::Kickback(c) => &c.coll,
            Comp::Rollover(c) => &c.coll,
            Comp::Oneway(c) => &c.coll,
            Comp::Sink(c) => &c.coll,
            Comp::FlagSpinner(c) => &c.coll,
            Comp::SoloTarget(c) => &c.coll,
            Comp::LightRollover(c) => &c.base.coll,
            Comp::Ramp(c) => &c.coll,
            Comp::Hole(c) => &c.coll,
            Comp::Demo(c) => &c.coll,
            Comp::Tripwire(c) => &c.base.coll,
            _ => return None,
        })
    }

    /// Virtuelles `GetScoring` (`eng_comp_get_scoring`): Typen mit eigener Tabelle, sonst die Basis.
    pub fn get_scoring(&self, index: usize) -> i32 {
        match self {
            Comp::Wall(c) => c.get_scoring(index),
            Comp::Oneway(c) => c.get_scoring(index),
            Comp::Bumper(c) => c.get_scoring(index),
            Comp::FlagSpinner(c) => c.get_scoring(index),
            Comp::PopupTarget(c) => c.get_scoring(index),
            Comp::SoloTarget(c) => c.get_scoring(index),
            Comp::Rollover(c) => c.get_scoring(index),
            Comp::LightRollover(c) => c.base.get_scoring(index),
            Comp::Tripwire(c) => c.base.get_scoring(index),
            Comp::Kickout(c) => c.get_scoring(index),
            Comp::Ramp(c) => c.get_scoring(index),
            Comp::Sink(c) => c.get_scoring(index),
            other => other.base().get_scoring(index),
        }
    }

    /// Virtuelles `PutScoring` (`eng_comp_put_scoring`).
    pub fn put_scoring(&mut self, index: usize, value: i32) {
        match self {
            Comp::Wall(c) => c.put_scoring(index, value),
            Comp::Oneway(c) => c.put_scoring(index, value),
            Comp::Bumper(c) => c.put_scoring(index, value),
            Comp::FlagSpinner(c) => c.put_scoring(index, value),
            Comp::PopupTarget(c) => c.put_scoring(index, value),
            Comp::SoloTarget(c) => c.put_scoring(index, value),
            Comp::Rollover(c) => c.put_scoring(index, value),
            Comp::LightRollover(c) => c.base.put_scoring(index, value),
            Comp::Tripwire(c) => c.base.put_scoring(index, value),
            Comp::Kickout(c) => c.put_scoring(index, value),
            Comp::Ramp(c) => c.put_scoring(index, value),
            Comp::Sink(c) => c.put_scoring(index, value),
            other => other.base_mut().put_scoring(index, value),
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Comp::Ball(_) => Kind::Ball,
            Comp::TableLayer(_) => Kind::TableLayer,
            Comp::LightGroup(_) => Kind::LightGroup,
            Comp::Wall(_) => Kind::Wall,
            Comp::Plunger(_) => Kind::Plunger,
            Comp::Light(_) => Kind::Light,
            Comp::Flipper(_) => Kind::Flipper,
            Comp::Bumper(_) => Kind::Bumper,
            Comp::PopupTarget(_) => Kind::PopupTarget,
            Comp::Drain(_) => Kind::Drain,
            Comp::Blocker(_) => Kind::Blocker,
            Comp::Kickout(_) => Kind::Kickout,
            Comp::Gate(_) => Kind::Gate,
            Comp::Kickback(_) => Kind::Kickback,
            Comp::Rollover(_) => Kind::Rollover,
            Comp::Oneway(_) => Kind::Oneway,
            Comp::Sink(_) => Kind::Sink,
            Comp::FlagSpinner(_) => Kind::FlagSpinner,
            Comp::SoloTarget(_) => Kind::SoloTarget,
            Comp::LightRollover(_) => Kind::LightRollover,
            Comp::Ramp(_) => Kind::Ramp,
            Comp::Hole(_) => Kind::Hole,
            Comp::Demo(_) => Kind::Demo,
            Comp::Tripwire(_) => Kind::Tripwire,
            Comp::ComponentGroup(_) => Kind::ComponentGroup,
            Comp::LightBargraph(_) => Kind::LightBargraph,
            Comp::Sound(_) => Kind::Sound,
            Comp::Timer(_) => Kind::Timer,
            Comp::TextBox(_) => Kind::TextBox,
        }
    }

    /// Zahlenwert von `pb_vtable_id` (`pinball_structs.h`) – nur fuer den Vergleich mit den C-Dumps.
    pub fn vtable_id(&self) -> u32 {
        match self.kind() {
            Kind::TextBox => 1,
            Kind::Wall => 7,
            Kind::Oneway => 8,
            Kind::Bumper => 9,
            Kind::FlagSpinner => 10,
            Kind::PopupTarget => 11,
            Kind::SoloTarget => 12,
            Kind::Blocker => 13,
            Kind::Gate => 14,
            Kind::Rollover => 15,
            Kind::LightRollover => 16,
            Kind::Tripwire => 17,
            Kind::Kickback => 18,
            Kind::Kickout => 19,
            Kind::Hole => 20,
            Kind::Ramp => 21,
            Kind::Sink => 22,
            Kind::Drain => 23,
            Kind::Plunger => 24,
            Kind::Sound => 25,
            Kind::Timer => 26,
            Kind::Light => 27,
            Kind::LightGroup => 28,
            Kind::LightBargraph => 29,
            Kind::Flipper => 30,
            Kind::Ball => 31,
            Kind::TableLayer => 32,
            Kind::Demo => 33,
            Kind::ComponentGroup => 5,
        }
    }
}

/// `score_struct_super`: Sicherung des Spielerzustands (`TPinballTable::PlayerScores[i]`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerState {
    /// Index der Anzeige in [`Table::scores`].
    pub score_struct: Option<usize>,
    pub score: i32,
    pub score_e9_part: i32,
    pub jackpot_score: i32,
    pub ball_count: i32,
    pub extra_balls: i32,
    pub ball_locked_counter: i32,
}

/// `TPinballTable` samt der vom Original global gehaltenen Spielwelt (Renderer, Kanten, Timer, RNG).
pub struct Table {
    pub comps: Vec<Comp>,
    pub ball_list: Vec<ComponentId>,
    pub edges: Vec<Edge>,
    pub fields: Vec<FieldEffect>,
    pub edge_mgr: EdgeManager,
    pub renderer: Renderer,
    pub timers: TimerQueue,
    pub rng: MsvcRng,
    /// Projektion (`g_pb_proj_matrix`, `_d`, `_centerx`, `_centery`).
    pub proj_mat: Matrix4,
    pub proj_d: f32,
    pub proj_cx: f32,
    pub proj_cy: f32,
    /// Anzeigen: 0..3 Spieler, [`SCORE_BALLCOUNT`], [`SCORE_PLAYER_NUMBER`].
    pub scores: Vec<ScoreDisplay>,
    pub players: [PlayerState; TABLE_MAX_PLAYERS],
    pub cur_score_struct: Option<usize>,

    pub flipper_l: Option<ComponentId>,
    pub flipper_r: Option<ComponentId>,
    pub plunger: Option<ComponentId>,
    pub drain: Option<ComponentId>,
    pub demo: Option<ComponentId>,
    pub light_group: Option<ComponentId>,
    pub info_text_box: Option<ComponentId>,
    pub miss_text_box: Option<ComponentId>,

    pub cheats_used: i32,
    pub sound_index1: i32,
    pub sound_index2: i32,
    pub sound_index3: i32,
    pub ball_in_sink: bool,
    pub cur_score: i32,
    pub cur_score_e9: i32,
    pub light_show_timer: i32,
    pub end_game_timeout_timer: i32,
    pub tilt_timeout_timer: i32,
    pub player_count: i32,
    pub current_player: i32,
    pub x_offset: i32,
    pub y_offset: i32,
    pub width: i32,
    pub height: i32,
    pub gravity: f32,
    pub gravity_angle_x: f32,
    pub gravity_angle_y: f32,
    pub collision_comp_offset: f32,
    pub plunger_pos: (f32, f32),
    pub score_multiplier: i32,
    pub score_added: i32,
    pub score_special1: i32,
    pub score_special2: i32,
    pub score_special2_flag: bool,
    pub score_special3: i32,
    pub score_special3_flag: bool,
    pub unknown_p71: i32,
    pub ball_count: i32,
    pub max_ball_count: i32,
    pub extra_balls: i32,
    pub unknown_p75: i32,
    pub ball_locked_counter: i32,
    pub multiball_flag: bool,
    pub unknown_p78: i32,
    pub replay_active_flag: bool,
    pub replay_timer: i32,
    pub tilt_lock_flag: bool,

    /// Message-Boxen des Originals (`show_message_box`), z. B. "Table cant find:".
    /// `g_pb_time_ticks` (Millisekunden-Ticks, Basis der Timer).
    pub time_ticks: i32,
    /// `g_pb_time_now` (Spielzeit in Sekunden).
    pub time_now: f32,
    /// `g_pb_time_next` (Zeit des naechsten Frames, Demo-Eingaben).
    pub time_next: f32,
    /// Sound-Dauer je Loader-Index (`pb_loader_play_sound` liefert sie).
    pub sound_durations: Vec<f32>,
    /// Nachrichten-Font der Textboxen (`None` = nicht zeichnen).
    pub msg_font: Option<crate::gfx::score::MsgFont>,
    pub msgbox_log: Vec<String>,
    /// Rechtecke, die das Original sofort blittet (Score-Anzeigen); der Renderer/Plattform wertet sie spaeter aus.
    pub pending_blits: Vec<Rect>,
    /// Zustand der Regel-Engine (`g_pb_control_*`): Tag-Verknuepfungen, Tilt-Flag, Hintertuer-Zustand.
    pub control: crate::control::ControlState,
    bmp_cache: HashMap<usize, BitmapId>,
    zmap_cache: HashMap<usize, ZMapId>,
}

/// Verwendete Attribut-IDs (`PINBALL.DAT`, Feldtyp 11).
const ATTR_BALL_OFFSET: i32 = 500;
const ATTR_BALL_VISUAL_Z: i32 = 501;
const ATTR_TABLE_CENTER: i32 = 700;
const ATTR_TABLE_GRAVITY: i32 = 305;
const ATTR_TABLE_GRAV_MULT: i32 = 701;
const ATTR_WALL: i32 = 600;
const ATTR_LIGHT_FLASH_DELAY0: i32 = 0x384;
const ATTR_LIGHT_FLASH_DELAY1: i32 = 0x385;
const ATTR_LIGHTGROUP_SPEED: i32 = 0x387;
const ATTR_LIGHTGROUP_LIGHT_IDS: i32 = 0x403;
const ATTR_BARGRAPH_PULSE: i32 = 0x388;

fn add_capped(acc: i32, score: i32) -> i32 {
    let v = (acc as u32).wrapping_add(score as u32) as i32;
    if v > SCORE_SPECIAL_CAP { SCORE_SPECIAL_CAP } else { v }
}

type WavSize<'w> = &'w mut dyn FnMut(&str) -> Option<i32>;

fn rd_f32(raw: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
}

fn fl(v: &[f32], i: usize) -> f32 {
    v.get(i).copied().unwrap_or(0.0)
}

impl Table {
    /// `pb_init` (Teil bis `table_ctor`) + `pb_table_ctor`: baut Renderer, Projektion und alle Komponenten.
    pub fn build(dat: &DatFile, loader: &mut Loader<'_>, wav: WavSize<'_>) -> Result<Table, String> {
        let tsize = dat.field_labeled("table_size", 10).ok_or("table_size fehlt")?;
        let tw = i32::from(i16::from_le_bytes([tsize[0], tsize[1]]));
        let th = i32::from(i16::from_le_bytes([tsize[2], tsize[3]]));
        let cam = dat.field_labeled("camera_info", 11).ok_or("camera_info fehlt")?;
        let mut src_mat = Matrix4::default();
        for r in 0..3 {
            for c in 0..4 {
                src_mat.row[r][c] = rd_f32(cam, (r * 4 + c) * 4);
            }
        }
        let fov = rd_f32(cam, 48);
        let z_min = rd_f32(cam, 52);
        let z_max = rd_f32(cam, 56);
        let (proj_mat, proj_d, proj_cx, proj_cy) =
            proj_init(&src_mat, fov, (f64::from(tw) * 0.5) as f32, (f64::from(th) * 0.5) as f32);

        let mut renderer = Renderer::render_init(None, z_min, z_max, tw, th);
        if let (Some(bg_raw), true) = (dat.field_labeled("background", 1), true) {
            let bg = Bitmap8::from_dat_field(bg_raw).map_err(|e| format!("background: {e:?}"))?;
            crate::gfx::blit::gdrv_copy_bitmap(&mut renderer.vscreen, bg.width, bg.height, bg.x_pos, bg.y_pos, &bg, 0, 0);
        }

        let mut t = Table {
            comps: Vec::new(),
            ball_list: Vec::new(),
            edges: Vec::new(),
            fields: Vec::new(),
            edge_mgr: EdgeManager::new(0.0, 0.0, 1.0, 1.0),
            renderer,
            timers: TimerQueue::new(150),
            rng: MsvcRng::new(1337),
            proj_mat,
            proj_d,
            proj_cx,
            proj_cy,
            scores: Vec::new(),
            players: [PlayerState::default(); TABLE_MAX_PLAYERS],
            cur_score_struct: None,
            flipper_l: None,
            flipper_r: None,
            plunger: None,
            drain: None,
            demo: None,
            light_group: None,
            info_text_box: None,
            miss_text_box: None,
            cheats_used: 0,
            sound_index1: 0,
            sound_index2: 0,
            sound_index3: 0,
            ball_in_sink: false,
            cur_score: 0,
            cur_score_e9: 0,
            light_show_timer: 0,
            end_game_timeout_timer: 0,
            tilt_timeout_timer: 0,
            player_count: 0,
            current_player: 0,
            x_offset: 0,
            y_offset: 0,
            width: 0,
            height: 0,
            gravity: 0.0,
            gravity_angle_x: 0.0,
            gravity_angle_y: 0.0,
            collision_comp_offset: 0.0,
            plunger_pos: (0.0, 0.0),
            score_multiplier: 0,
            score_added: 0,
            score_special1: 0,
            score_special2: 0,
            score_special2_flag: false,
            score_special3: 0,
            score_special3_flag: false,
            unknown_p71: 0,
            ball_count: 0,
            max_ball_count: 0,
            extra_balls: 0,
            unknown_p75: 0,
            ball_locked_counter: 0,
            multiball_flag: false,
            unknown_p78: 0,
            replay_active_flag: false,
            replay_timer: 0,
            tilt_lock_flag: false,
            time_ticks: 0,
            time_now: 0.0,
            time_next: 0.0,
            sound_durations: Vec::new(),
            msg_font: None,
            msgbox_log: Vec::new(),
            pending_blits: Vec::new(),
            control: crate::control::ControlState::default(),
            bmp_cache: HashMap::new(),
            zmap_cache: HashMap::new(),
        };
        t.table_ctor(dat, loader, wav)?;
        t.sound_durations = loader.sound_list.iter().map(|e| e.duration).collect();
        Ok(t)
    }

    // ------------------------------------------------------------------ Loader-Anbindung

    fn bitmap_for(&mut self, dat: &DatFile, group: usize) -> Result<BitmapId, String> {
        if let Some(&id) = self.bmp_cache.get(&group) {
            return Ok(id);
        }
        let raw = dat.field(group, 1).ok_or_else(|| format!("Bitmap von Gruppe {group} fehlt"))?;
        let bmp = Bitmap8::from_dat_field(raw).map_err(|e| format!("Bitmap {group}: {e:?}"))?;
        let id = self.renderer.add_bitmap(bmp);
        self.bmp_cache.insert(group, id);
        Ok(id)
    }

    fn zmap_for(&mut self, dat: &DatFile, group: usize) -> Result<ZMapId, String> {
        if let Some(&id) = self.zmap_cache.get(&group) {
            return Ok(id);
        }
        let raw = dat.field(group, 12).ok_or_else(|| format!("Z-Map von Gruppe {group} fehlt"))?;
        let zm = ZMap::from_dat_field(raw).map_err(|e| format!("Z-Map {group}: {e:?}"))?;
        let id = self.renderer.add_zmap(zm);
        self.zmap_cache.insert(group, id);
        Ok(id)
    }

    /// `0x01017C6D`: `pb_pinball_component_ctor` (Name, Bitmaps/Z-Maps je Zustand, Sprite).
    fn component_base_ctor(
        &mut self,
        dat: &DatFile,
        loader: &mut Loader<'_>,
        wav: WavSize<'_>,
        group_index: i32,
        load_visual: bool,
    ) -> Result<ComponentBase, String> {
        let gi = (group_index >= 0).then_some(group_index as usize);
        let mut base = ComponentBase::new(gi, None);
        if let Some(g) = gi {
            base.name = loader.query_name(g).map(str::to_owned);
        }
        if load_visual && let Some(g) = gi {
            let states = loader.query_visual_states(g);
            for i in 0..states {
                let vsi = loader
                    .query_visual(g, i, &mut *wav)
                    .map_err(|e| format!("query_visual({g},{i}): {e:?}"))?;
                if let Some(bg) = vsi.bitmap_group {
                    let id = self.bitmap_for(dat, bg)?;
                    base.bitmaps.push(id);
                }
                if let Some(zg) = vsi.zmap_group {
                    let id = self.zmap_for(dat, zg)?;
                    base.zmaps.push(id);
                }
            }
            if let Some(&bmp0) = base.bitmaps.first() {
                let first_zmap = base.zmaps.first().copied();
                let r = |t: &Table, id: BitmapId| {
                    let b = &t.renderer.bitmaps[id.0];
                    Rect { x: b.x_pos - t.x_offset, y: b.y_pos - t.y_offset, width: b.width, height: b.height }
                };
                let mut bbox = r(self, bmp0);
                for &bi in &base.bitmaps[1..] {
                    bbox = enclosing_box(&bbox, &r(self, bi));
                }
                let b0 = r(self, bmp0);
                let visual_type = i32::from(states > 0);
                base.render_sprite =
                    Some(self.renderer.render_create_sprite(visual_type, Some(bmp0), first_zmap, b0.x, b0.y, Some(bbox)));
            }
        }
        Ok(base)
    }

    /// `0x010190B3`: `pb_collision_component_ctor` (inkl. `install_wall` bei `create_wall`).
    fn collision_ctor(
        &mut self,
        dat: &DatFile,
        loader: &mut Loader<'_>,
        wav: WavSize<'_>,
        id: ComponentId,
        group_index: i32,
        create_wall: bool,
    ) -> Result<(CollisionBase, VisualStruct), String> {
        let base = self.component_base_ctor(dat, loader, &mut *wav, group_index, true)?;
        let vsi = if group_index <= 0 {
            VisualStruct::default_vsi()
        } else {
            loader
                .query_visual(group_index as usize, 0, &mut *wav)
                .map_err(|e| format!("query_visual({group_index}): {e:?}"))?
        };
        let mut coll = CollisionBase::new(
            base.group_index,
            base.name.clone(),
            vsi.kicker.threshold,
            vsi.elasticity,
            vsi.smoothness,
            vsi.kicker.boost,
            vsi.kicker.hard_hit_sound_id,
            vsi.soft_hit_sound_id,
        );
        coll.base.bitmaps = base.bitmaps;
        coll.base.zmaps = base.zmaps;
        coll.base.render_sprite = base.render_sprite;
        if group_index > 0 && create_wall {
            let arr = loader
                .query_float_attribute(group_index as usize, 0, ATTR_WALL)
                .map_err(|e| format!("Attribut 600 von Gruppe {group_index}: {e:?}"))?;
            install_wall(
                &arr,
                id.0,
                true,
                vsi.collision_group,
                self.collision_comp_offset,
                &mut self.edges,
                &mut self.edge_mgr,
                &mut coll.edge_list,
            );
        }
        Ok((coll, vsi))
    }

    fn attr(loader: &Loader<'_>, g: i32, id: i32) -> Option<Vec<f32>> {
        loader.query_float_attribute(g as usize, 0, id).ok()
    }

    fn attr_req(loader: &Loader<'_>, g: i32, id: i32) -> Result<Vec<f32>, String> {
        loader
            .query_float_attribute(g as usize, 0, id)
            .map_err(|e| format!("Attribut {id} von Gruppe {g} fehlt: {e:?}"))
    }

    // ------------------------------------------------------------------ Suche (table.c:54-86)

    /// `0x01017648`: `TPinballTable::find_component(char*)` (Fehlschlag: Message-Box "Table cant find:").
    pub fn find_component_by_name(&mut self, name: &str) -> Option<ComponentId> {
        let found = self
            .comps
            .iter()
            .position(|c| c.base().name.as_deref() == Some(name))
            .map(ComponentId);
        if found.is_none() {
            self.msgbox_log.push(format!("Table cant find:{name}"));
        }
        found
    }

    /// `0x010176BE`: `TPinballTable::find_component(int)` (Fehlschlag: Message-Box "Table cant find (lh):").
    /// Gruppe -1 (`None`) trifft zuerst den Ball, dann die TableLayer; andere negative Werte treffen nie.
    pub fn find_component_by_id(&mut self, group_index: i32) -> Option<ComponentId> {
        let found = self
            .comps
            .iter()
            .position(|c| match (c.base().group_index, group_index) {
                (None, -1) => true,
                (Some(g), gi) if gi >= 0 => g == gi as usize,
                _ => false,
            })
            .map(ComponentId);
        if found.is_none() {
            self.msgbox_log.push(format!("Table cant find (lh):{group_index}"));
        }
        found
    }

    // ------------------------------------------------------------------ Punkte & Ballzaehler (table.c:88-125)

    pub(crate) fn score_set(&mut self, idx: usize, value: i32) {
        self.scores[idx].set(value);
    }

    pub(crate) fn score_update(&mut self, idx: usize) {
        let r = &mut self.renderer;
        let bg = r.bg_bitmap.map(|id| &r.bitmaps[id.0]);
        let has_bg = bg.is_some();
        if let Some(rect) = self.scores[idx].update(&mut r.vscreen, bg, has_bg) {
            self.pending_blits.push(rect);
        }
    }

    fn score_erase(&mut self, idx: usize, blit: bool) {
        let r = &mut self.renderer;
        let bg = r.bg_bitmap.map(|id| &r.bitmaps[id.0]);
        if let Some(rect) = self.scores[idx].erase(&mut r.vscreen, bg, blit) {
            self.pending_blits.push(rect);
        }
    }

    /// `0x01017526`: `TPinballTable::AddScore(long)` – liefert die tatsaechlich addierten Punkte.
    pub fn add_score(&mut self, score: i32) -> i32 {
        if self.score_special3_flag {
            self.score_special3 = add_capped(self.score_special3, score);
        }
        if self.score_special2_flag {
            self.score_special2 = add_capped(self.score_special2, score);
        }
        let mult = SCORE_MULTIPLIERS[self.score_multiplier as usize];
        let added = (mult as u32).wrapping_mul(score as u32).wrapping_add(self.score_added as u32) as i32;
        self.cur_score = (self.cur_score as u32).wrapping_add(added as u32) as i32;
        if self.cur_score > SCORE_E9 {
            self.cur_score_e9 += 1;
            self.cur_score = (self.cur_score as u32).wrapping_sub(SCORE_E9 as u32) as i32;
        }
        if let Some(cur) = self.cur_score_struct {
            self.score_set(cur, self.cur_score);
        }
        added
    }

    /// `0x010175AA`: `TPinballTable::ChangeBallCount(int)`.
    pub fn change_ball_count(&mut self, count: i32) {
        self.ball_count = count;
        if count > 0 {
            self.score_set(SCORE_BALLCOUNT, self.max_ball_count - count + 1);
            self.score_update(SCORE_BALLCOUNT);
        } else {
            self.score_erase(SCORE_BALLCOUNT, true);
        }
    }

    // ------------------------------------------------------------------ Konstruktion (table.c:367-434)

    /// `0x0101AAF3`: `TPinballTable::TPinballTable()`.
    fn table_ctor(&mut self, dat: &DatFile, loader: &mut Loader<'_>, wav: WavSize<'_>) -> Result<(), String> {
        self.max_ball_count = TABLE_DEFAULT_MAX_BALLS;

        // Erster Ball (inaktiv, bis er eingeworfen wird).
        let ball_id = self.ball_ctor(dat, loader, &mut *wav)?;
        self.ball_list.push(ball_id);
        if let Comp::Ball(b) = &mut self.comps[ball_id.0] {
            b.base.active_flag = false;
            b.ball.active_flag = false;
        }

        self.table_layer_ctor(dat, loader, &mut *wav)?;

        // Master-Lichtgruppe (Gruppe 0).
        let lg_id = ComponentId(self.comps.len());
        let base = self.component_base_ctor(dat, loader, &mut *wav, 0, false)?;
        self.comps.push(Comp::LightGroup(LightGroup::new(base, 0.0, Vec::new())));
        self.light_group = Some(lg_id);

        // Score-Anzeigen: Spieler 1 = "score1", Spieler 2..4 = Kopien.
        let s1 = ScoreDisplay::from_dat(dat, "score1").ok_or("score1 fehlt")?;
        for i in 0..TABLE_MAX_PLAYERS {
            self.scores.push(s1.clone());
            self.players[i].score_struct = Some(i);
        }
        self.cur_score_struct = Some(0);
        self.current_player = 0;
        self.scores.push(ScoreDisplay::from_dat(dat, "ballcount1").ok_or("ballcount1 fehlt")?);
        self.scores.push(ScoreDisplay::from_dat(dat, "player_number1").ok_or("player_number1 fehlt")?);

        // Alle Teile aus `table_objects`: (Typ, Gruppe)-Paare.
        let handle = loader.query_handle("table_objects").ok_or("table_objects fehlt")?;
        let pairs = loader
            .query_iattribute(handle, TABLE_OBJECTS_ATTR)
            .map_err(|e| format!("table_objects: {e:?}"))?;
        for p in pairs.as_chunks::<2>().0 {
            self.create_object(dat, loader, &mut *wav, i32::from(p[0]), i32::from(p[1]))?;
        }

        self.renderer.build_occlude_list();
        self.info_text_box = self.find_component_by_name("info_text_box");
        self.miss_text_box = self.find_component_by_name("mission_text_box");
        self.make_links();
        Ok(())
    }

    /// `0x01019309`: `TBall::TBall(TPinballTable*)`.
    fn ball_ctor(&mut self, dat: &DatFile, loader: &mut Loader<'_>, wav: WavSize<'_>) -> Result<ComponentId, String> {
        let id = ComponentId(self.comps.len());
        let mut base = self.component_base_ctor(dat, loader, &mut *wav, -1, false)?;
        let handle = loader.query_handle("ball").ok_or("ball fehlt")?;
        let offset = Self::attr_req(loader, handle as i32, ATTR_BALL_OFFSET)?[0];
        let states = loader.query_visual_states(handle);
        let mut ref_pts = Vec::new();
        let mut bmps = Vec::new();
        for i in 0..states {
            let vsi = loader
                .query_visual(handle, i, &mut *wav)
                .map_err(|e| format!("ball query_visual: {e:?}"))?;
            if let Some(bg) = vsi.bitmap_group {
                bmps.push(self.bitmap_for(dat, bg)?);
            }
            let rv = loader
                .query_float_attribute(handle, i, ATTR_BALL_VISUAL_Z)
                .map_err(|e| format!("ball 501: {e:?}"))?;
            ref_pts.push(Vec3 { x: fl(&rv, 0), y: fl(&rv, 1), z: fl(&rv, 2) });
        }
        let sp = self.renderer.render_create_sprite(2, None, None, 0, 0, None);
        base.bitmaps = bmps.clone();
        base.render_sprite = Some(sp);
        base.active_flag = true;
        let mut ball = Ball::new();
        ball.init_visuals(offset, &ref_pts, bmps, &self.proj_mat, sp);
        self.collision_comp_offset = offset;
        self.comps.push(Comp::Ball(BallComp { base, ball }));
        Ok(id)
    }

    /// Cheat `B` (`pb_keydown`): reaktiviert eine inaktive Kugel oder baut eine weitere und setzt sie ein.
    pub fn cheat_add_ball(&mut self) {
        let free = self.ball_list.iter().copied().find(|id| matches!(&self.comps[id.0], Comp::Ball(b) if !b.base.active_flag));
        let Some(id) = free.or_else(|| self.new_ball_like_first()) else { return };
        if let Comp::Ball(b) = &mut self.comps[id.0] {
            b.ball.position = Vec3 { x: 1.0, y: 1.0, z: b.ball.offset };
            b.base.active_flag = true;
            b.ball.active_flag = true;
            b.ball.direction = Vec3::default();
        }
    }

    /// Weitere Kugel mit den Bildern und Massen der ersten (wie `ball_ctor`, ohne erneuten Asset-Zugriff).
    /// `None`, wenn der Renderer voll ist.
    fn new_ball_like_first(&mut self) -> Option<ComponentId> {
        if self.ball_list.len() >= RENDER_MAX_BALLS {
            return None;
        }
        let Comp::Ball(first) = &self.comps[self.ball_list.first()?.0] else { return None };
        let mut base = first.base.clone();
        let mut ball = Ball::new();
        ball.offset = first.ball.offset;
        ball.radius = first.ball.radius;
        ball.inv_radius = first.ball.inv_radius;
        ball.visual_z_array = first.ball.visual_z_array.clone();
        ball.bitmaps = first.ball.bitmaps.clone();
        let sprite = self.renderer.render_create_sprite(2, None, None, 0, 0, None);
        base.render_sprite = Some(sprite);
        ball.render_sprite = Some(sprite);
        let id = ComponentId(self.comps.len());
        self.comps.push(Comp::Ball(BallComp { base, ball }));
        self.ball_list.push(id);
        Some(id)
    }

    /// `0x0101A5AB`: `TTableLayer::TTableLayer(TPinballTable*)`.
    fn table_layer_ctor(&mut self, dat: &DatFile, loader: &mut Loader<'_>, wav: WavSize<'_>) -> Result<(), String> {
        let id = ComponentId(self.comps.len());
        let (mut coll, _) = self.collision_ctor(dat, loader, &mut *wav, id, -1, false)?;
        let handle = loader.query_handle("table").ok_or("table fehlt")?;
        let vsi = loader
            .query_visual(handle, 0, &mut *wav)
            .map_err(|e| format!("table query_visual: {e:?}"))?;

        let center = Self::attr_req(loader, handle as i32, ATTR_TABLE_CENTER)?;
        proj_recenter(&mut self.proj_cx, &mut self.proj_cy, fl(&center, 0), fl(&center, 1));

        let bmp_id = self.bitmap_for(dat, vsi.bitmap_group.ok_or("table-Bitmap fehlt")?)?;
        let zmap_id = match vsi.zmap_group {
            Some(zg) => Some(self.zmap_for(dat, zg)?),
            None => None,
        };
        self.renderer.render_set_background_zmap(zmap_id, 0, 0);
        let (bw, bh, bx, by) = {
            let b = &self.renderer.bitmaps[bmp_id.0];
            (b.width, b.height, b.x_pos, b.y_pos)
        };
        self.renderer
            .render_create_sprite(0, Some(bmp_id), zmap_id, 0, 0, Some(Rect { x: 0, y: 0, width: bw, height: bh }));

        self.sound_index1 = vsi.sound_index_4;
        self.sound_index2 = vsi.sound_index_3;
        self.sound_index3 = vsi.kicker.hard_hit_sound_id;

        let grav = Self::attr(loader, handle as i32, ATTR_TABLE_GRAVITY);
        let (g, gax, gay) = match &grav {
            Some(v) => (fl(v, 0), fl(v, 1), fl(v, 2)),
            None => (25.0, 0.5, f32::from_bits(0x3FC9_0FD8)),
        };
        self.gravity = g;
        self.gravity_angle_x = gax;
        self.gravity_angle_y = gay;
        let gmult = Self::attr(loader, handle as i32, ATTR_TABLE_GRAV_MULT).map(|v| fl(&v, 0));

        self.x_offset = bx;
        self.y_offset = by;
        self.width = bw;
        self.height = bh;

        let poly_raw = Self::attr_req(loader, handle as i32, ATTR_WALL)?;
        let count = fl(&poly_raw, 0) as usize;
        let pts: Vec<[f32; 2]> = poly_raw[1..1 + count * 2].as_chunks::<2>().0.to_vec();
        let (layer, mgr) = TableLayer::build(
            grav.map(|v| (fl(&v, 0), fl(&v, 1), fl(&v, 2))),
            gmult,
            vsi.kicker.threshold,
            vsi.collision_group,
            &pts,
            &mut self.edges,
            &mut self.fields,
        );
        self.edge_mgr = mgr;
        // Kanten/Feld gehoeren dem Tisch-Layer (build() kennt die ComponentId nicht).
        for &e in &layer.edge_list {
            self.edges[e.0].base_mut().wall_obj = id.0;
        }
        if let Some(f) = self.fields.last_mut() {
            f.field_obj = id.0;
        }
        coll.edge_list = layer.edge_list.clone();
        coll.threshold = vsi.kicker.threshold;
        coll.boost = 15.0;
        self.comps.push(Comp::TableLayer(TableLayerComp { coll, layer }));
        Ok(())
    }

    /// `table_create_object` (`table.c:343`).
    fn create_object(
        &mut self,
        dat: &DatFile,
        loader: &mut Loader<'_>,
        wav: WavSize<'_>,
        type_: i32,
        group_index: i32,
    ) -> Result<(), String> {
        let idx = type_ - TABLE_FIRST_OBJECT_TYPE;
        let Some(Some((kind, slot, extra))) = usize::try_from(idx).ok().and_then(|i| OBJECT_CLASSES.get(i)) else {
            return Ok(());
        };
        let id = self.construct(dat, loader, wav, *kind, group_index, *extra)?;
        match slot {
            Slot::Plunger => self.plunger = Some(id),
            Slot::FlipperL => self.flipper_l = Some(id),
            Slot::FlipperR => self.flipper_r = Some(id),
            Slot::Drain => self.drain = Some(id),
            Slot::LightGroupList => {
                let lg = self.light_group.ok_or("keine Master-Lichtgruppe")?;
                if let Comp::LightGroup(g) = &mut self.comps[lg.0] {
                    g.lights.push(id);
                }
            }
            Slot::None => {}
        }
        Ok(())
    }

    /// `eng_construct_component`: baut eine Komponente und haengt sie an die Arena (= `ComponentList`).
    fn construct(
        &mut self,
        dat: &DatFile,
        loader: &mut Loader<'_>,
        wav: WavSize<'_>,
        kind: Kind,
        gi: i32,
        extra: i32,
    ) -> Result<ComponentId, String> {
        let id = ComponentId(self.comps.len());
        let g = gi as usize;
        let mut field_mask = 0u32;
        let comp = match kind {
            Kind::Wall => {
                let (coll, _) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                Comp::Wall(Wall::new(coll, &mut self.renderer))
            }
            Kind::Oneway => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                let pts: &[f32] = if vsi.float_arr_count == 2 { &vsi.float_arr } else { &[] };
                Comp::Oneway(Oneway::new(
                    coll,
                    id.0,
                    vsi.collision_group,
                    self.collision_comp_offset,
                    pts,
                    &mut self.edges,
                    &mut self.edge_mgr,
                ))
            }
            Kind::Plunger => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                let fa = Self::attr_req(loader, gi, 601)?;
                self.plunger_pos = (fl(&fa, 0), fl(&fa, 1));
                Comp::Plunger(Plunger::new(
                    coll,
                    vsi.sound_index_4,
                    vsi.sound_index_3,
                    vsi.kicker.hard_hit_sound_id,
                    fl(&fa, 0),
                    fl(&fa, 1),
                ))
            }
            Kind::Light => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, true)?;
                let d0 = fl(&Self::attr_req(loader, gi, ATTR_LIGHT_FLASH_DELAY0)?, 0);
                let d1 = fl(&Self::attr_req(loader, gi, ATTR_LIGHT_FLASH_DELAY1)?, 0);
                Comp::Light(Light::new(base, d0, d1, &mut self.timers, &mut self.renderer))
            }
            Kind::Flipper => {
                let (mut coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                coll.hard_hit_sound_id = vsi.sound_index_4;
                coll.soft_hit_sound_id = vsi.sound_index_3;
                coll.elasticity = vsi.elasticity;
                coll.smoothness = vsi.smoothness;
                let v3 = |v: &[f32]| Vec3 { x: fl(v, 0), y: fl(v, 1), z: fl(v, 2) };
                let impulse = fl(&Self::attr_req(loader, gi, 0x323)?, 0);
                let retract = fl(&Self::attr_req(loader, gi, 0x325)?, 0);
                let extend = fl(&Self::attr_req(loader, gi, 0x324)?, 0);
                let t2 = v3(&Self::attr_req(loader, gi, 0x322)?);
                let t1 = v3(&Self::attr_req(loader, gi, 0x321)?);
                let origin = v3(&Self::attr_req(loader, gi, 0x320)?);
                let edge = FlipperEdge::new(
                    id.0,
                    true,
                    vsi.collision_group,
                    self.collision_comp_offset,
                    origin,
                    t1,
                    t2,
                    extend,
                    retract,
                    impulse,
                    coll.elasticity,
                    coll.smoothness,
                );
                let eid = EdgeId(self.edges.len());
                edge.place_in_grid(&mut self.edge_mgr, eid);
                self.edges.push(Edge::Flipper(EdgeSegment::new(id.0, true, vsi.collision_group)));
                let frames = coll.base.bitmaps.len() as i32;
                let flipper = Flipper::new(edge, frames, vsi.sound_index_4, vsi.sound_index_3);
                Comp::Flipper(FlipperComp { coll, flipper, edge_id: eid })
            }
            Kind::Bumper => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                let tt = fl(&Self::attr_req(loader, gi, 407)?, 0);
                Comp::Bumper(Bumper::new(coll, tt, vsi.sound_index_4, vsi.sound_index_3))
            }
            Kind::PopupTarget => {
                let (coll, _) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                let tt = fl(&Self::attr_req(loader, gi, 407)?, 0);
                Comp::PopupTarget(PopupTarget::new(coll, tt))
            }
            Kind::Drain => {
                let (coll, _) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                let tt = fl(&Self::attr_req(loader, gi, 407)?, 0);
                Comp::Drain(Drain::new(coll, tt))
            }
            Kind::Blocker => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                Comp::Blocker(Blocker::new(coll, vsi.sound_index_4, vsi.sound_index_3, &mut self.renderer))
            }
            Kind::Kickout => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                field_mask = vsi.collision_group;
                let rm = fl(&Self::attr_req(loader, gi, 306)?, 0);
                let ff = fl(&Self::attr_req(loader, gi, 305)?, 0);
                let bz = fl(&Self::attr_req(loader, gi, 408)?, 2);
                Comp::Kickout(Kickout::new(
                    coll,
                    id.0,
                    vsi.collision_group,
                    extra,
                    rm,
                    ff,
                    &vsi.float_arr,
                    bz,
                    vsi.kicker.throw_ball_mult,
                    vsi.kicker.throw_ball_angle,
                    vsi.kicker.throw_ball_angle_mult,
                    vsi.kicker.boost,
                    &mut self.edges,
                    &mut self.edge_mgr,
                ))
            }
            Kind::Gate => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                let (gate, _ctrl) = Gate::new(coll, vsi.sound_index_4, vsi.sound_index_3, &mut self.renderer);
                Comp::Gate(gate)
            }
            Kind::Kickback => {
                let (coll, _) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                Comp::Kickback(Kickback::new(coll))
            }
            Kind::Rollover => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                let mut r = Rollover::new(coll, &mut self.renderer);
                let a600 = Self::attr_req(loader, gi, 600)?;
                let a603 = Self::attr_req(loader, gi, 603)?;
                r.build_walls(id.0, vsi.collision_group, &a600, &a603, &mut self.edges, &mut self.edge_mgr);
                Comp::Rollover(r)
            }
            Kind::Sink => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                let pos = Self::attr_req(loader, gi, 601)?;
                let tt = fl(&Self::attr_req(loader, gi, 407)?, 0);
                Comp::Sink(Sink::new(
                    coll,
                    vsi.kicker.throw_ball_mult,
                    vsi.kicker.throw_ball_angle,
                    vsi.kicker.throw_ball_angle_mult,
                    vsi.kicker.boost,
                    vsi.sound_index_4,
                    vsi.sound_index_3,
                    fl(&pos, 0),
                    fl(&pos, 1),
                    tt,
                ))
            }
            Kind::FlagSpinner => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                let dec = Self::attr(loader, gi, 1202).map(|v| fl(&v, 0));
                let maxs = Self::attr(loader, gi, 1200).map(|v| fl(&v, 0));
                let mins = Self::attr(loader, gi, 1201).map(|v| fl(&v, 0));
                Comp::FlagSpinner(FlagSpinner::new(
                    coll,
                    id.0,
                    vsi.collision_group,
                    &vsi.float_arr,
                    dec,
                    maxs,
                    mins,
                    &mut self.edges,
                    &mut self.edge_mgr,
                ))
            }
            Kind::SoloTarget => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                Comp::SoloTarget(SoloTarget::new(
                    coll,
                    vsi.sound_index_4,
                    &mut self.timers,
                    &mut self.renderer,
                    self.x_offset,
                    self.y_offset,
                ))
            }
            Kind::LightRollover => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                let dt = fl(&Self::attr_req(loader, gi, 407)?, 0);
                let mut lr = LightRollover::new(coll, dt, &mut self.renderer);
                let a600 = Self::attr_req(loader, gi, 600)?;
                let a603 = Self::attr_req(loader, gi, 603)?;
                lr.base.build_walls(id.0, vsi.collision_group, &a600, &a603, &mut self.edges, &mut self.edge_mgr);
                Comp::LightRollover(lr)
            }
            Kind::Ramp => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                field_mask = vsi.collision_group;
                let a701 = Self::attr(loader, gi, 701).map(|v| fl(&v, 0));
                let a1305 = Self::attr(loader, gi, 1305).map(|v| fl(&v, 0));
                let a1300 = Self::attr_req(loader, gi, 1300)?;
                let a1301 = Self::attr_req(loader, gi, 1301)?;
                let a1302 = Self::attr_req(loader, gi, 1302)?;
                let a1303 = Self::attr_req(loader, gi, 1303)?;
                Comp::Ramp(Ramp::new(
                    coll,
                    id.0,
                    vsi.collision_group,
                    self.gravity,
                    a701,
                    a1305,
                    &a1300,
                    &a1301,
                    &a1302,
                    &a1303,
                    &mut self.edges,
                    &mut self.edge_mgr,
                ))
            }
            Kind::Hole => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                field_mask = vsi.collision_group;
                let a407 = Self::attr(loader, gi, 407).map(|v| fl(&v, 0));
                let a701 = Self::attr(loader, gi, 701).map(|v| fl(&v, 0));
                let rm = fl(&Self::attr_req(loader, gi, 306)?, 0);
                let ff = fl(&Self::attr_req(loader, gi, 305)?, 0);
                let min_z = fl(&Self::attr_req(loader, gi, 408)?, 2);
                let a1304 = fl(&Self::attr_req(loader, gi, 1304)?, 0);
                Comp::Hole(Hole::new(
                    coll,
                    id.0,
                    vsi.collision_group,
                    a407,
                    a701,
                    rm,
                    ff,
                    &vsi.float_arr,
                    min_z,
                    a1304,
                    &mut self.edges,
                    &mut self.edge_mgr,
                ))
            }
            Kind::Demo => {
                let (coll, vsi) = self.collision_ctor(dat, loader, &mut *wav, id, gi, false)?;
                let timings = Self::attr(loader, gi, 407).filter(|v| v.len() >= 4).map(|v| [v[0], v[1], v[2], v[3]]);
                let w: Vec<Vec<f32>> = (1400..=1404)
                    .map(|a| Self::attr_req(loader, gi, a))
                    .collect::<Result<_, _>>()?;
                let d = Demo::new(
                    coll,
                    id.0,
                    vsi.collision_group,
                    self.collision_comp_offset,
                    timings,
                    [&w[0], &w[1], &w[2], &w[3], &w[4]],
                    &mut self.edges,
                    &mut self.edge_mgr,
                );
                self.demo = Some(id);
                Comp::Demo(d)
            }
            Kind::Tripwire => {
                let (coll, _) = self.collision_ctor(dat, loader, &mut *wav, id, gi, true)?;
                Comp::Tripwire(Tripwire::new(coll))
            }
            Kind::LightGroup => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, false)?;
                let (speed, lights) = if gi > 0 {
                    let speed = fl(&Self::attr_req(loader, gi, ATTR_LIGHTGROUP_SPEED)?, 0);
                    let ids = loader
                        .query_iattribute(g, ATTR_LIGHTGROUP_LIGHT_IDS)
                        .map_err(|e| format!("LightGroup {gi} ids: {e:?}"))?;
                    let lights = ids
                        .iter()
                        .filter_map(|&i| self.find_component_by_id(i32::from(i)))
                        .collect::<Vec<_>>();
                    (speed, lights)
                } else {
                    (0.0, Vec::new())
                };
                Comp::LightGroup(LightGroup::new(base, speed, lights))
            }
            Kind::LightBargraph => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, false)?;
                let speed = fl(&Self::attr_req(loader, gi, ATTR_LIGHTGROUP_SPEED)?, 0);
                let ids = loader
                    .query_iattribute(g, ATTR_LIGHTGROUP_LIGHT_IDS)
                    .map_err(|e| format!("Bargraph {gi} ids: {e:?}"))?;
                let lights = ids
                    .iter()
                    .filter_map(|&i| self.find_component_by_id(i32::from(i)))
                    .collect::<Vec<_>>();
                let pulse = match Self::attr(loader, gi, ATTR_BARGRAPH_PULSE) {
                    Some(v) => v.iter().copied().take(lights.len() * 2).collect(),
                    None => Vec::new(),
                };
                Comp::LightBargraph(LightBargraph::new(base, speed, lights, pulse))
            }
            Kind::ComponentGroup => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, false)?;
                let mut members = Vec::new();
                if gi > 0
                    && let Ok(ids) = loader.query_iattribute(g, 1027)
                {
                    for &i in &ids {
                        if let Some(m) = self.find_component_by_id(i32::from(i)) {
                            members.push(m);
                        }
                    }
                }
                let mut cg = ComponentGroup::new(base.group_index, base.name.clone(), members);
                cg.base = base;
                Comp::ComponentGroup(cg)
            }
            Kind::Sound => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, true)?;
                let vsi = loader
                    .query_visual(g, 0, &mut *wav)
                    .map_err(|e| format!("Sound {gi}: {e:?}"))?;
                let mut s = SoundComponent::new(base.group_index, base.name.clone(), vsi.sound_index_4);
                s.base = base;
                Comp::Sound(s)
            }
            Kind::Timer => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, true)?;
                let mut t = TimerComponent::new(base.group_index, base.name.clone());
                t.base = base;
                Comp::Timer(t)
            }
            Kind::TextBox => {
                let base = self.component_base_ctor(dat, loader, &mut *wav, gi, true)?;
                let (x, y, w, h) = if gi > 0 {
                    let a = loader
                        .query_iattribute(g, 1500)
                        .map_err(|e| format!("TextBox {gi}: {e:?}"))?;
                    (i32::from(a[0]), i32::from(a[1]), i32::from(a[2]), i32::from(a[3]))
                } else {
                    (0, 0, 0, 0)
                };
                Comp::TextBox(TextBoxComp { base, text_box: TextBox::new(x, y, w, h, id.0 as u32) })
            }
            Kind::Ball | Kind::TableLayer => return Err("Ball/TableLayer werden nicht ueber table_objects gebaut".into()),
        };
        self.register_field(id, &comp, field_mask);
        self.comps.push(comp);
        Ok(id)
    }

    /// `edges_insert_circle`/`edges_insert_square` mit dem Feld-Struct der Komponente (Hole, Kickout, Ramp).
    fn register_field(&mut self, id: ComponentId, comp: &Comp, mask: u32) {
        let active = comp.base().active_flag;
        let new_field = |t: &mut Table| {
            let fid = FieldId(t.fields.len());
            t.fields.push(FieldEffect { active, mask, field_obj: id.0 });
            fid
        };
        match comp {
            Comp::Hole(h) => {
                let fid = new_field(self);
                self.edge_mgr.insert_circle(&h.circle, None, Some(fid));
            }
            Comp::Kickout(k) => {
                let fid = new_field(self);
                self.edge_mgr.insert_circle(&k.circle, None, Some(fid));
            }
            Comp::Ramp(r) => {
                let fid = new_field(self);
                let (y0, x0, y1, x1) = r.field_bounds;
                self.edge_mgr.insert_square(y0, x0, y1, x1, None, Some(fid));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn g1_object_class_table_matches_original_order() {
        assert_eq!(OBJECT_CLASSES.len(), 34);
        assert_eq!(OBJECT_CLASSES[0].map(|c| c.0), Some(Kind::Wall));
        assert_eq!(OBJECT_CLASSES[12], Some((Kind::Kickout, Slot::None, 1)));
        assert_eq!(OBJECT_CLASSES[29], Some((Kind::Kickout, Slot::None, 0)));
        assert!(OBJECT_CLASSES[8].is_none() && OBJECT_CLASSES[9].is_none());
        assert!(OBJECT_CLASSES[25].is_none() && OBJECT_CLASSES[27].is_none());
        assert_eq!(OBJECT_CLASSES[33].map(|c| c.0), Some(Kind::TextBox));
    }

}
