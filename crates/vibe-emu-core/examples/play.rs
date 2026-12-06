// Present a frame from a synthetic ROM and drain the stereo samples.
use vibe_emu_core::{
    Cartridge, GameBoy, Model,
    gameboy::{Button, Buttons, FrameSource, Player, RunStop},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]); // JR to itself.
    let mut gb = GameBoy::with_cartridge(Model::default(), Cartridge::try_from_bytes(rom)?, None)?;
    let audio = gb.enable_audio(48_000);
    gb.set_buttons(Player::One, Buttons::default().with(Button::Start, true));

    let result = gb.run_until_frame(140_448);
    assert_eq!(result.stop, RunStop::Frame);
    let frame = gb.frame(FrameSource::Display);
    assert_eq!(frame.dimensions(), (160, 144));
    let pixels: Vec<u32> = frame.rows().flatten().copied().collect();
    assert_eq!(pixels.len(), 160 * 144);

    // A real player moves the consumer into its audio callback.
    while let Some((_left, _right)) = audio.pop_stereo() {}
    Ok(())
}
