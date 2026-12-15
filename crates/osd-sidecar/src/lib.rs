use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use osd_core::{DownloadProgress, HardwareProfile, ModelEntry};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use tokio::io::AsyncWriteExt;

/// Base data directory for OpenSkyDive models, binaries, and DB.
pub fn app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("OpenSkyDive")
}

pub fn models_dir() -> PathBuf {
    app_data_dir().join("models")
}

pub fn bin_dir() -> PathBuf {
    app_data_dir().join("bin")
}

pub fn llama_server_path() -> PathBuf {
    #[cfg(windows)]
    {
        bin_dir().join("llama-server.exe")
    }
    #[cfg(not(windows))]
    {
        bin_dir().join("llama-server")
    }
}

/// Probe CPU, RAM, and GPU/VRAM quickly (<50ms) so First-Run recommends the right local preset.
pub fn probe_hardware() -> HardwareProfile {
    let sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::everything())
            .with_cpu(CpuRefreshKind::everything()),
    );
    let total_ram_gb = sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
    let cpu_cores = sys.cpus().len().max(1);
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "Unknown CPU".into());

    let (gpu_name, gpu_vram_gb) = detect_gpu();

    let recommended_preset = if gpu_vram_gb >= 28.0 && total_ram_gb >= 44.0 {
        "heavy"
    } else if gpu_vram_gb >= 12.0 && total_ram_gb >= 22.0 {
        "balanced"
    } else if gpu_vram_gb >= 6.0 && total_ram_gb >= 12.0 {
        "featherweight"
    } else {
        "compact"
    }
    .to_string();

    HardwareProfile {
        os: std::env::consts::OS.to_string(),
        cpu_brand,
        cpu_cores,
        total_ram_gb: (total_ram_gb * 10.0).round() / 10.0,
        gpu_name,
        gpu_vram_gb: (gpu_vram_gb * 10.0).round() / 10.0,
        recommended_preset,
    }
}

#[cfg(windows)]
fn detect_gpu() -> (String, f64) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    // Prefer nvidia-smi for accurate VRAM > 4GB (WMI AdapterRAM caps at 4GB uint32)
    if let Ok(out) = Command::new("nvidia-smi")
        .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = s.lines().next() {
                let parts: Vec<&str> = line.split(',').collect();
                if parts.len() >= 2 {
                    let name = parts[0].trim().to_string();
                    let mb: f64 = parts[1].trim().parse().unwrap_or(0.0);
                    if mb > 0.0 {
                        return (name, mb / 1024.0);
                    }
                }
            }
        }
    }

    // Fallback to PowerShell Win32_VideoController (hidden window)
    if let Ok(out) = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_VideoController | Sort-Object AdapterRAM -Descending | Select-Object -First 1 Name,AdapterRAM | ConvertTo-Json",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                let name = val
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Integrated GPU")
                    .to_string();
                let bytes = val.get("AdapterRAM").and_then(|v| v.as_u64()).unwrap_or(0);
                return (name, bytes as f64 / (1024.0 * 1024.0 * 1024.0));
            }
        }
    }
    ("Unknown GPU".into(), 0.0)
}

#[cfg(not(windows))]
fn detect_gpu() -> (String, f64) {
    ("System GPU".into(), 8.0)
}

/// Check if a model's GGUF file is already downloaded on disk.
pub fn model_local_path(model: &ModelEntry) -> Option<PathBuf> {
    let gguf = model.gguf_file.as_deref().filter(|s| !s.is_empty())?;
    let p = models_dir().join(&model.id).join(gguf);
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

pub fn model_mmproj_path(model: &ModelEntry) -> Option<PathBuf> {
    let mm = model.mmproj_file.as_deref().filter(|s| !s.is_empty())?;
    let p = models_dir().join(&model.id).join(mm);
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

/// Download a file with streaming progress callback.
pub async fn download_file_with_progress<F>(
    task_id: &str,
    label: &str,
    url: &str,
    dest: &Path,
    on_progress: F,
) -> Result<PathBuf>
where
    F: Fn(DownloadProgress) + Send + Sync,
{
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp = dest.with_extension("part");
    let client = reqwest::Client::builder()
        .user_agent("OpenSkyDive/0.1")
        .build()?;

    let resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        return Err(anyhow!("Download failed ({}) for {}", resp.status(), url));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let data = chunk?;
        file.write_all(&data).await?;
        downloaded += data.len() as u64;
        if downloaded - last_emit >= 512 * 1024 || downloaded == total {
            last_emit = downloaded;
            let pct = if total > 0 {
                (downloaded as f32 / total as f32 * 100.0).min(100.0)
            } else {
                0.0
            };
            on_progress(DownloadProgress {
                task_id: task_id.into(),
                label: label.into(),
                downloaded_bytes: downloaded,
                total_bytes: total,
                percent: pct,
                status: "downloading".into(),
                error: None,
            });
        }
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&tmp, dest).await?;

    on_progress(DownloadProgress {
        task_id: task_id.into(),
        label: label.into(),
        downloaded_bytes: downloaded,
        total_bytes: total.max(downloaded),
        percent: 100.0,
        status: "done".into(),
        error: None,
    });
    Ok(dest.to_path_buf())
}

/// Download a model's GGUF (and optional mmproj vision projector) from Hugging Face on first run.
pub async fn download_model_weights<F>(model: &ModelEntry, on_progress: F) -> Result<PathBuf>
where
    F: Fn(DownloadProgress) + Send + Sync + Clone,
{
    let repo = model
        .hf_repo
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Model {} has no Hugging Face repo configured", model.id))?;
    let gguf = model
        .gguf_file
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Model {} has no GGUF filename configured", model.id))?;

    let dir = models_dir().join(&model.id);
    let gguf_url = format!("https://huggingface.co/{}/resolve/main/{}", repo, gguf);
    let gguf_dest = dir.join(gguf);
    if !gguf_dest.exists() {
        download_file_with_progress(
            &model.id,
            &format!("{} ({})", model.name, gguf),
            &gguf_url,
            &gguf_dest,
            on_progress.clone(),
        )
        .await?;
    }

    if let Some(mm) = model.mmproj_file.as_deref().filter(|s| !s.is_empty()) {
        let mm_dest = dir.join(mm);
        if !mm_dest.exists() {
            let mm_url = format!("https://huggingface.co/{}/resolve/main/{}", repo, mm);
            download_file_with_progress(
                &format!("{}-mmproj", model.id),
                &format!("{} vision projector", model.name),
                &mm_url,
                &mm_dest,
                on_progress,
            )
            .await?;
        }
    }

    Ok(gguf_dest)
}

/// Download the latest prebuilt llama.cpp Windows Vulkan/CPU `llama-server` binary on first run.
pub async fn ensure_llama_server<F>(on_progress: F) -> Result<PathBuf>
where
    F: Fn(DownloadProgress) + Send + Sync,
{
    let target = llama_server_path();
    if target.exists() {
        return Ok(target);
    }

    let client = reqwest::Client::builder()
        .user_agent("OpenSkyDive/0.1")
        .build()?;
    let rel: serde_json::Value = client
        .get("https://api.github.com/repos/ggml-org/llama.cpp/releases/latest")
        .send()
        .await?
        .json()
        .await?;

    let assets = rel
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("No release assets found for llama.cpp"))?;

    // Prefer Vulkan on Windows (works on GTX 1050, AMD, Intel without CUDA toolkit install!)
    let chosen = assets
        .iter()
        .find(|a| {
            let n = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            n.contains("win-vulkan-x64") && n.ends_with(".zip")
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let n = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                n.contains("win-avx2-x64") && n.ends_with(".zip")
            })
        })
        .ok_or_else(|| anyhow!("Could not find Windows llama.cpp release archive"))?;

    let url = chosen
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Missing download url"))?;
    let zip_path = bin_dir().join("llama-cpp.zip");

    download_file_with_progress(
        "llama-server",
        "llama.cpp local inference engine (Vulkan)",
        url,
        &zip_path,
        &on_progress,
    )
    .await?;

    on_progress(DownloadProgress {
        task_id: "llama-server".into(),
        label: "Extracting llama-server...".into(),
        downloaded_bytes: 0,
        total_bytes: 0,
        percent: 98.0,
        status: "extracting".into(),
        error: None,
    });

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    zip_path.display(),
                    bin_dir().display()
                ),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()?;
        if !status.success() {
            return Err(anyhow!("Failed to extract llama.cpp zip"));
        }
    }
    let _ = tokio::fs::remove_file(&zip_path).await;

    on_progress(DownloadProgress {
        task_id: "llama-server".into(),
        label: "llama-server ready".into(),
        downloaded_bytes: 1,
        total_bytes: 1,
        percent: 100.0,
        status: "done".into(),
        error: None,
    });

    Ok(target)
}

/// Managed local `llama-server` child process.
#[derive(Clone, Default)]
pub struct SidecarManager {
    child: Arc<Mutex<Option<Child>>>,
    loaded_model: Arc<Mutex<Option<String>>>,
}

impl SidecarManager {
    pub fn start(&self, model: &ModelEntry, port: u16) -> Result<()> {
        self.stop();
        let bin = llama_server_path();
        if !bin.exists() {
            return Err(anyhow!(
                "llama-server is not downloaded yet. Click 'Download Engine' in Models."
            ));
        }
        let gguf = model_local_path(model)
            .ok_or_else(|| anyhow!("Model '{}' is not downloaded yet.", model.name))?;

        let mut cmd = Command::new(bin);
        cmd.args([
            "-m",
            &gguf.to_string_lossy(),
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--ctx-size",
            "8192",
            "-ngl",
            "99",
        ]);
        if let Some(mm) = model_mmproj_path(model) {
            cmd.args(["--mmproj", &mm.to_string_lossy()]);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.stdout(Stdio::null()).stderr(Stdio::null());

        let child = cmd.spawn()?;
        *self.child.lock().unwrap() = Some(child);
        *self.loaded_model.lock().unwrap() = Some(model.id.clone());
        Ok(())
    }

    pub fn stop(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        *self.loaded_model.lock().unwrap() = None;
    }

    pub fn is_running(&self) -> bool {
        let mut guard = self.child.lock().unwrap();
        if let Some(child) = guard.as_mut() {
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    }

    pub fn loaded_model(&self) -> Option<String> {
        self.loaded_model.lock().unwrap().clone()
    }
}
