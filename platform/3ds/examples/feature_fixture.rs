//! Self-authored model/boot/SGB fixture and independent host display reference.
use std::{env, fs, path::Path};
use vibe_emu_3ds::{
    display_filter::Renderer, preferences::Settings, protocol::sha256, system::SystemSettings,
    video,
};
use vibe_emu_core::cartridge::Cartridge;
#[path = "../../../crates/vibe-emu-core/tests/common/sgb_rom.rs"]
mod sgb_rom;

fn main() {
    let args: Vec<_> = env::args().collect();
    match args[1].as_str() {
        "sgb" => {
            let mut rom = sgb_rom::initial_border_rom();
            rom[0x134..0x141].copy_from_slice(b"VIBE TEST SGB");
            fs::write(&args[2], rom).unwrap();
        }
        "boot" => {
            let mut rom = vec![0; 32768];
            rom[0x100..0x103].copy_from_slice(&[0xc3, 0x50, 1]);
            rom[0x134..0x142].copy_from_slice(b"VIBE TEST BOOT");
            rom[0x143] = 0x80;
            let mut code = vec![0xf3, 0xea, 0, 0xc0];
            for (i, opcode) in [0x78, 0x79, 0x7a, 0x7b, 0x7c, 0x7d].into_iter().enumerate() {
                code.extend([opcode, 0xea, i as u8 + 1, 0xc0]);
            }
            code.extend([0x3e, 0x42, 0xea, 0x20, 0xc0, 0x18, 0xfe]);
            rom[0x150..0x150 + code.len()].copy_from_slice(&code);
            fs::write(&args[2], rom).unwrap();
        }
        "reference" => {
            let rom = fs::read(&args[2]).unwrap();
            let settings: SystemSettings = serde_json::from_str(&args[3]).unwrap();
            let mut gb = settings
                .create_machine(Cartridge::from_bytes(rom), Path::new(&args[4]))
                .unwrap();
            while gb.cpu.cycles < 70_224 * 120 {
                gb.cpu.run_for_dots(&mut gb.mmu, 4096);
                gb.mmu.ppu.clear_frame_flag();
            }
            let pixels = gb.mmu.ppu.display_framebuffer();
            let rgb: Vec<u8> = pixels
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                .collect();
            println!(
                "{}",
                serde_json::json!({"model":format!("{:?}",gb.model),"clock_hz":gb.model.clock_hz(),"probe":&gb.mmu.wram[0][..33],"rgb_sha256":sha256(&rgb),"frame_width":gb.mmu.ppu.display_dimensions().0,"boot_mapped":gb.mmu.boot_mapped})
            );
        }
        "render" => {
            let image = fs::read(&args[2]).unwrap();
            let decoder = png::Decoder::new(std::io::Cursor::new(image));
            let mut reader = decoder.read_info().unwrap();
            let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut bytes).unwrap();
            assert_eq!(info.color_type, png::ColorType::Rgb);
            let pixels: Vec<u32> = bytes[..info.buffer_size()]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
                .collect();
            let settings: Settings = serde_json::from_str(&args[3]).unwrap();
            let crop: Vec<u32>;
            let pixels = if !settings.sgb_border && pixels.len() == 256 * 224 {
                crop = (0..144)
                    .flat_map(|y| {
                        pixels[(y + 40) * 256 + 48..(y + 40) * 256 + 208]
                            .iter()
                            .copied()
                    })
                    .collect();
                &crop
            } else {
                &pixels
            };
            let mut surface = vec![0; video::TOP_BYTES];
            Renderer::default().draw(pixels, &mut surface, settings.scale, settings.filter);
            println!("{}", sha256(&surface));
        }
        _ => panic!("sgb/boot OUT | reference ROM SYSTEM_JSON BOOT_DIR | render PNG SETTINGS_JSON"),
    }
}
