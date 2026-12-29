## Command line

Use the desktop executable or run the package with Cargo.
Put emulator options after the second `--` in a Cargo command.

```sh
cargo run --release -p vibe-emu-ui -- game.gbc --model cgb --debug
```

The examples use `vibeEmu` for the packaged executable.
On Linux, use `./vibeEmu` from its directory.
A local Cargo build produces `vibe-emu-ui`.

### Startup options

`--help` or `-h`
:   Lists the command options.

`--version` or `-V`
:   Shows the player version and exits.

`--model NAME`
:   Selects a [hardware model](#models).

`--dmg`
:   Forces the original Game Boy.

`--cgb`
:   Forces Game Boy Color.

`--dmg-neutral`
:   Uses a neutral grayscale palette for monochrome games.

`--bootrom PATH`
:   Selects a boot ROM for the game hardware.

`--sgb-bootrom PATH`
:   Selects the boot ROM for a separate initial Super Game Boy border.

`--skip-boot`
:   Skips all boot ROMs for this run, including the separate border startup.

`--debug`
:   Opens Develop and pauses before the first instruction.

`--keybinds PATH`
:   Reads desktop key assignments from the specified file.

`--log-level LEVEL`
:   Selects `off`, `error`, `warn`, `info`, `debug` or `trace`.

Use only one of `--model`, `--dmg` and `--cgb`.
The `--skip-boot` option excludes both boot ROM file options.

### Headless execution

```sh
vibeEmu game.gb --headless --frames 120
```

`--headless`
:   Runs the ROM without a window or audio output. Requires a ROM path.

`--frames COUNT`
:   Sets the frame count. The default is 600.

`--seconds COUNT`
:   Sets the emulated duration in whole seconds. Takes priority over the frame count.

`--cycles COUNT`
:   Has no effect. Use `--frames` or `--seconds`.

The player rounds the duration up to a whole frame at the selected model's clock rate.
A headless run skips the built-in startup animation.
It still uses configured boot files unless you select `--skip-boot`.

### Mobile Adapter options

```sh
vibeEmu game.gbc --headless --mobile --mobile-relay 127.0.0.1:31227
```

This example assumes a relay on the same computer.
Use the [service operator's settings](#mobile-adapter-gb) for a remote relay.

`--mobile`
:   Attaches the adapter. A headless run prints the assigned number when available.

`--mobile-config PATH`
:   Selects the adapter profile. The default filename is `mobile.config`.

`--mobile-device NAME`
:   Selects `blue`, `red`, `yellow` or `green`.

`--mobile-unmetered`
:   Selects unmetered service. Use `--mobile-unmetered=false` for metered service.

`--mobile-dns1 ADDRESS`
:   Sets the primary DNS server.

`--mobile-dns2 ADDRESS`
:   Sets the secondary DNS server.

`--mobile-relay ADDRESS`
:   Sets the relay address.

`--mobile-p2p-port PORT`
:   Sets the listening port for direct calls.

`--mobile-diag`
:   Has no effect. Use `--log-level`.

## Files and diagnostics

### Desktop profile

| Platform | Default folder |
| --- | --- |
| Windows | `%APPDATA%\vibeemu` |
| macOS | `~/Library/Application Support/vibeEmu` |
| Linux | `~/.config/vibeemu` |

The profile contains `ui.toml`, `keybinds.toml`, `states/`, `cheats/` and `crashes/`.
An empty `retroachievements.enabled` file tells the player to check the system credential store for a [saved sign-in](#retroachievements).
The game folder normally contains the battery save, the symbol file and `screenshots/`.

On Linux, `XDG_CONFIG_HOME` selects the configuration root.
`XDG_DATA_HOME` selects the data root for `mobile.config`.
The default data folder is `~/.local/share/vibeemu`.
On macOS, an existing profile in the Unix configuration folder stays in use.

### Logs and crash reports

Release builds start with logging off. Debug builds start at `info`.
The `RUST_LOG` environment variable takes priority over `--log-level`.

```sh
vibeEmu game.gb --headless --frames 60 --log-level info
```

If the Mac app closes at startup, run the installed player from Terminal.
The log shows which renderer the player selected.

```sh
/Applications/vibeEmu.app/Contents/MacOS/vibeEmu --log-level info
```

After a desktop crash, check `crashes/` for a text report.
The report includes the app version, operating system and processor architecture.
If the app cannot write there, check `vibeemu-crashes` in the system temporary directory.
Review paths and personal information before you share a report.

### Troubleshooting

On desktop, use **Help → Troubleshooting** to check the version, processor, renderer and console.
On Android, open **Help and about**.
Select **Copy troubleshooting info** to include these details in a bug report.

| Symptom | Check |
| --- | --- |
| Game starts with different colors | Check the model and the selected palette. A Color startup can set colors for a monochrome game. |
| No sound | Check **Settings → Audio** and the [playback speed](#pause-and-speed). On desktop, check the Sound Viewer mix. |
| Missing Super Game Boy border | Check cartridge support, the model and border visibility. Try [initial border mode](#super-game-boy-borders). |
| Save state unavailable | Disconnect serial devices. Check the ROM, hardware revision, boot image and Super Game Boy mode. |
| Imported save appears unchanged | Check the filename or Android library entry. Start from the title screen and use the game's Continue command. |
| Android cannot resume a game | Check the ROM version, boot image and hardware settings. A changed in-game save can also prevent [automatic resume](#android-sessions). |
| A file manager does not list vibeEmu | Open the library and tap **Add game**. |
| Link cannot connect | Compare the port numbers. Use the listener's local address on a network that allows communication between devices. |
| Instruction list stays still | Press F9 on Windows and Linux or Command+P on macOS to pause. |
| Missing symbol | Check the `.sym` filename and the mapped bank. Reload the symbols after a rebuild. |
| Android cannot read hardware settings | Tap **Recover**. The app keeps a backup and tries the last working settings. |

To [report a problem](https://github.com/vulcandth/vibeEmu/issues), include the app version, platform, game revision and hardware model.
List the steps, expected result and actual result.

### Offline help

On desktop, select **Help → vibeEmu Help**.
Press **Ctrl+F** or **Command+F** to search across topics.
**Enter** selects the next result. **Shift+Enter** selects the previous result.
**Help → Third-party licenses** opens the bundled notices.

On Android, open **Help and about** for the project links and license texts.

## Technical terms

| Term | Meaning |
| --- | --- |
| Bank | Block of cartridge or system memory that hardware can map into the CPU address space. |
| Dot | One tick of the display clock. A frame uses 70,224 dots. |
| DMA | Direct memory access. Hardware transfers data without a CPU instruction for each byte. |
| I/O | Input and output. Devices expose control and status registers at CPU addresses. |
| IRQ | Interrupt request. Interrupt entry transfers control to a handler. |
| LCD | Liquid crystal display. The controller generates the image one scanline at a time. |
| OAM | Object attribute memory. Each entry describes one sprite. |
| PC / SP | Program counter and stack pointer. |
| ROM | Read-only memory. A ROM file contains a copy of cartridge data. |
| SGB | Super Game Boy. The adapter accepts commands from supported games. |
| VRAM | Video RAM. It holds tile patterns and maps. |
| WRAM | Work RAM. The CPU uses it for variables, code and other working data. |

[ROM test results](../accuracy/) · [ROM hacking example](../rom-hacking/) · [Rust API](https://docs.rs/vibe-emu-core/)
