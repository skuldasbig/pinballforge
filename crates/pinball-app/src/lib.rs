//! egui-Anwendung (eine Codebasis fuer nativ und Web).

mod app;
pub mod archive_loader;
pub mod controller;
pub mod game_loop;
pub mod input_map;
pub mod music;
#[cfg(not(target_arch = "wasm32"))]
pub mod native_assets;

pub use app::{
    ARCHIVE_ORG_PAGE_URL, MissingAssetsInfo, PinballApp, TEST_SOUND_NAMES, UploadOutcome,
    WebAssetBridge, fit_table_size,
};
pub use controller::{ControllerHost, ControllerMapper, PadAxis, PadButton, PadEvent};
pub use game_loop::{
    FixedTimestep, GameSession, HighScorePrompt, MAX_FRAME_DELTA_US, STEP_MS, STEP_US,
};
pub use input_map::{KeyBindings, egui_key_to_vk, vk_display_name, vk_to_egui_key};
