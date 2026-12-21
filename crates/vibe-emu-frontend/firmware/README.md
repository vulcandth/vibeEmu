# vibeEmu startup ROMs

The desktop and Android players embed these original RGBDS programs. They
draw the vibeEmu sunset, prepare the selected machine and transfer control
through `$00fe` to the cartridge at `$0100`. No external image is needed.
See [System & Boot](../../../docs/DESKTOP.md#hardware-and-boot-roms) to
select another file or skip the animation.

| Hardware | Source | Embedded images |
| --- | --- | --- |
| Game Boy and Game Boy Pocket | [mono.asm](mono.asm) | DMG0, DMG (A–C), MGB |
| Super Game Boy | [sgb.asm](sgb.asm) | SGB, SGB2 |
| Game Boy Color and Advance in GB mode | [color.asm](color.asm) | CGB0, CGB (A–E), AGB0, AGB |

The 256-byte monochrome programs share a pixel expander. The handhelds
play a short three-note melody. The adapters show a
smaller mark and send six header packets to the host. Color hardware
uses 2,304-byte images with the cartridge header window left open.
Both Advance revisions currently take the same startup path.

## Choosing colors

When starting a monochrome game on color hardware, hold a direction
during the sunset. Combine it with A or B for two more choices per
direction. Four squares under the name preview the background palette.
Release the controls before the game starts. With no selection, the game
header determines the colors.

![Color startup with the sunset and vibeEmu lettering](../../../docs/screenshots/startup.png)
![Monochrome cartridge startup with a Right and A palette preview](../../../docs/screenshots/startup-palette.png)

## Rebuild and check

Normal builds use the checked-in images in [prebuilt/](prebuilt/).
From the repository root, with RGBDS 1.0 and Python 3.10 or later installed,
run the following commands after editing the assembly.

```sh
python scripts/check_boot_roms.py --write
python scripts/check_boot_roms.py
cargo run --release -p vibe-emu-frontend --example check_firmware
```

The script exports the color tables from the core into a temporary directory,
assembles all nine images and checks their size, header window and unmap
instruction. Without `--write` it compares the results byte-for-byte with
the embedded images. Do not run `rgbfix` on a boot ROM.

The standalone example uses only [Cloudrise](../../../examples/cloudrise/).
It checks the visible mark, register state, video memory and raster position
at entry, all twelve palette choices, steering and the initial SGB border. The hardware accuracy suite
keeps its own startup rules and verified firmware. Nothing in this directory
changes the defaults of `vibe-emu-core`.

## Compatibility

These are replacement programs. They leave the cartridge logo data in
video memory for games that read it, but do not display it or reject a
modified logo or checksum. The SGB sender takes the same time for zero
and one bits. The adapter's final divider and position within line 153
can differ from the original by a few machine cycles. Animation length,
audio waveform, unused stack bytes and mid-boot execution also differ.
Use a matching personal dump for software that depends on the original
startup sequence. Save states require the same boot image used to make them.

The implementation follows the hardware behavior documented in
[Pan Docs](https://gbdev.io/pandocs/Power_Up_Sequence.html), the
[boot ROM disassemblies](https://codeberg.org/ISSOtm/gb-bootroms)
and [SameBoy's replacement firmware](https://github.com/LIJI32/SameBoy/tree/v1.0.2/BootROMs).
The artwork, music and code are original. The title lookup keys and
RGB555 data come from [cgb_boot.rs](../../vibe-emu-core/src/cgb_boot.rs),
adapted from SameBoy 1.0.2, © 2015–2025 Lior Halphon, under the
[Expat license](../../../THIRD_PARTY_LICENSES.md#sameboy).
