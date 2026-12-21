# Game Boy Four Player Adapter (DMG-07)

The adapter connects up to four Game Boys. Each player needs a console
and a copy of a game with DMG-07 support. The adapter supplies the serial
clock. Player 1 supplies power to the adapter.

A Super Game Boy with multiple controllers runs one copy of a game.
Use `GameBoy::set_buttons` for that configuration.

For network play, see the [desktop](DESKTOP.md#four-player-adapter)
or [Android](ANDROID.md#four-player-adapter) instructions.

## Connect the consoles

The [four_player module](../crates/vibe-emu-core/src/four_player.rs)
contains the clock and packet logic. The host transports packets.

1. Create one `Adapter::default()`. Keep the same player numbers until
   the players disconnect.
2. Call `Port::attach` once for each `GameBoy`.
3. When `Port::needs_packet` returns true, call `Port::begin` with
   `adapter.packet(player)`. Wait for that packet before you run the console.
4. Run a step or a slice. Pass its actual dot count to `Port::advance`.
   Do this for every stop reason, including a frame boundary.
5. Collect the one `Reply` from each port. Continue to run that console
   until the port needs the next packet.
6. Call `Adapter::advance` once with all replies in port order. Use
   `[0; 5]` for an empty port. Repeat from step 3.

The reply can arrive before the end of a packet. Send it as soon as it
arrives. A slow network can delay the next packet in real time. It must
not change the serial bit rate in emulated time.

Call `GameBoy::take_link` to disconnect a console. Discard the adapter
when player 1 disconnects. Detach external links before you save a state.

## Serial protocol

Set SC bit 7 and clear bit 0 to receive an external clock. A transfer
shifts out the previous contents of SB while it shifts in a new byte.
Read the table from left to right. Values with a `$` prefix are hexadecimal.

| Phase | Adapter output | Console output on the same clocks |
| --- | --- | --- |
| Ping | `$FE`, status 1, status 2, status 3 | Previous SIZE, `$88`, `$88`, RATE |
| Start request | Same as ping | Previous SIZE, `$AA`, `$AA`, `$AA` |
| Confirmation | Four `$CC` bytes | Final `$AA` from the requesting player on the first byte |
| Data | Four groups of SIZE bytes, in port order | Previous byte, then SIZE new bytes |
| Restart | SIZE × 4 bytes of `$FF` | The next packet starts with `$FE` |

The low nibble of each status byte identifies the port (1–4).
Bits 4 through 7 show which games answered the ping. Bit 4 is player 1.
The first `$88` goes into SB **after** the game receives `$FE`.
The local port can acknowledge that game in status 3. Other consoles
see the new mask in the next packet.

SIZE selects 1 to 4 bytes per player. RATE zero keeps the previous
setting. A participating game can request the start of data transfer.
The first packet contains residue from the handshake. Each subsequent
packet broadcasts the bytes the consoles sent in the preceding packet.

To return to ping mode, send `$FF` four times after the first clocked
byte of a data packet. The model checks the first three aligned bytes.
With SIZE 1 or 2, the next packet is the restart packet. With SIZE 3
or 4, one more data packet precedes the restart.

## Timing

The model uses [Pan Docs](https://gbdev.io/pandocs/Four_Player_Adapter.html)
and [bbbbbr's hardware measurements and notes](https://github.com/bbbbbr/gbdk-gb-4-player/tree/44296d1fcd76b7d991189a5cdee3cdc3512e8c03/hardware_data_and_notes).
The intervals below are fits to those recordings. They measure the time
between **starts**, including the time to shift a byte.

The first rising edge is 8.64 µs after the first falling edge.
Successive bits are 15.96 µs apart. One byte takes about 128 µs.
Ping bytes start 1.549 ms apart. Confirmation bytes start 1.5404 ms apart.

For data packets, let `N` be SIZE and `R` be RATE.
All results in these equations are in nanoseconds.

```text
stride  = base + 105085 × (R >> 4)
minimum = 16992000 + 997600 × (R & 15)
full    = 4 × N × stride + tail
period  = max(minimum, full)
```

| N | Base | Tail |
| --- | ---: | ---: |
| 1 or 2 | 1,001,640 | 371,300 |
| 3 or 4 | 1,000,980 | 376,400 |

A ping uses `minimum`. The final ping before confirmation is 22,800 ns
shorter. The confirmation packet takes 67,000 ns longer than `minimum`.
The last data packet and the restart packet use different delays.
See `Packet::period_before` for those intervals. `Port` carries fractional
dots between packets and uses the clock of the attached model.

## Check the measurements

Download the four `.sal` files from the [pinned capture directory](https://github.com/bbbbbr/gbdk-gb-4-player/tree/44296d1fcd76b7d991189a5cdee3cdc3512e8c03/hardware_data_and_notes/logic_analyzer_captures).
Pass their directory to the checker. It uses the Python standard library
and checks each file's SHA-256 digest before it reads the capture.

```sh
python3 scripts/check_dmg07_timing.py path/to/logic_analyzer_captures
cargo test -p vibe-emu-core --lib four_player
```

The checker samples channels 4 and 6 on rising edges of clock channel 5
at 25 MHz. It checks the first port's payload and the command boundaries.
For each run, it measures the median intervals between data bytes and
between data packets. It excludes the transition to the restart packet
from those medians.

| SIZE | Serial bytes | Runs | Restarts requested on port 1 | Max byte median error | Max packet median error | Max transition error |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 91,356 | 511 | 465 | 65 ns | 400 ns | 500 ns |
| 2 | 67,826 | 510 | 505 | 60 ns | 920 ns | 8,140 ns |
| 3 | 46,012 | 272 | 272 | 45 ns | 980 ns | 1,780 ns |
| 4 | 133,708 | 511 | 430 | 30 ns | 560 ns | 600 ns |

These are errors against the same recordings used to fit the model.
The measurements do not establish the error on other units.

## Limits

- In 132 runs, the adapter restarted without a matching command on
  the recorded console. The unused fourth slot also carried variable
  data. The model returns zeroes on empty ports and omits spontaneous
  restarts.
- The recordings show one active console. Simultaneous changes from
  different consoles, unaligned commands and electrical effects on
  unplugged ports need more hardware measurements.
- The model approximates the first data packet and status changes within
  a ping. It services serial edges at instruction boundaries.

For a game-level check, four emulated consoles ran
[Den of Snakes](https://bbbbbr.itch.io/den-of-snakes-four-player).
Player 4 started the game. The consoles agreed on the board through
pause, resume and game over, then returned to the lobby.

## Network rooms

The host runs one adapter. Each device emulates its own cartridge,
serial port and CPU. The host sends a packet to each member, waits for
one reply per port and advances the adapter. If a reply is late, a
console stops before the next packet. Network delay can slow play.
The adapter still clocks each bit at its emulated rate.

The host assigns the lowest available port in the lobby. A guest that
disconnects leaves an empty port. An active game can react to the missing
player just as it can on a physical adapter. A pause stops advancement
until all players resume. A disconnected host ends the room.

The [RGBDS room check](../BUILD.md#verify-link-play) compares the payload
on all four consoles. In a separate loopback check, four processes ran
Den of Snakes for 2,450 frames. The game boards agreed on every frame
through 82 distinct board states.
