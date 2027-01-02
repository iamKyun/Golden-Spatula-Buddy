#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app_update;
mod appearance;
#[cfg(test)]
mod bench;
mod board_mark;
mod capture;
mod coach;
mod data;
mod desktop;
mod diagnostics;
mod download;
mod knowledge;
mod merge;
mod overlay;
mod reader;
mod roster_file;
mod season_rules;
mod smeech;
#[cfg(feature = "smoke")]
mod smoke;
mod sound;
mod symbols;
mod synergy;
mod viewport;
mod vision_update;
mod voice;
mod worker;

use desktop::post;
use std::sync::{
    atomic::{AtomicBool, AtomicU64},
    mpsc, Arc, RwLock,
};
struct Shared {
    dir: std::path::PathBuf,
    tx: mpsc::Sender<worker::Task>,
    lib: RwLock<Arc<serde_json::Value>>,
    epoch: AtomicU64,
    live: AtomicBool,
    busy: AtomicBool,
    playing: AtomicBool,
    model_checks: mpsc::SyncSender<()>,
    hud: overlay::Hub,
    log: diagnostics::Log,
}
type StateRef = Arc<Shared>;

fn low_priority() {
    use windows::Win32::System::Threading::*;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
fn main() {
    let root = std::env::current_exe()
        .expect("无法定位程序")
        .parent()
        .unwrap()
        .to_owned();
    desktop::run(root);
}
