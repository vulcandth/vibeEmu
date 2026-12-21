# Downloaded ROM coverage

Most suites under `tests/roms/` use ROMs from the pinned c-sp v7.0 bundle.
Run a developer's static and discovered cases together with a suite filter,
for example `cargo test -p vibe-emu-core blargg::`. Add `-- --ignored` to
rerun its documented exceptions. The Comments column in `TEST_STATUS.md`
records the reason for each exception.

## Game Boy Printer

`cargo test -p vibe-emu-core --test roms mmuszkow` downloads the MIT-licensed
[gbprinter ROM](https://github.com/mmuszkow/gbprinter/tree/8309ce701628d679bdaf53734171c8cb942a53c7)
and verifies its digest. It types `PAT`, presses Start, checks all 17,920
printed dots against the chart, checks the paper feed and density, then
waits for the cartridge to acknowledge success. The upstream project
[confirmed a successful print on hardware](https://github.com/mmuszkow/gbprinter/issues/1).

Separate protocol tests cover the status sequences in the Game Boy Camera
and Pokémon Crystal [printer recordings](https://github.com/mofosyne/GameboyPrinterSniffer/tree/master/RealCapture).
The tests use synthetic image bytes. The motor speed and paper feed time
are estimates. Short last strips end in white instead of stale printer RAM.

## Added cases

The bundled cases select hardware by suite. Color hardware runs monochrome cartridges in compatibility mode.

| ROMs | Check |
| --- | --- |
| Scribbl lycscx, lycscy, palettely, scxly | Complete frame against bundled PNG after 30 frames' worth of dots, on both models |
| Scribbl statcount-auto | Bundled PNG after 300 frames' worth of dots, covering all 255 NOP counts |
| Scribbl statcount | Script Start, then require the ROM's `OK` result for its default one-NOP probe, on both models |
| Scribbl WinPos | Script the D-pad to the register values in the upstream recording and compare the complete frame |
| Scribbl Fairylake | Compare two completed frames at the cloud and ripple phases in the upstream recording |
| Turtle window_y_trigger and window_y_trigger_wx_offscreen | Bundled PNG after 40 frames' worth of dots, on both models |
| MBC3 Bank Tester | Bundled PNG after 60 frames' worth of dots, on both models |
| RTC3test | Script A, Down/A, or Down/Down/A; check each of the three bundled result screens on both models |
| Blargg CPU instructions, memory timing, memory timing v2 aggregates | Final bundled PNG on both models |
| Blargg DMG/CGB sound aggregates | Final bundled PNG on the corresponding model |
| Blargg OAM aggregate | Final bundled PNG on DMG |
| Blargg memory timing v2 singles | Documented RAM signature/result or serial verdict on both models |
| Blargg OAM 7-timing_effect single | Documented RAM signature/result on DMG |
| Bundled Bully | Real boot ROM, then the serial `All tests OK!` verdict on both models |

The bundled Bully how-to reports a `Bad Echo RAM Reads` failure on real DMG-C;
this older ROM currently reports success here on both models. Its DMG result
should therefore not be treated as proof of hardware-accurate echo-RAM behavior.
The existing BullyGB v1.2 checks remain in place.

All waits use bounded emulated time, including frame completion and scripted
input. RTC tests advance the emulated clock, with no wall-clock sleeps. Aggregate
Blargg ROMs require their final screen; an individual subtest's passing RAM status
must not end the aggregate early. No reference images are generated from vibeEmu.

Three reference exports need explicit color normalization, confined to those
files and colors: Scribbl `scxly-cgb.png` uses green black/white shades
(`#0F380F`/`#98C00F`), MBC3's CGB PNG uses `#7BFF4A` for the documented
`#7BFF31` shade, and the OAM aggregate PNG has `#FEFEFE`/`#FDFDFD` white pixels
on its last row. Pixel locations must still match exactly; no general image
tolerance or ignored region is used.

Turtle's window trigger tests check the supplied screenshots on both models.
WinPos starts at WX/WY = $07/$00. The harness presses Right nine times and
Down sixteen times and compares the result with frame zero of the author's
recording, using the model's palette.

Fairylake checks two completed frames selected by the cloud and ripple counters
in the ROM. The reference PNGs were captured in SameBoy v1.0.2 with the DMG-B
and CGB-D models, the grayscale DMG palette and CGB color correction disabled.
The CGB images reproduce frames zero and three of the author's recording when
mapped to its four display shades. The DMG reference preserves the left-edge
window behavior of the monochrome hardware.

The Mealybug HDMA and MBC3 RTC ROMs publish their verdict in the CPU registers
at the final breakpoint. The harness checks the six-byte Fibonacci signature.
For Mealybug's `win_without_bg`, the harness allows OAM DMA and the following
frame to finish drawing the sprite text, then compares all pixels with a DMG-B
capture from SameBoy v1.0.2. The notice alongside the image credits Eldred
Habert for the ROM and Matt Currie for the shared font-loading utilities.

Gambatte's hexadecimal screen checks read the reference font from the downloaded
`div/start_inc_1_dmg08_outAB.gb`. Its printer copies 16 tiles from ROM address
`$7A00` to VRAM. The harness reads those tiles from the ROM file independently
of the emulator's VRAM and framebuffer.

The 24 Blargg sound singles compare a SHA-256 digest of the complete frame.
Their reference digests come from the earlier DMG and CGB screenshots, using
the same pixel palettes. The test ROMs and their font are loaded externally.

The DMG palette references record two physical write-dot behaviors. In AGE's
photographed `m3-bg-bgp` test, writes twelve dots apart produce a thirteen-pixel
black stripe. The DMG-08 Gambatte captures change to the written palette on
the write dot. The Gambatte harness selects that sampling behavior for its DMG
unit across the suite. The core defaults to the mixed-bit behavior seen by AGE.
The reference pixels are compared exactly in both suites.
[AGE measurement and photo](https://github.com/c-sp/age-test-roms/tree/1f5bc10e2cb60b86c19f8d0287ff78f410c4f639/src/m3-bg-bgp)
and [CasualPokePlayer's description of between-unit variation](https://tasvideos.org/9604S).

### Remaining exceptions

* Blargg's standalone `7-timing_effect` prints the changed OAM table after
  each corruption. Its shell appends every character to a buffer starting at
  `$A004`. The write pointer crosses `$BFFF` and overwrites the program running
  in WRAM before it reaches its final CRC check. This also occurs on SameBoy
  v1.0.2 with a DMG boot ROM. The aggregate runs the timing test through its
  embedded CRC check (`$7D792E7C`) and passes its final screenshot.
  [Timing loop and expected CRC](https://github.com/retrio/gb-test-roms/blob/c240dd7d700e5c0b00a7bbba52b53e4ee67b5f15/oam_bug/source/7-timing_effect.s),
  [WRAM entry point](https://github.com/retrio/gb-test-roms/blob/c240dd7d700e5c0b00a7bbba52b53e4ee67b5f15/oam_bug/source/common/shell.s#L29-L63),
  [text output routine](https://github.com/retrio/gb-test-roms/blob/c240dd7d700e5c0b00a7bbba52b53e4ee67b5f15/oam_bug/source/common/shell.s#L193-L225).

Sources inspected alongside each bundled `game-boy-test-roms-howto.md`:

* [Scribbl source and per-ROM README files](https://github.com/Hacktix/scribbltests/tree/96dd2f14bc8cce1fd5df25427056e059a175e9f7)
* [Turtle window trigger source](https://github.com/Powerlated/TurtleTests/blob/b341ff54ec1e6a501d37dd309c556b6968a07eec/src/window_y_trigger/window_y_trigger.asm)
* [RTC3test menu and tests](https://github.com/aaaaaa123456789/rtc3test/tree/80ae792bf1b3c3387929b912e6df001af3511e24/src)
* [Blargg OAM source and result protocol](https://github.com/retrio/gb-test-roms/tree/c240dd7d700e5c0b00a7bbba52b53e4ee67b5f15/oam_bug)

## Existing coverage and non-test assets

| Download directory | Harness or disposition |
| --- | --- |
| age-test-roms | `roms/age/` |
| blargg | `roms/blargg/` |
| bootroms | Firmware fixtures used by boot/hardware tests; not standalone test ROMs |
| bully | `roms/ashiepaws/bundled.rs`; distinct older binary from BullyGB v1.2 |
| bullygb | `roms/ashiepaws/bullygb_hacktix.rs`; `bully.gb` and `bullygb-v1.2.gb` are byte-identical |
| cgb-acid-hell, cgb-acid2, dmg-acid2 | Corresponding acid ROM harnesses |
| daid | `roms/daid/` |
| gambatte | `roms/gambatte/` |
| gameboy_cpu_tests_v2 | JSON CPU vectors, not ROMs; require a separate flat-memory, prefetched-CPU adapter |
| gbeshootout | `roms/cpp/` |
| gbmicrotest | `roms/gbmicrotest/` |
| hacktix, strikethrough | `roms/ashiepaws/`; both downloaded ROM copies are byte-identical |
| little-things-gb | `roms/pinobatch/` (firstwhite/tellinglys) |
| mbc3-tester, rtc3test, scribbltests, turtle-tests | Suite-specific `bundled.rs` under `roms/` |
| mealybug-tearoom-tests | `roms/mealybug/`, including DMA and MBC3 RTC cases |
| mooneye-test-suite | `roms/mooneye/` |
| mooneye-test-suite-wilbertpol | `roms/wilbertpol/` |
| same-suite | `roms/same_suite/` |

Existing suites retain their documented model and diagnostic exclusions. The
duplicate downloads do not need duplicate tests. The root `actual_output.png`
is generated output, not an additional ROM.

## GBEmulatorShootout

The audited Shootout revision registers 264 cases across nine collections.
Four programs were missing from the harness. The startup calibration image is
also useful independently of the Shootout's wall-clock runner.
[Published manifest](https://github.com/gbdev/GBEmulatorShootout/blob/e7e6d80768bfea8139bfe1fb51e53acb508ab27a/main.py#L183)

| Published program | Automated check in `shootout.rs` |
| --- | --- |
| `which.gb` | Identifies the emulated DMG-C and CGB-E revisions on screen |
| `rom_and_ram.gb` | Reports always-enabled 2 KiB mirrored SRAM for cartridge type $08. The author describes this as a compatibility convention for an unofficial configuration |
| `ramg-mbc3-test.gb` | All 256 writes to the RAM gate produce the published result image, including every high nibble |
| `sgb-ext-test.gb` | The complete packet-protocol result image matches the SGB reference |
| `startup_time_test.gb` | Displays the runner's published two-color startup pattern |

### Issue proposals

| Proposal | Coverage |
| --- | --- |
| [Whichboot](https://github.com/gbdev/GBEmulatorShootout/issues/11) | Runs the real DMG and CGB boot ROMs. Checks the program's register, fractional DIV, LY and logo reports |
| [Windesync](https://github.com/gbdev/GBEmulatorShootout/issues/16), [Blargg standalone OAM](https://github.com/gbdev/GBEmulatorShootout/issues/22) | Existing hardware-image test and documented standalone ROM defect, respectively |
| [RTC3 on DMG](https://github.com/gbdev/GBEmulatorShootout/issues/25), [RTC3 v4](https://github.com/gbdev/GBEmulatorShootout/issues/51) | The existing fixture is byte-identical to the author's v4 release. The harness operates the menu and checks all three pages on both DMG and CGB |
| [Wilbert Pol](https://github.com/gbdev/GBEmulatorShootout/issues/28) | All 50 test program names in the linked fork occur in the existing Wilbert Pol ROM suite |
| [Game and demo scenes](https://github.com/gbdev/GBEmulatorShootout/issues/39) | GBVideoPlayer compares consecutive native LCD subframes with the encoder's source image. Demotronic compares the greetings and raster checkerboard scenes with the first two panels of the published image. Both run without input. Prehistorik Man remains a manual probe |
| [MBC30](https://github.com/gbdev/GBEmulatorShootout/issues/45), [SRAM128](https://github.com/gbdev/GBEmulatorShootout/issues/79) | Checks both MBC30 success screens (256 ROM banks and eight SRAM banks) and all sixteen individual SRAM128 bank results |
| [TPP1](https://github.com/gbdev/GBEmulatorShootout/issues/50) | Selects “Run all tests” and checks completion and the 24-bit error count. The fixture has 256 KiB ROM, 16 KiB SRAM, RTC and multispeed rumble |
| [SGB packet protocol](https://github.com/gbdev/GBEmulatorShootout/issues/80) | Covered by the published CPP image above. The author's [receiver change](https://github.com/pokemon-speedrunning/gambatte-core/commit/8c4ca7b4263c014ca8c9da9890824ba37d399e2f) describes the JOYP strobes |
| [C-SP collections](https://github.com/gbdev/GBEmulatorShootout/issues/82) | AGE, Scribbltests, Gambatte, GBMicrotest, MBC3 Bank Tester, TurtleTests, firstwhite and tellinglys already have harnesses. Added Red from OAM, uaflag, all 16 TRN Stress graphics scrambling methods and its transfer-timing readout, and three SGB border timing cases from The Three Bears |
| [Sketchtests](https://github.com/gbdev/GBEmulatorShootout/issues/84) | All three release ROMs run. Checks DAA, interrupt priority and model identification |
| [DMG capture variants](https://github.com/gbdev/GBEmulatorShootout/issues/9), [hardware-dependent DMG tests](https://github.com/gbdev/GBEmulatorShootout/issues/101) | These proposals concern the interpretation of existing Daid and Mealybug results. The harness already selects model-specific references |

For The Three Bears, the final border is compared with the author's palette-converted
art after all transfers finish. The selected delays exercise each of the three
outcomes measured on the original SGB. The host uses the approximately 105-frame
transition measured on SGB2, which carries an uncertainty of about two frames.
Additional little-things programs discussed
in issue 82 require physical measurements, cartridge swaps, live controller or
audio observations, or have no fixed completion image. Source-code demonstrations
in that collection do not specify a hardware test result.
[Hardware timing observations](https://github.com/pinobatch/little-things-gb/blob/3fea6a7d4bc4426da948f470f7ae93a8e8fa3ef7/sgbears/docs/long_story.md)
· [SameBoy’s SGB2 measurement](https://github.com/LIJI32/SameBoy/blob/5b883465370bc7ad5a3576d26e7cee2ec553d3a0/Core/sgb.c#L650)
· [TRN Stress methods](https://github.com/pinobatch/little-things-gb/blob/3fea6a7d4bc4426da948f470f7ae93a8e8fa3ef7/trnstress/docs/spec.md)
· [Demo encoder](https://github.com/LIJI32/GBVideoPlayer/blob/0055595ec55e2252f06da40fda4385a3e2d56642/convert.py)
· [Demotronic release and screenshot](https://files.scene.org/view/parties/2002/lcp02/demo/mb-dtrnc.zip)

### Running the source-built ROMs

`cargo test` downloads the published fixtures as needed. TPP1, Red from OAM
and The Three Bears are built from pinned upstream assembly sources. On Linux
x86-64, run `bash scripts/prepare_shootout_roms.sh` once with Git, curl, make,
a C compiler, Python 3 and Pillow installed. The script verifies the assembler
downloads and all three ROM hashes. The resulting `test_roms/shootout/` fixtures
are portable. Linux core CI runs this step before the debug and release suites.

`cargo test -p vibe-emu-core --test rom_catalog shootout::` runs the prepared cases. A missing source
ROM is listed as ignored. To require every source fixture, including on a fresh
checkout, use `cargo test -p vibe-emu-core --test rom_catalog shootout:: -- --include-ignored`. The
status generator also uses that mode.

## vibe-gb-tests

The bundled ROMs and reference images from vibe-gb-tests are covered by its
[MIT license](reference_data/vibe-gb-tests-LICENSE.txt).

The normal ROM harness runs the OAM DMA sprite fetch and HBlank timing verification ROM v3 on CGB B, C, D and AGB. It compares the complete transmitted verdict and every pixel of the resulting LCD summary. Retail CGB B/C/D reported `07C8 3C53 5659`. The retail GBA reported `07C8 AAC4 5659`. The physical CGB C record covers all 24 timing points. The physical GBA record also includes points 02 and 08. These readings describe sprite-fetch timing at normal speed with native-color software.

The bundled 32 KiB ROM and two pass screenshots come from [vibe-gb-tests at b002a3c](https://github.com/vulcandth/vibe-gb-tests/tree/b002a3c0431b32fdf65c123bf3209da59e746636/roms/ppu/oam_dma_sprite_fetch_hblank). The ROM SHA-256 is `e8ea218d2297facccd37f79b6eb6c3f7055a9445a2dfd98ee44bd113ece91456`. Its RGBDS source, release verification, calibration, failure screenshots and serial protocol are documented upstream.

The frame-start and sprite-fetch pixel verifier v1 runs on the same four profiles. It transmits the measured timing fingerprints and controls (`4A4A 4A4A 081C`) and repeats the WORD DMA trial without input. The harness checks the exact serial line, completion marker and all 23,040 LCD pixels. The expected images show ten dashed columns on CGB B/C/D and eight on GBA, with columns 6 and 10 absent. The CPU can measure timing, while the framebuffer comparison checks the actual sprite output. The GBA photos identify the CPU AGB 0/A/A E group as reported by which.gb.

The second bundled 32 KiB ROM has SHA-256 `2d43ca86fdcdaf6853b0423a3de33716f963da00f0fff0004653c5336d4990ce`. The [pinned source, hardware transcriptions, protocol and reference images](https://github.com/vulcandth/vibe-gb-tests/tree/e2fee984e96a00a5d89f8062b35133567dfa526e/roms/ppu/oam_dma_frame_start_and_obj_fetch_pixels) document the separate measurement and verification builds.

SLOT 01 verifies sprite selection at OAM DMA release on CGB B/C/D and GBA. All four retail units reported Y and CRC `4F49` in each of three scenes. Each test requires the completed `PASS SLOT` serial line, the C200 completion marker, and the full LCD with all three measured summaries. The bundled verifier's SHA-256 is `721b590e696aed2878db395556c3643af096a2a685c23a07e2a43d6982a91d6b`. [RGBDS source, measurement ROM, protocol and pass/fail screens](https://github.com/vulcandth/vibe-gb-tests/tree/0683b42c86b042c173a1ebf1f60b00ffe1cfdc28/roms/ppu/oam_dma_release_sprite_selection)

The [window WX trigger verifier v1](https://github.com/vulcandth/vibe-gb-tests/tree/6d6d9ee09d3dadfe5ad4d789b7d0ee898ed57753/tests/ppu/window_wx_trigger_timing)
checks the window row and left edge on CGB B/C/D and AGB. The photographed
measurement pages showed STAT modes `3330`, `3330`, `3000` for WX00–02.
Those twelve samples determine the serial line `PASS TIME WX`. A timing pass
can hide a skipped window row or an extra bar. After C200 reaches A5, the
harness compares all 160×144 pixels at boot, then after Right, Right and Down.
The expected pictures reconstruct the observed left, left and right blocks
and the short ruler alone on EDGE 0E using the ROM's tile geometry and font.
The photos establish the shapes and readings, without resolving every pixel.
The bundled verifier has SHA-256 `7b6e7d557ba8b8ef5c8c63a777289800c6f400003908d62c6ca7264fd623f475`.

The [TOP 01 verifier v1](https://github.com/vulcandth/vibe-gb-tests/tree/0fca12466138a483e98451147c6e72dfbf500310/tests/ppu/oam_dma_top_edge_sprite_pixels)
checks which sprites appear on the second scanline as OAM DMA ends. The
CGB B/C/D and GBA photos show counts `06 08 0B` for OFF, ONE and BOTH,
then `0B 08 06` for launches 282, 286 and 290. The ROM sends `PASS TIME TOP`
for six matching counts and valid sweeps. Three frames after the serial
line, the harness checks `C200=A5` and all 160 × 144 pixels. This checks the
left stripe on line 1 separately from the lower repeats. The reference uses
the photographed pattern and the ROM’s tile geometry.
The bundled verifier has SHA-256 `e19b883d9a982404f4ae876c55e90c3e89ef22be64d335fac50dcd08d2d65b3a`.

The [BUS 01 verifier v1](https://github.com/vulcandth/vibe-gb-tests/tree/db4350365d39c88d6b533a88a2318be9bd93055c/tests/ppu/oam_dma_obj_tile_fetch)
starts OAM DMA after sprite selection in two layouts from Pokémon Crystal.
The CGB B/C/D and GBA measurement photos show `0505` on each page. The
verifier checks four valid STAT sweeps with five mode 3 samples each and
sends `PASS TIME BUS`. The test also requires `C200=A5` and a full LCD match
on both pages. Pressing Right switches to B. At A 118 both marks split on all
four consoles. On B below CTRL the CGBs show only the right mark. GBA
shows both, with two short dashes at GAME.

The [four follow-up verifiers](https://github.com/vulcandth/vibe-gb-tests/tree/c3af91466348cf2f9017e5e056e8c5f2ecc32999/tests/ppu)
use the same four profiles and check the entire LCD after the serial
verdict. The [hardware records](https://github.com/vulcandth/vibe-gb-tests/tree/c3af91466348cf2f9017e5e056e8c5f2ecc32999/dev/dma_triplet#console-results)
come from a combined measurement cart. The verifier screens reconstruct
the photographed shapes using the ROMs' font and tile masks.

| ROM | What to look for after TIME PASS |
| --- | --- |
| MAP | BUS B with ink in every tile row. On CGB the left mark splits below CTRL on both pages. On page B both marks split on all four consoles. |
| LANE | The right mark at 106 and 114 has two outer strokes on CGB and a solid center on GBA. |
| SCAN | Only the right sprite remains at 302. Both disappear at 306. |
| HOLD | A dash on line 0 and counts of `16` at 09, 0D and 10. |

The [TAG 01 verifier](https://github.com/vulcandth/vibe-gb-tests/tree/8610656e85b30c7804439f1f8550fa0fb17811cb/tests/ppu/oam_dma_obj_tile_fetch#tag-01)
distinguishes the final position read during sprite selection from an
earlier sprite's tile and flags. The separate measurement ROM showed
`0505` on A and `0707` on B on all four consoles. The test requires
`PASS TIME TAG`, `C200=A5` and both full pictures. Below CTRL on A the
CGB left mark has two outer strokes. On B the left mark splits at 118
and both split at 122. The GBA shows two solid short marks below CTRL
on both pages. References reconstruct the photographed shapes from
the tile masks and font.

| Verifier v1 | SHA-256 |
| --- | --- |
| BUS | `f02e340903dc25ec9a8de63f65de1a5ce0ee0aea863fa729eda4f8137f373029` |
| MAP | `60d14d26df0090efdaa68a346c23a1b079762b485fa5d04a28d5d41dd102badc` |
| LANE | `3c8f97b5bfbf16a8116c3cf1488e72969c5c94be8791832086fdb517a0dd0d97` |
| SCAN | `23b8b76ab90226650c0ebe202b06a2bc02d63d915fb00a7782782aa533d21dee` |
| HOLD | `de4ab81e9ceed20b1879b7b9c15f6987cb01df9a2736d39a921e07eb1d0428de` |
| TAG | `eaaf650f63abce5e93ff1195b14c2e68bcd6ac303fd849776db2fa109acd09bb` |
