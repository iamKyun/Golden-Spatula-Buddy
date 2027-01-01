//! Dedicated one-shot poster import. The live observer and its logs never see these bytes.
use super::{poster, poster_local, Config, Profiles, CONFIG_LOCK};
use crate::{post, StateRef};
use anyhow::{anyhow, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures::{
    channel::oneshot,
    future::{select, Either},
};
use image::{
    codecs::jpeg::JpegEncoder, imageops, DynamicImage, ImageDecoder, ImageFormat, ImageReader,
    RgbImage,
};
use serde_json::{json, Value};
use std::{
    io::Cursor,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

const INPUT_LIMIT: usize = 16 * 1024 * 1024;
const MAX_EDGE: u32 = 10_000;
const MAX_PIXELS: u64 = 12_000_000;
const JPEG_EDGE: u32 = 2560;
const SIZE_ERROR: &str = "攻略图单边不能超过 10000 像素，整张图不能超过 1200 万像素";

struct Active {
    // A freshly loaded WebView can reuse a number. Only this exact worker may finish.
    request: Arc<u64>,
    cancel: oneshot::Sender<()>,
}
struct Session {
    latest: u64,
    active: Option<Active>,
}

static SESSION: Mutex<Session> = Mutex::new(Session {
    latest: 0,
    active: None,
});
// A cancelled local OCR call cannot be interrupted mid-frame. Keep at most one
// full-resolution decode + analysis in memory, independently of the network.
static PIXELS: Mutex<()> = Mutex::new(());

impl Session {
    fn cancel(&mut self, id: Option<u64>) {
        // The cancel IPC can overtake the image IPC. Keep a high-water mark even
        // if no worker has registered, so a late image cannot start an upload.
        if let Some(n) = id {
            if n < self.latest {
                return;
            }
            self.latest = n;
        }
        if let Some(work) = self.active.take() {
            let _ = work.cancel.send(());
        }
    }

    fn reserve(&mut self, id: u64) -> bool {
        if id <= self.latest {
            return false;
        }
        self.cancel(Some(id));
        true
    }

    fn same(&self, request: &Arc<u64>) -> bool {
        self.active
            .as_ref()
            .is_some_and(|work| Arc::ptr_eq(&work.request, request))
    }
}

pub(crate) fn cancel_all() {
    SESSION.lock().unwrap().cancel(None);
}

pub(crate) fn reset_session() {
    let mut session = SESSION.lock().unwrap();
    session.cancel(None);
    session.latest = 0;
}

fn selected(profiles: &Profiles, msg: &Value) -> Result<Config> {
    let c = profiles.current();
    let id = profiles.public()["profileId"]
        .as_u64()
        .filter(|&n| n > 0)
        .context("请先在大模型 API 设置中保存一个支持图片的接口")?;
    ensure!(
        (msg["profileId"].as_u64() == Some(id)
            || msg["profileId"]
                .as_str()
                .is_some_and(|s| s == id.to_string()))
            && msg["base"] == c.base
            && msg["model"] == c.model
            && !c.base.is_empty()
            && !c.model.is_empty(),
        "当前接口或模型已更改，请重新确认发送图片"
    );
    Ok(c)
}

fn dimensions(w: u32, h: u32) -> Result<()> {
    ensure!(
        (1..=MAX_EDGE).contains(&w)
            && (1..=MAX_EDGE).contains(&h)
            && u64::from(w) * u64::from(h) <= MAX_PIXELS,
        SIZE_ERROR
    );
    Ok(())
}

fn decode(encoded: String) -> Result<RgbImage> {
    let limit = "请选择 16 MiB 以内的 PNG 或 JPEG 攻略图";
    ensure!(
        !encoded.is_empty() && encoded.len() <= INPUT_LIMIT.div_ceil(3) * 4,
        limit
    );
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| anyhow!("图片数据不完整，请重新选择"))?;
    ensure!(bytes.len() <= INPUT_LIMIT, limit);
    let format = image::guess_format(&bytes).map_err(|_| anyhow!(limit))?;
    ensure!(
        matches!(format, ImageFormat::Png | ImageFormat::Jpeg),
        limit
    );
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| anyhow!("无法读取图片，请检查 PNG 或 JPEG 文件"))?;
    let (w, h) = decoder.dimensions();
    dimensions(w, h)?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder)
        .map_err(|_| anyhow!("图片损坏或无法解码，请重新选择"))?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation)
    }
    // Never disclose hidden RGB values under a transparent PNG layer.
    if !image.color().has_alpha() {
        return Ok(image.into_rgb8());
    }
    let rgba = image.into_rgba8();
    Ok(RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        image::Rgb(
            [r, g, b].map(|v| (255 - ((255 - u32::from(v)) * u32::from(a) + 127) / 255) as u8),
        )
    }))
}

fn jpeg(img: RgbImage) -> Result<String> {
    let (w, h) = img.dimensions();
    let max = w.max(h);
    let scaled = if max > JPEG_EDGE {
        let resize = |n: u32| ((n * JPEG_EDGE + max / 2) / max).max(1);
        imageops::resize(&img, resize(w), resize(h), imageops::FilterType::Triangle)
    } else {
        img
    };
    // Only RGB pixels reach a fresh encoder, no source metadata or trailing bytes.
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, 93)
        .encode_image(&scaled)
        .map_err(|_| anyhow!("图片转换失败，请裁剪后重试"))?;
    ensure!(
        data.len() <= 8 * 1024 * 1024,
        "转换后的图片超过 8 MiB，请裁剪到阵容区域"
    );
    Ok(STANDARD.encode(data))
}

fn run(
    db: &Value,
    dir: &Path,
    raw: String,
    config: Option<Config>,
    mut cancelled: oneshot::Receiver<()>,
) -> Result<Value> {
    let encoded = {
        let _pixels = PIXELS.lock().unwrap();
        ensure!(matches!(cancelled.try_recv(), Ok(None)), "识图已取消");
        let img = decode(raw)?;
        ensure!(matches!(cancelled.try_recv(), Ok(None)), "识图已取消");
        if config.is_none() {
            let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
            let result = poster_local::recognize(db, dir, &img);
            if initialized {
                unsafe { RoUninitialize() }
            }
            return result;
        }
        jpeg(img)?
    };
    let config = config.context("未选择识图接口")?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| anyhow!("无法初始化识图服务"))?;
    rt.block_on(async {
        let task = tokio::time::timeout(
            Duration::from_secs(90),
            poster::recognize(&config, db, &encoded),
        );
        match select(cancelled, Box::pin(task)).await {
            Either::Left(_) => anyhow::bail!("识图已取消"),
            Either::Right((reply, _)) => reply.context("识图超时，请稍后重试或改用本地识别")?,
        }
    })
}

fn result(app: &AppHandle, db: &Value, id: u64, out: Result<Value>) {
    let mut data = json!({"request":id,"set":db["set"],"version":db["version"]});
    match out {
        Ok(value) => data["result"] = value,
        Err(error) => data["error"] = Value::String(error.to_string()),
    }
    post(app, "posterResult", data);
}

pub(crate) fn dispatch(app: &AppHandle, dir: &Path, mut msg: Value) -> Result<()> {
    let id = msg["request"]
        .as_u64()
        .filter(|n| (1..=(1u64 << 53) - 1).contains(n))
        .context("缺少有效识图请求编号")?;
    let ai = match msg["type"].as_str() {
        Some("cancelPoster") => {
            SESSION.lock().unwrap().cancel(Some(id));
            return Ok(());
        }
        Some("readPoster") => false,
        Some("readPosterAI") => true,
        _ => anyhow::bail!("未知识图操作"),
    };
    // Same lock order as config updates and library replacement: config, library, active.
    let _guard = CONFIG_LOCK.lock().unwrap();
    let state = app.state::<StateRef>();
    let library = state.lib.read().unwrap();
    let db = library.clone();
    let mut session = SESSION.lock().unwrap();
    if !session.reserve(id) {
        return Ok(());
    }
    let request = Arc::new(id);
    let ready = (|| -> Result<_> {
        ensure!(
            db["set"].is_u64()
                && db["version"].is_string()
                && msg["set"] == db["set"]
                && msg["version"] == db["version"],
            "赛季或版本资料已变化，请重新选择攻略图"
        );
        let config = if ai {
            let profiles =
                Profiles::load(dir).map_err(|_| anyhow!("无法读取已保存的大模型 API 设置"))?;
            Some(selected(&profiles, &msg)?)
        } else {
            None
        };
        let Some(Value::String(raw)) = msg.get_mut("image").map(Value::take) else {
            anyhow::bail!("请选择一张攻略图")
        };
        ensure!(
            !raw.is_empty() && raw.len() <= INPUT_LIMIT.div_ceil(3) * 4,
            "请选择 16 MiB 以内的 PNG 或 JPEG 攻略图"
        );
        Ok((raw, config))
    })();
    let (raw, config) = match ready {
        Ok(work) => work,
        Err(err) => {
            result(app, &db, id, Err(err));
            return Ok(());
        }
    };
    let (tx, rx) = oneshot::channel();
    session.active = Some(Active {
        request: request.clone(),
        cancel: tx,
    });
    let app = app.clone();
    let dir = dir.join("img");
    let worker = std::thread::Builder::new()
        .name("poster-import".into())
        .spawn(move || {
            crate::low_priority();
            let out = run(&db, &dir, raw, config, rx);
            let mut session = SESSION.lock().unwrap();
            if session.same(&request) {
                session.active = None;
                result(&app, &db, id, out);
            }
        });
    if worker.is_err() {
        session.active = None;
        anyhow::bail!("暂时无法启动识图，请稍后再试");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_current_saved_profile_can_receive_the_image() -> Result<()> {
        let profiles: Profiles = serde_json::from_value(json!({
            "active":2,"next_id":3,"enabled":false,
            "profiles":[
                {"id":1,"name":"其他","base":"http://127.0.0.1:9876/v1","model":"vision"},
                {"id":2,"name":"当前","base":"http://127.0.0.1:9876/v1","model":"vision","token":[4,5,6]}
            ]
        }))?;
        let mut msg = json!({"profileId":"2","base":"http://127.0.0.1:9876/v1","model":"vision","key":"NEVER_SEND"});
        assert_eq!(selected(&profiles, &msg)?.token, vec![4, 5, 6]);
        msg["profileId"] = json!(2);
        assert!(selected(&profiles, &msg).is_ok());
        for (key, wrong) in [
            ("profileId", json!(1)),
            ("profileId", Value::Null),
            ("profileId", json!("02")),
            ("base", json!("http://127.0.0.1:8888/v1")),
            ("model", json!("text-only")),
        ] {
            let mut stale = msg.clone();
            stale[key] = wrong;
            assert!(selected(&profiles, &stale).is_err());
        }
        Ok(())
    }

    #[test]
    fn malformed_or_oversize_inputs_do_not_expose_source_text() {
        assert!(dimensions(10_000, 1200).is_ok());
        for (w, h) in [
            (10_001, 1),
            (1, 10_001),
            (0, 1),
            (1, 0),
            (3000, 4001),
            (u32::MAX, u32::MAX),
        ] {
            assert!(dimensions(w, h).is_err());
        }
        for text in [
            "data:image/png;base64,NEVER_SEND".to_string(),
            STANDARD.encode(b"NEVER_SEND"),
            STANDARD.encode(b"BMNEVER_SEND"),
            STANDARD.encode(b"\xff\xd8\xffNEVER_SEND"),
        ] {
            let error = decode(text).unwrap_err();
            assert!(!format!("{error:#}").contains("NEVER_SEND"));
        }
    }

    #[test]
    fn png_alpha_is_flattened_and_only_the_ai_copy_is_scaled() -> Result<()> {
        let source = image::RgbaImage::from_fn(3000, 30, |x, _| {
            if x == 0 {
                image::Rgba([10, 20, 30, 0])
            } else {
                image::Rgba([33, 44, 55, 255])
            }
        });
        let mut bytes = Cursor::new(vec![]);
        source.write_to(&mut bytes, ImageFormat::Png)?;
        let image = decode(STANDARD.encode(bytes.into_inner()))?;
        assert_eq!(image.dimensions(), (3000, 30));
        assert_eq!(image.get_pixel(0, 0).0, [255; 3]);
        assert_eq!(image.get_pixel(1, 0).0, [33, 44, 55]);
        let copy = decode(jpeg(image)?)?;
        assert_eq!(copy.dimensions(), (2560, 26));
        Ok(())
    }

    #[test]
    fn jpeg_comments_and_trailing_data_cannot_reach_the_upload() -> Result<()> {
        let mut original = STANDARD.decode(jpeg(RgbImage::new(21, 11))?)?;
        // JPEG comment (two-byte length includes its own two bytes).
        original.splice(2..2, b"\xff\xfe\x00\x0cNEVER_SEND".iter().copied());
        original.extend_from_slice(b"NEVER_SEND");
        let visible = decode(STANDARD.encode(original))?;
        assert_eq!(visible.dimensions(), (21, 11));
        let upload = STANDARD.decode(jpeg(visible)?)?;
        assert!(!upload.windows(10).any(|w| w == b"NEVER_SEND"));
        Ok(())
    }

    #[test]
    fn late_or_replayed_image_ipc_cannot_restart_a_cancelled_or_finished_import() {
        let mut session = Session {
            latest: 0,
            active: None,
        };
        session.cancel(Some(18));
        assert!(!session.reserve(18));
        assert!(!session.reserve(17));
        assert!(session.reserve(19));
        assert!(!session.reserve(19));
        let request = Arc::new(19);
        let (tx, mut rx) = oneshot::channel();
        session.active = Some(Active {
            request: request.clone(),
            cancel: tx,
        });
        session.cancel(Some(17));
        assert!(session.same(&request));
        assert!(session.reserve(20));
        assert_eq!(rx.try_recv(), Ok(Some(())));
        assert!(!session.same(&request));
        session.cancel(None);
        assert!(!session.reserve(20));
        assert!(session.reserve(21));
    }

    #[test]
    fn cancellation_is_scoped_to_the_exact_request_and_never_starts_an_upload() {
        let request = Arc::new(42);
        let (tx, rx) = oneshot::channel();
        let mut session = Session {
            latest: 42,
            active: Some(Active {
                request: request.clone(),
                cancel: tx,
            }),
        };
        session.cancel(Some(9));
        assert!(session.same(&request));
        assert!(!session.same(&Arc::new(42)));
        session.cancel(Some(42));
        assert!(session.active.is_none());
        let err = run(
            &Value::Null,
            Path::new(""),
            "NEVER_SEND".into(),
            Some(Config::default()),
            rx,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "识图已取消");
    }
}
