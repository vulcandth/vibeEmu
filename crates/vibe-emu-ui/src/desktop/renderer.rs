//! Native renderer selection and presentation shared by Play and all
//! secondary windows. The emulation clock is independent of presentation.
use eframe::{NativeOptions, SurfaceConfig, egui_wgpu, wgpu};
use std::sync::{Arc, OnceLock};
use wgpu::PresentMode;

/// A FIFO can stall the UI thread on each successive window. Mailbox
/// replaces an unpresented frame while keeping the swap synchronized.
/// Unlike AutoVsync, it must be advertised by the actual surface.
fn presentation(modes: &[PresentMode]) -> SurfaceConfig {
    let mut config = SurfaceConfig::HIGH_THROUGHPUT;
    if modes.contains(&PresentMode::Mailbox) {
        config.present_mode = PresentMode::Mailbox;
    }
    config
}

/// The adapter selector sees the native surface during eframe startup.
/// Pass the choice to the first app frame, once that surface exists.
pub(crate) fn configure(options: &mut NativeOptions) -> Arc<OnceLock<SurfaceConfig>> {
    let mut wgpu_setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();

    // Lavapipe (software Vulkan on Linux VMs) doesn't fully implement
    // VK_EXT_debug_utils, which wgpu requests when the DEBUG flag is set.
    wgpu_setup
        .instance_descriptor
        .flags
        .remove(wgpu::InstanceFlags::DEBUG);

    let config = Arc::new(OnceLock::new());
    let selected_config = Arc::clone(&config);
    // Mesa < 22.0 lavapipe returns empty surface formats on Wayland, causing a
    // black screen. Prefer the GL (llvmpipe) adapter when the only Vulkan
    // adapter is a software/CPU device, since llvmpipe handles surfaces
    // correctly via EGL even on old Mesa. Real GPUs still get Vulkan.
    wgpu_setup.native_adapter_selector = Some(Arc::new(
        move |adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
            let mut ranked: Vec<_> = adapters.iter().collect();

            ranked.sort_by_key(|a| {
                let info = a.get_info();
                let is_software = info.device_type == wgpu::DeviceType::Cpu;

                let has_surface_formats = surface
                    .map(|s| !s.get_capabilities(a).formats.is_empty())
                    .unwrap_or(true);

                // (primary key, secondary key) — lower is better
                let backend_rank = match (info.backend, is_software) {
                    (wgpu::Backend::Vulkan, false) => 0,
                    (wgpu::Backend::Metal, _) => 0,
                    (wgpu::Backend::Dx12, false) => 0,
                    (wgpu::Backend::Gl, _) => 1,
                    (wgpu::Backend::Vulkan, true) => 2,
                    (wgpu::Backend::Dx12, true) => 2,
                    _ => 3,
                };

                // Adapters without surface formats are unusable for presentation
                let format_penalty: u8 = if has_surface_formats { 0 } else { 10 };
                backend_rank + format_penalty
            });

            for a in &ranked {
                let info = a.get_info();
                log::debug!(
                    "wgpu adapter candidate: {:?} backend={:?} type={:?}",
                    info.name,
                    info.backend,
                    info.device_type
                );
            }

            let selected = ranked
                .first()
                .map(|a| (*a).clone())
                .ok_or_else(|| "No suitable wgpu adapter found".to_owned());

            if let Ok(ref adapter) = selected {
                let info = adapter.get_info();
                if let Some(surface) = surface {
                    let modes = surface.get_capabilities(adapter).present_modes;
                    let chosen = presentation(&modes);
                    log::info!("Window presentation: {:?}", chosen.present_mode);
                    let _ = selected_config.set(chosen);
                }
                log::info!(
                    "Selected wgpu adapter: {:?} ({:?})",
                    info.name,
                    info.backend
                );
            }

            selected
        },
    ));

    options.renderer = renderer(&wgpu_setup);
    options.wgpu_options = egui_wgpu::WgpuConfiguration {
        wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(wgpu_setup),
        ..Default::default()
    };
    config
}

fn renderer(wgpu_setup: &egui_wgpu::WgpuSetupCreateNew) -> eframe::Renderer {
    // Probe whether wgpu would land on a GL-backend software/virtual GPU.
    // In that scenario (e.g. VMware SVGA3D, llvmpipe) the wgpu GL present
    // path (offscreen renderbuffer + glBlitFramebuffer) often produces a
    // black screen on old Mesa. The glow renderer drives OpenGL directly
    // through glutin and works reliably in these environments.
    let probe_instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu_setup.instance_descriptor.backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapters = pollster::block_on(
        probe_instance.enumerate_adapters(wgpu_setup.instance_descriptor.backends),
    );

    let best_is_gl_software = adapters
        .iter()
        .min_by_key(|a| {
            let info = a.get_info();
            match (info.backend, info.device_type) {
                (
                    wgpu::Backend::Vulkan,
                    wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu,
                ) => 0,
                (wgpu::Backend::Metal, _) | (wgpu::Backend::Dx12, _) => 0,
                _ => 1,
            }
        })
        .map(|a| {
            let info = a.get_info();
            let is_gl = info.backend == wgpu::Backend::Gl;
            let is_software = matches!(
                info.device_type,
                wgpu::DeviceType::Cpu | wgpu::DeviceType::Other
            );
            is_gl || is_software
        })
        .unwrap_or(true);

    if best_is_gl_software {
        log::info!("Best wgpu adapter is GL/software — using glow renderer for reliability");
        eframe::Renderer::Glow
    } else {
        eframe::Renderer::Wgpu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailbox_requires_explicit_support_and_never_selects_immediate() {
        use PresentMode::{Fifo, FifoRelaxed, Immediate, Mailbox};
        for modes in [&[][..], &[Fifo], &[FifoRelaxed, Immediate, Fifo]] {
            assert_eq!(presentation(modes), SurfaceConfig::HIGH_THROUGHPUT);
        }
        for modes in [[Immediate, Mailbox, Fifo], [Fifo, Immediate, Mailbox]] {
            let config = presentation(&modes);
            assert_eq!(config.present_mode, Mailbox);
            assert_eq!(config.desired_maximum_frame_latency, Some(2));
        }
    }
}
