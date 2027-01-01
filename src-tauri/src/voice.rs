//! Optional offline Windows speech. Keep the COM object on a single low-priority thread.
use std::sync::{mpsc, OnceLock};
use tauri::AppHandle;
use windows::{
    core::HSTRING,
    Win32::{
        Media::Speech::{ISpVoice, SpVoice, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED,
        },
    },
};

#[derive(Default)]
pub struct Voice(OnceLock<mpsc::Sender<String>>);
impl Voice {
    pub fn stop(&self) {
        crate::sound::speech("");
        if let Some(tx) = self.0.get() {
            let _ = tx.send(String::new());
        }
    }
    pub fn say(&self, app: &AppHandle, line: &str) {
        crate::sound::speech(line);
        let tx = self.0.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<String>();
            let handle = app.clone();
            std::thread::spawn(move || {
                crate::low_priority();
                if speak(rx).is_err() {
                    crate::sound::speech("");
                    crate::post(&handle, "toast", "本机语音不可用，请检查 Windows 语音包");
                }
            });
            tx
        });
        if tx.send(line.chars().take(48).collect()).is_err() {
            crate::sound::speech("");
        }
    }
}
fn speak(rx: mpsc::Receiver<String>) -> windows::core::Result<()> {
    // The worker owns both the COM apartment and voice until the channel is closed.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = (|| {
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
            let _ = voice.SetRate(2);
            let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32;
            while let Ok(mut line) = rx.recv() {
                for latest in rx.try_iter() {
                    line = latest;
                }
                voice.Speak(&HSTRING::from(line), flags, None)?;
            }
            Ok(())
        })();
        CoUninitialize();
        result
    }
}
