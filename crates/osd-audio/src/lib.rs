use cpal::traits::{DeviceTrait, HostTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// Zero-retention audio monitor: computes live microphone RMS & VAD speech-onset
/// purely in RAM (never writes PCM to disk).
#[derive(Clone)]
pub struct AudioVadMonitor {
    speech_active: Arc<AtomicBool>,
    rms_milli: Arc<AtomicU32>,
    running: Arc<AtomicBool>,
}

impl AudioVadMonitor {
    pub fn new() -> Self {
        Self {
            speech_active: Arc::new(AtomicBool::new(false)),
            rms_milli: Arc::new(AtomicU32::new(0)),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_speech_active(&self) -> bool {
        self.speech_active.load(Ordering::Acquire)
    }

    pub fn rms_level(&self) -> f32 {
        self.rms_milli.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn list_input_devices() -> Vec<String> {
        let host = cpal::default_host();
        host.input_devices()
            .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default()
    }

    /// Spawn a background capture stream that tracks RMS & fires `on_speech_onset`
    /// for sub-30ms barge-in detection.
    pub fn start_barge_in_watch<F>(&self, threshold: f32, on_speech_onset: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let speech_active = self.speech_active.clone();
        let rms_milli = self.rms_milli.clone();
        let running = self.running.clone();
        let cb = Arc::new(on_speech_onset);

        std::thread::Builder::new()
            .name("osd-audio-vad".into())
            .spawn(move || {
                let host = cpal::default_host();
                let Some(device) = host.default_input_device() else {
                    running.store(false, Ordering::SeqCst);
                    return;
                };
                let Ok(config) = device.default_input_config() else {
                    running.store(false, Ordering::SeqCst);
                    return;
                };
                let sa = speech_active.clone();
                let rm = rms_milli.clone();
                let cb_inner = cb.clone();
                let stream = device.build_input_stream(
                    &config.into(),
                    move |data: &[f32], _| {
                        if data.is_empty() {
                            return;
                        }
                        let sum_sq: f32 = data.iter().map(|s| s * s).sum();
                        let rms = (sum_sq / data.len() as f32).sqrt();
                        rm.store((rms * 1000.0).min(1000.0) as u32, Ordering::Relaxed);
                        let was_active = sa.load(Ordering::Relaxed);
                        let now_active = rms >= threshold;
                        sa.store(now_active, Ordering::Release);
                        if now_active && !was_active {
                            cb_inner();
                        }
                    },
                    |_err| {},
                    None,
                );
                if let Ok(stream) = stream {
                    let _ = cpal::traits::StreamTrait::play(&stream);
                    while running.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                    }
                }
                running.store(false, Ordering::SeqCst);
            })
            .ok();
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        self.speech_active.store(false, Ordering::SeqCst);
    }
}

impl Default for AudioVadMonitor {
    fn default() -> Self {
        Self::new()
    }
}
