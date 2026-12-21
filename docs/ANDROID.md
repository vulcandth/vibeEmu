# Playing on Android

[Build the APK](../BUILD.md#android-app), open vibeEmu and tap **Play demo**.
[Cloudrise](../examples/cloudrise/) is a little game made for vibeEmu.
Steer the balloon over the coast with the direction pad. The demo works
offline, including on Super Game Boy.

![Cloudrise in landscape with the controls beside the game](screenshots/android-wide.png)

## Your library

Choose **Add game** or **Add** and pick a `.gb` or `.gbc` file. Give the
copy a name. Import the same game twice to keep separate playthroughs.
Each copy has its own battery save, save states and last-played picture.

Tap a game to play. Use the heart to mark favorites and the magnifying
glass to search by name or original filename. Sort by name, last played
or when you added the game.

The **⋮** button opens **Game details**. Rename the entry, export a save
or replace a ROM here. Replacing the ROM keeps the battery file. A changed
ROM can make earlier save states incompatible. **Remove game** deletes
that copy and its private files, including its saves. Export anything
you want to keep first.

[First launch](screenshots/android-library.png) · [Recently played](screenshots/android-recent.png) · [Game details](screenshots/android-details.png)

## Play and pause

In portrait, the controls sit under the screen. Rotate the phone to move
them to either side. Slide your thumb around the direction pad for diagonals.
Roll from B to A through the overlap to press both. You can also use
separate fingers.

| Action | Touch | Keyboard | Gamepad |
| --- | --- | --- | --- |
| Move | Direction pad | Arrow keys | D-pad or left stick |
| A and B | A and B | X and Z | A and B |
| Start and Select | Start and Select | Enter and left Shift | Start and Select |
| Pause or resume | Pause icon or Android Back | Escape, Menu or Back | Mode or Back |
| Fast-forward | Tap to toggle or hold for a burst | Hold Tab | Hold R2 |

These are the defaults. Remapping Tab or R2 to a game button takes
priority over fast-forward. In **Settings → General** set the normal
speed, fast-forward multiplier, speed readout, immersive full screen and
light or dark appearance. Away from the game or in a menu, playback pauses.

**Pause → Resume** continues where you stopped. **Restart game** resets
the machine. **Return to library** saves the battery and closes the game.
Make an in-game save or a save state before ending a session.

[Portrait](screenshots/android-play.png) · [Four buttons held](screenshots/android-held.png) · [Pause menu](screenshots/save-states-android-menu.png)

## Set up your controls

Open **Settings → Controls → Edit controls**. Adjust size, height, opacity,
handedness and vibration. Choose **Test layout** to try the buttons without
running a game. **Restore defaults** resets the touch layout.

**Keyboard keys** and **Gamepad buttons** let you select an action and press
a new key. Assigning one already in use offers to swap the two bindings.
The touch controls can hide when a gamepad connects. Disable **Hide with
a gamepad** to keep them visible. A keyboard and the touchscreen control
player one. Super Game Boy games with multiplayer support can use up to
four gamepads. In other modes the gamepads control the same player.

![Touch controls and live preview side by side on a tablet](screenshots/android-tablet-controls.png)

[Phone touch editor](screenshots/android-controls.png) · [Settings](screenshots/android-settings.png)

## Keep or move your progress

For a **battery save**, use the game’s save command. vibeEmu writes this
data periodically during play and when you leave. Open **Game details →
Export .sav** to keep a copy outside the app. **Import .sav** checks the
selected file against the cartridge before replacing your current save.
**Restore previous save** recovers the copy kept before the last import.

For an **instant snapshot**, pause and tap **Quick save**. **Quick load**
restores it. Open **Save states** for ten more slots, previews, import,
export and **Undo load**. A saved machine includes the battery data and
clock from that moment. **After importing a battery save, choose Start
without loading** if the game offers to resume an older state.

[Save states and compatibility](SAVE_STATES.md) · [Slot previews](screenshots/save-states-android.png) · [Resume choices](screenshots/save-states-android-resume.png)

## Hardware and startup

**Settings → System & Boot** selects the hardware. Automatic mode uses
Game Boy Color for color games and Game Boy otherwise. To see Cloudrise
in its Super Game Boy colors, select **Force SGB**. **GBC + initial SGB
border** combines the color version with the frame from the game.
**SGB + GBC** lets a color game send live adapter commands.

**DMG revision** and **CGB revision** appear for modes that use those
systems. Android keeps its historical DMG-C and CGB-E defaults. Desktop
defaults to DMG-B and CGB-E. Match the revision when moving a save state
between devices. Older settings and custom startup files still work.

The [built-in startup](../crates/vibe-emu-frontend/firmware/) runs by
default on a new installation. Enabled custom files take priority for
their models. To start immediately, turn off both the custom file and
**Built-in startup**. Hardware changes wait for the next launch. To try
them now, save in the game first and choose **Apply and reload**.
**Discard pending changes** brings back the prior hardware settings.

If Android can’t read the saved hardware settings, **Recover** keeps a
backup and tries the last working settings. It falls back to automatic
hardware with custom startup files disabled. Your saves and imported
boot files stay in place.

[Hardware settings](screenshots/android-hardware.png) · [Cloudrise with its Super Game Boy frame](screenshots/android-sgb.png) · [Phone palette editor](screenshots/android-palette.png)

## Picture, sound and screenshots

In **Video & Colors**, choose sharp pixels, smoothing, scanlines or an LCD
grid. Integer scaling uses whole pixels where space permits. Scanlines
and the grid appear at 3× and larger. You can also hide the SGB border.

For monochrome games, **Palette** offers Classic, LCD green,
Greyscale and Sunset. Existing Neutral settings appear as LCD green. Choose
**Edit colors** to try four shades on Cloudrise. Select a swatch and
adjust red, green and blue or paste a six-digit hex color. **Blend middle
shades** fills the two middle colors from the endpoints.

**Apply** saves the result as **Custom**. Back leaves the previous palette
in place. Rotating the device keeps your draft and selected swatch.
You can try a preset and return to Custom later. The preview
runs separately from your game. Color and SGB games keep their own colors.

![Editing the Sunset palette on a tablet with large text](screenshots/android-tablet-palette.png)

**Audio** controls sound, volume and mono output. Audio is muted at
speeds other than 100%.

**Pause → Screenshot** previews a PNG. Save the original 160 × 144
pixels, include a 256 × 224 border when available, or apply the current
display filter at 4×. **Save image** writes a file, **Copy** puts the
image on the clipboard and **Share** opens Android’s chooser.

[Screenshot options](screenshots/android-capture.png)

## Network link cable

Connect two games on Android or [desktop](DESKTOP.md#network-link-cable).
Use a trusted network. The connection is unencrypted, and the first
player to connect can join without a password.

1. Open a compatible game on each device. Pause and open **Settings →
   Peripherals**. Turn off **Use phone adapter** if it’s on.
2. On one device, tap **Listen**. Android shows the TCP port (5000 by
   default) and local IPv4 addresses when available.
3. On the other device, enter the listener’s address and the same port.
   Tap **Connect**. For a desktop player, use **Tools → Peripherals →
   Link Cable (Network)**.
4. Resume both games, then start multiplayer in the games themselves.

Opening the game menu also pauses your partner. If you see **Partner
paused**, wait for the other player to resume or tap the message to open
your menu. Rotating the screen keeps the connection. On a slow network
the picture can briefly hold while the game waits for a reply. You can
still open the menu and disconnect.

**Disconnect** ends the session. You can also stop listening or cancel
a pending connection from the pause menu. Restarting or closing the game
disconnects it. The app remembers your host and port and waits for you
to start the next connection. While the cable is in use, save in the
game itself. Save states become available when you disconnect.

[Link cable and adapter controls](screenshots/android-cable.png)

## Mobile Adapter GB

Open **Settings → Peripherals → Adapter settings**. Set the device color,
billing mode, DNS, relay or peer-to-peer port needed by your game and
service. Tap **Apply adapter settings**, then turn on **Use phone adapter**.
The phone number appears when a compatible game initializes the adapter.
Turn off the adapter before using the link cable or save states.

## Help and credits

Open **Help and about** for the author’s note, links to SameBoy and BGB,
the community and bug tracker, and offline licenses. Search **Licenses and
credits** by package or license name. **Android libraries** lists the app’s
Android dependencies.

## Verify the player

Use an empty, unlocked Android Studio virtual device with English labels
and touch controls. This is a test installation. The tests add and remove
temporary games and rotate the screen. Use `adb devices` to find its
serial and replace `emulator-5554` below. Run the commands from the project
root after [setting up Android](../BUILD.md#android-app).

```sh
bash android/gradlew --project-dir android :app:assembleDebug :app:assembleDebugAndroidTest
python scripts/build_android_gallery.py --serial emulator-5554 --install
```

On Windows, use `.\android\gradlew.bat` in place of `bash android/gradlew`.
The gallery command installs the two debug APKs, plays Cloudrise, exercises
the controls, link cable and save flow, and records 16 full-size PNGs in
`target/android-gallery/`. Open `index.html` to review them. Pass `--docs`
to refresh the phone images in `docs/screenshots/` from a portrait phone.
Use `--tablet-docs` on a landscape tablet to refresh the two tablet editors
and build `target/android-tablet-gallery/`. The tablet examples use dark
mode and 145% text. The command refuses physical devices and nonempty
libraries.

For the full device suite on that same isolated installation, run the
instrumentation without the gallery filter. The separate desktop pairing
test needs a running partner. Run it with the [link cable checker](../BUILD.md#verify-link-play).

```sh
adb -s emulator-5554 shell am instrument --no-window-animation -w com.example.vibeemua.test/androidx.test.runner.AndroidJUnitRunner
```
