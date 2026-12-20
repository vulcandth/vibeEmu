//! Render into an offscreen wgpu attachment. No window server or desktop
//! capture permissions are needed. Only the application content is exported.
use super::*;

#[test]
fn eframe_includes_the_desktop_graphics_backends() {
    use wgpu::Backends;
    let native = if cfg!(windows) {
        Backends::DX12 | Backends::VULKAN
    } else if cfg!(target_os = "linux") {
        Backends::VULKAN | Backends::GL
    } else if cfg!(target_os = "macos") {
        Backends::METAL
    } else {
        return;
    };
    let enabled = wgpu::Instance::enabled_backend_features();
    assert!(
        enabled.contains(native),
        "required {native:?}, got {enabled:?}"
    );
}

pub(super) struct Gallery {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: egui_wgpu::Renderer,
    dir: PathBuf,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Gallery {
    pub fn new(dir: PathBuf) -> Self {
        std::fs::create_dir_all(&dir).unwrap();
        // The gallery needs no surface. Don't probe EGL alongside Vulkan:
        // WSL's D3D12-backed GL driver may unload while its thread-local
        // cleanup is still registered, crashing the test thread on exit.
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::PRIMARY;
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .expect("requires a graphics adapter (Mesa lavapipe works on Linux)");
        eprintln!("Rendering with {:?}", adapter.get_info().name);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let renderer =
            egui_wgpu::Renderer::new(&device, FORMAT, egui_wgpu::RendererOptions::PREDICTABLE);
        Self {
            device,
            queue,
            renderer,
            dir,
        }
    }

    pub fn capture(&mut self, desktop: &mut Desktop, name: &str) {
        let out = &mut desktop.output;
        let jobs = desktop
            .ctx
            .tessellate(out.shapes.clone(), out.pixels_per_point);
        let [width, height] = [desktop.size.x, desktop.size.y].map(|n| n as u32);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: out.pixels_per_point,
        };
        let device = &self.device;
        let queue = &self.queue;
        let mut target = egui_wgpu::capture::CaptureState::new(
            device,
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            FORMAT,
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        for (id, images) in &out.textures_delta.set {
            for image in images {
                self.renderer.update_texture(device, queue, *id, image);
            }
        }
        let buffers = self
            .renderer
            .update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let surface = target.texture.create_view(&Default::default());
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &surface,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations::default(),
            })],
            ..Default::default()
        });
        self.renderer
            .render(&mut pass.forget_lifetime(), &jobs, &screen);
        let buf = target.copy_textures(device, None, &mut encoder);
        queue.submit(buffers.into_iter().chain([encoder.finish()]));
        let (tx, rx) = mpsc::channel();
        target.read_screen_rgba(
            buf,
            vec![egui::ScreenshotCallback::new(move |image| {
                tx.send(image).unwrap();
            })],
        );
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let image = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        for id in &out.textures_delta.free {
            self.renderer.free_texture(id);
        }
        out.textures_delta.clear();
        let path = self.dir.join(format!("{name}.png"));
        let writer = BufWriter::new(std::fs::File::create(&path).unwrap());
        capture::write_png(writer, width, height, png::ColorType::Rgba, image.as_raw()).unwrap();
        eprintln!("Saved {}", path.display());
        assert!(
            image.pixels().iter().all(|p| p.a() == 255),
            "{name}: transparent regions"
        );
        let frame = desktop.app.picture();
        match name {
            "play" | "play-dmg" | "play-3x" | "play-4x" | "play-5x" | "play-6x" => {
                assert_game_pixels(&image, frame, width as usize / 160, 24);
            }
            "picture-only" => assert_game_pixels(&image, frame, 1, 0),
            _ => {}
        }
    }
}

fn assert_game_pixels(
    image: &egui::ColorImage,
    frame: display::Picture<'_>,
    scale: usize,
    inset: usize,
) {
    let (width, height) = frame.dimensions();
    assert_eq!(
        image.resolution(),
        [width * scale, height * scale + inset * 2]
    );
    for (i, color) in frame.pixels().enumerate() {
        let rgb = [(color >> 16) as u8, (color >> 8) as u8, color as u8];
        for dy in 0..scale {
            for dx in 0..scale {
                let x = i % width * scale + dx;
                let y = i / width * scale + dy + inset;
                assert_eq!(image[(x, y)].to_array()[..3], rgb, "game pixel at {x}, {y}");
            }
        }
    }
}

#[test]
fn play_reuses_textures_until_a_frame_filter_or_crop_changes() {
    let mut s = Desktop::new();
    s.stop(DebuggerPauseReason::Manual);
    let upload = |s: &mut Desktop, size: Option<[usize; 2]>| {
        s.output.textures_delta.clear();
        s.settle();
        let game = s.app.screen.handle().id();
        let writes: Vec<_> = s
            .output
            .textures_delta
            .set
            .get(&game)
            .into_iter()
            .flatten()
            .map(|d| d.image.resolution())
            .collect();
        assert_eq!(writes, size.as_slice());
    };
    upload(&mut s, Some([160, 144]));
    for n in 1..=6 {
        s.size = s.app.chrome().play_size((160, 144), n);
        upload(&mut s, None);
        s.image_rect(|rect| rect.size() == vec2(160.0, 144.0) * n as f32);
    }
    s.app.ui_config.video_filter.effect = DisplayEffect::LcdGrid;
    upload(&mut s, Some([960, 864]));
    upload(&mut s, None);
    s.size = s.app.chrome().play_size((160, 144), 2);
    upload(&mut s, Some([320, 288]));
    s.app.ui_config.video_filter = VideoFilterConfig::default();
    upload(&mut s, Some([160, 144]));
    s.key(egui::Key::P);
    s.replies
        .send(EmuEvent::Frame(vec![0xabcdef; 256 * 224]))
        .unwrap();
    s.app.poll_frames();
    upload(&mut s, Some([256, 224]));
    s.app.ui_config.show_sgb_border = false;
    upload(&mut s, Some([160, 144]));
    assert!(s.app.picture().pixels().all(|p| p == 0xabcdef));
    s.stop(DebuggerPauseReason::Manual);
    upload(&mut s, Some([160, 144]));
    assert!(s.app.picture().pixels().any(|p| p != 0xabcdef));
}

/// Compare identical Cloudrise frames in release test binaries. Time CPU-side
/// frame reception, texture preparation, egui layout and tessellation. This
/// intentionally excludes emulation, GPU execution, display sync and disk I/O.
#[test]
#[ignore = "manual Play rendering benchmark"]
fn play_frame_preparation() {
    let mut screen = Desktop::new();
    let frames = {
        let mut gb = screen.app.gb.lock().unwrap();
        (0..120)
            .map(|_| {
                run_headless_frame(&mut gb).unwrap();
                let mut frame = Vec::new();
                gb.frame(FrameSource::Display).copy_to(&mut frame);
                frame
            })
            .collect::<Vec<_>>()
    };
    for scale in [1, 2, 4, 6] {
        screen.size = screen.app.chrome().play_size((160, 144), scale);
        screen.settle();
        screen.output.textures_delta.clear();
        screen.image_rect(|r| r.size() == vec2(160.0, 144.0) * scale as f32);
        let mut draw = |frame: Option<&[u32]>| {
            if let Some(frame) = frame {
                screen
                    .replies
                    .send(EmuEvent::Frame(frame.to_vec()))
                    .unwrap();
                screen.app.poll_frames();
            }
            screen.app.current_fps = GB_FPS;
            screen.pass(vec![]);
            let output = std::mem::take(&mut screen.output);
            std::hint::black_box(
                screen
                    .ctx
                    .tessellate(output.shapes, output.pixels_per_point),
            );
            let game = screen.app.screen.handle().id();
            output
                .textures_delta
                .set
                .get(&game)
                .into_iter()
                .flatten()
                .map(|patch| patch.image.resolution().into_iter().product::<usize>() * 4)
                .sum::<usize>()
        };
        for frame in frames.iter().take(12) {
            draw(Some(frame));
        }
        for busy in [true, false] {
            let start = Instant::now();
            let bytes: usize = frames.iter().map(|frame| draw(busy.then_some(frame))).sum();
            let elapsed = start.elapsed();
            let mode = if busy { "frame" } else { "repaint" };
            println!(
                "Play {scale}x {mode} {} ns {} bytes",
                elapsed.as_nanos() / frames.len() as u128,
                bytes / frames.len()
            );
        }
    }
}
