#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod appearance;
#[cfg(test)]
mod bench;
mod capture;
mod coach;
mod data;
mod desktop;
mod knowledge;
mod overlay;
mod panel;
mod reader;
mod smeech;
mod synergy;
#[cfg(feature = "smoke")]
mod smoke;
mod symbols;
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
    layout: panel::Layout,
    hud: overlay::Hub,
    voice: voice::Voice,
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
