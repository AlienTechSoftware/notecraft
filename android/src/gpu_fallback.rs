//! Android graphics backend policy and startup marker for the ArtCraft shell.
//!
//! The ArtCraft Android builder builds every community app, NoteCraft included, on OpenGL ES:
//! unlike Vulkan, GLES does not fail on the older Adreno/PowerVR/Mali driver combinations that
//! shipped broken Vulkan swapchains. It still uses wgpu's portable limits so the same egui
//! renderer runs unchanged.
//!
//! A startup marker guards against a half-initialised GPU stack: it is written before
//! `eframe::run_native` and cleared by [`mark_ok`] once the first frame has rendered. If
//! `run_native` returns an error, [`StartupGuard::record_error`] leaves the diagnostic log and
//! removes the marker; the host's crash log keeps the error.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui_wgpu::WgpuSetupCreateNew;

static STARTUP_MARKER: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Tracks a start so an unsuccessful `eframe::run_native` does not leave a stale marker.
pub struct StartupGuard {
    marker: PathBuf,
}

impl StartupGuard {
    /// Removes the marker after `run_native` returned an error (the error itself is logged by
    /// the shell).
    pub fn record_error(&self) {
        let _ = fs::remove_file(&self.marker);
        if let Ok(mut guard) = STARTUP_MARKER.lock()
            && guard.as_deref() == Some(self.marker.as_path())
        {
            *guard = None;
        }
    }
}

/// Marks the first rendered frame: the graphics stack is known to work and the next launch does
/// not need to treat the last one as failed.
pub fn mark_ok() {
    if let Ok(mut guard) = STARTUP_MARKER.lock()
        && let Some(marker) = guard.take()
    {
        let _ = fs::remove_file(marker);
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Configures wgpu for Android with the builder's stable OpenGL ES backend and bounded texture
/// limits. `state_dir` receives the startup marker and a fallback diagnostic file.
pub fn configure_wgpu(options: &mut eframe::NativeOptions, state_dir: &Path) -> StartupGuard {
    let _ = fs::create_dir_all(state_dir);
    let marker = state_dir.join("gpu-startup.lock");
    let backend_file = state_dir.join("gpu-backend.txt");
    let _ = fs::write(&marker, b"starting\n");
    let _ = fs::write(&backend_file, format!("gl:{}\n", now_secs()));
    log::info!("Android graphics backend: OpenGL ES (GL)");

    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = eframe::wgpu::Backends::GL;
    setup.instance_descriptor.flags = eframe::wgpu::InstanceFlags::empty();
    setup.power_preference = eframe::wgpu::PowerPreference::HighPerformance;
    setup.device_descriptor = Arc::new(|adapter: &eframe::wgpu::Adapter| {
        let supported = adapter.limits();
        let base = if adapter.get_info().backend == eframe::wgpu::Backend::Gl {
            eframe::wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            eframe::wgpu::Limits::default()
        };
        let base = base.or_worse_values_from(&supported);
        eframe::wgpu::DeviceDescriptor {
            label: Some("wgpu device"),
            required_limits: eframe::wgpu::Limits {
                max_texture_dimension_2d: supported.max_texture_dimension_2d.min(8192),
                max_buffer_size: supported.max_buffer_size,
                ..base
            },
            ..Default::default()
        }
    });

    options.wgpu_options = eframe::WgpuConfiguration { wgpu_setup: setup.into(), ..Default::default() };
    options.wgpu_options.surface.desired_maximum_frame_latency = Some(2);

    if let Ok(mut guard) = STARTUP_MARKER.lock() {
        *guard = Some(marker.clone());
    }
    StartupGuard { marker }
}
