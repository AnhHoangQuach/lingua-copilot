//! Native audio capture: system speakers (loopback), a single app such as Zoom,
//! or a microphone. Output is 16 kHz mono 16-bit PCM, ready for speech-to-text.

use crate::app::ports::{AudioInput, ErrorCallback, PcmSink, RunningCapture};
use crate::domain::audio::{SourceList, SourceOption, SAMPLE_RATE};
use capture_system_or_process_audio::{
    discover_query, request, request_permissions, ByteOrder, CaptureManager, CaptureTarget,
    Channel, DefaultDeviceMode, DiscoveryQuery, DitherMode, Format, Layout, MixerConfig,
    OutputConverterConfig, SampleType, Stop, TargetKind,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SYSTEM_ID: &str = "system";
const DEFAULT_MIC_ID: &str = "mic-default";

/// Targets found by the last discovery, keyed by the id the UI sends back.
#[derive(Default)]
struct TargetRegistry {
    targets: HashMap<String, CaptureTarget>,
}

impl TargetRegistry {
    fn resolve(&self, id: &str) -> Option<CaptureTarget> {
        match id {
            SYSTEM_ID => Some(CaptureTarget::default_output(DefaultDeviceMode::Follow)),
            DEFAULT_MIC_ID => Some(CaptureTarget::microphone(DefaultDeviceMode::Follow)),
            other => self.targets.get(other).cloned(),
        }
    }
}

fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// List what can be captured. Applications currently playing audio come first,
/// so the call app (Zoom, Meet in a browser, Teams…) is easy to pick.
fn discover(registry: &mut TargetRegistry) -> SourceList {
    let mut them = vec![SourceOption {
        id: SYSTEM_ID.into(),
        label: "Toàn bộ âm thanh hệ thống (khuyên dùng)".into(),
    }];
    let mut mic = vec![SourceOption {
        id: DEFAULT_MIC_ID.into(),
        label: "Micro mặc định".into(),
    }];
    registry.targets.clear();

    let query = DiscoveryQuery {
        include_processes: false,
        ..DiscoveryQuery::default()
    };
    if let Ok(catalog) = discover_query(&query) {
        let self_pid = std::process::id();
        let mut apps: Vec<&CaptureTarget> = catalog
            .applications
            .iter()
            .filter(|a| a.pid() != Some(self_pid))
            .collect();
        apps.sort_by_key(|a| a.active_audio() != Some(true));
        for app in apps {
            let name = app
                .name()
                .map(|n| n.to_string())
                .unwrap_or_else(|| "Ứng dụng".into());
            let active = if app.active_audio() == Some(true) {
                " · đang phát tiếng"
            } else {
                ""
            };
            let id = format!("app:{}", app.logical_id());
            them.push(SourceOption {
                id: id.clone(),
                label: format!("Chỉ ứng dụng: {name}{active}"),
            });
            registry.targets.insert(id, app.clone());
        }
        for dev in &catalog.output_devices {
            let name = dev
                .name()
                .map(|n| n.to_string())
                .unwrap_or_else(|| dev.logical_id().to_string());
            let id = format!("out:{}", dev.logical_id());
            them.push(SourceOption {
                id: id.clone(),
                label: format!("Loa/tai nghe: {name}"),
            });
            registry.targets.insert(id, dev.clone());
        }
        for dev in &catalog.input_devices {
            let name = dev
                .name()
                .map(|n| n.to_string())
                .unwrap_or_else(|| dev.logical_id().to_string());
            let id = format!("in:{}", dev.logical_id());
            mic.push(SourceOption {
                id: id.clone(),
                label: name.clone(),
            });
            // An input such as a virtual cable can also carry the other person's voice.
            them.push(SourceOption {
                id: id.clone(),
                label: format!("Thiết bị vào: {name}"),
            });
            registry.targets.insert(id, dev.clone());
        }
    }
    SourceList {
        them,
        mic,
        platform: platform(),
    }
}

fn mono_16k() -> Format {
    Format::new(
        SampleType::I16,
        ByteOrder::Little,
        SAMPLE_RATE,
        1,
        Layout::Known(Arc::from([Channel::Mono])),
    )
    .expect("valid 16 kHz mono format")
}

/// Running capture. Dropping it (or calling `stop`) ends the thread.
struct Capture {
    stop: Arc<AtomicBool>,
}

impl RunningCapture for Capture {
    fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Adapter for the `AudioInput` port, backed by the OS capture APIs.
#[derive(Default)]
pub struct SystemAudio {
    registry: Mutex<TargetRegistry>,
}

impl AudioInput for SystemAudio {
    fn list_sources(&self) -> SourceList {
        discover(&mut self.registry.lock().unwrap())
    }

    fn start(
        &self,
        source_id: &str,
        on_pcm: PcmSink,
        on_error: ErrorCallback,
    ) -> Result<Box<dyn RunningCapture>, String> {
        let target = self
            .registry
            .lock()
            .unwrap()
            .resolve(source_id)
            .ok_or_else(|| "Không tìm thấy nguồn âm thanh. Hãy làm mới danh sách.".to_string())?;
        let capture = start_capture(target, move |pcm| on_pcm(pcm), on_error)?;
        Ok(Box::new(capture))
    }
}

/// Ask the OS for permission (macOS shows its prompt here), then start a
/// capture thread that hands 100 ms PCM chunks to `on_chunk`.
fn start_capture(
    target: CaptureTarget,
    on_chunk: impl Fn(Vec<u8>) + Send + 'static,
    on_end: impl Fn(String) + Send + 'static,
) -> Result<Capture, String> {
    if let Ok(report) = request_permissions(std::slice::from_ref(&target), Duration::from_secs(30))
    {
        if report.has_denial() {
            return Err(match target.kind() {
                TargetKind::DefaultInput | TargetKind::InputDevice => {
                    "Chưa có quyền dùng micro. Hãy cấp quyền trong cài đặt quyền riêng tư của hệ điều hành.".into()
                }
                _ => "Chưa có quyền thu âm thanh hệ thống. Trên macOS: System Settings › Privacy & Security › Screen & System Audio Recording.".into(),
            });
        }
    }

    let req = request(vec![target])
        .with_mixer_config(MixerConfig {
            silence_on_idle: true,
            ..MixerConfig::default()
        })
        .with_output_converter(Some(OutputConverterConfig::new(
            mono_16k(),
            DitherMode::Tpdf,
        )));
    let mut manager =
        CaptureManager::open(req).map_err(|e| format!("Không mở được nguồn âm thanh: {e:?}"))?;

    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("audio-capture".into())
        .spawn(move || {
            let frames = (SAMPLE_RATE / 10) as usize; // 100 ms
            let mut failures = 0u32;
            while !flag.load(Ordering::SeqCst) {
                match manager.read(frames, Duration::from_millis(300)) {
                    Ok(res) => {
                        failures = 0;
                        if res.frames > 0 {
                            let mut buf = Vec::with_capacity(res.frames * 2);
                            for chunk in &res.chunks {
                                buf.extend_from_slice(chunk.bytes());
                            }
                            on_chunk(buf);
                        }
                    }
                    Err(e) => {
                        failures += 1;
                        if failures > 20 {
                            on_end(format!("Nguồn âm thanh ngừng hoạt động ({e:?})."));
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
            manager.stop(Stop::Drain);
            manager.wait_cleanup(Duration::from_secs(2));
        })
        .map_err(|e| e.to_string())?;
    Ok(Capture { stop })
}
