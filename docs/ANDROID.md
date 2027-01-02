# Playing on Android

Install the [Android APK](https://vulcandth.github.io/vibeEmu/get/)
or [build from source](../BUILD.md#android-app). Tap **Add game** and choose
a `.gb` or `.gbc` file.

![Cloudrise in landscape with the controls beside the game](screenshots/android-wide.png)

## Updates

Open **Help and about → Check for updates** to check GitHub once.
For automatic checks, turn on **Check daily**. It is off by default.
If you already chose a setting, the update keeps it.

With **Check daily** on, the app checks GitHub when you open the library,
at most once every 24 hours. Debug builds only check on request.

GitHub receives your IP address and the app name. The check sends no
game, save or RetroAchievements information. See the
[privacy policy](https://vulcandth.github.io/vibeEmu/privacy/).

Tap the update notice to open the release page, or dismiss it to skip
that version. You choose when to download and install the APK.

Install the new APK over the existing app. **If Android asks you to
uninstall first, stop.** Uninstalling removes the library and its saves.
Use **Game details** to export battery saves and **Save states** to
export individual states before you remove an installation.

## Your library

To open a ROM from a file manager, tap the `.gb` or `.gbc` file and
choose **vibeEmu**. For a new game, check the name and tap **Add and play**.
vibeEmu copies the game to the library. You can move or rename the original
file without losing your saves.

When you open the same ROM again, vibeEmu uses its existing library entry.
If you have several copies, choose a playthrough. A modified ROM gets its
own entry even when the filename is the same. To keep separate playthroughs
of the same ROM, use **Add game** in the library. Each copy has its own
battery save, save states and last-played picture.

To show a cover instead of the last frame, open **Game details → Add box art…**.
Choose a PNG, JPEG or WebP file up to 16 MiB and 8192 pixels per side.
The app keeps a copy up to 512 pixels per side for that playthrough.
**Remove box art** restores the usual preview and leaves your original image alone.
The preview uses the color setting that was active when you left the game.

Some file managers hide both the filename and file type from Android’s
chooser. If vibeEmu is missing, use **Add game**. Android’s Downloads
folder can also offer vibeEmu for other binary files. The app checks the
filename and cartridge before adding a game.

Tap a game to play. **Resume** continues the last session for that copy.
To use the game's own Continue command instead, open **⋮ → Game details**
and tap **Start from title screen**. Use the heart to mark favorites and the magnifying
glass to search by name or original filename. Sort by name, last played
or when you added the game. To try the included [demo ROM](../examples/cloudrise/),
tap **Play demo** in an empty library or **Try Cloudrise** below your games.
Press **Start** for Air Mail. Press **B** on the title screen for free flight.
If an earlier copy is in the library, **Play Cloudrise · Air Mail** adds a
separate copy. Your original game and its states stay together.

The **⋮** button opens **Game details**. Rename the entry, export a save
or replace a ROM here. Replacing the ROM keeps the in-game save and
ends automatic resume. To use a manual state made with a different ROM
version, restore that version first. **Remove game** deletes
that copy and its private files, including its saves. Export anything
you want to keep first.

[First launch](screenshots/android-library.png) · [Recently played](screenshots/android-recent.png) · [Game details](screenshots/android-details.png)

## Play and pause

In portrait, the controls sit under the screen. Rotate the phone to move
them to either side. Slide your thumb around the direction pad for diagonals.
With the default spacing, roll your thumb from B to A to press both.
You can also use two fingers.

| Action | Touch | Keyboard | Gamepad |
| --- | --- | --- | --- |
| Move | Direction pad | Arrow keys | D-pad or left stick |
| A and B | A and B | X and Z | A and B |
| Start and Select | Start and Select | Enter and left Shift | Start and Select |
| Pause or resume | Pause icon or Android Back | Escape, Menu or Back | Mode or Back |
| Fast-forward | Tap to toggle or hold for a burst | Hold Tab | Hold R2 |

These are the defaults. Remapping Tab or R2 to a game button takes
priority over fast-forward. In **Settings → General** set the normal
speed, fast-forward multiplier, slow-down speed, speed readout, immersive full screen and
light or dark appearance. When you change speed, the readout shows the target
until it can measure the new speed. Away from the game or in a menu, playback pauses.

On phones with predictive Back, swipe from the edge to preview the previous
screen. Complete the swipe to go back. Cancel it to stay on the current
screen. A canceled swipe from **Pause** leaves the game paused.

**Pause → Resume** continues where you stopped. **Restart game** restores
the initial cartridge banks and keeps battery RAM and the clock.
**Return to library** saves your session by default. This also works when
you switch games from a file manager. Turn it off in **Settings → General →
Save session automatically**.

The cartridge clock keeps running while the game is paused or in the
background. By default, **Resume** adds the time since the session was
saved. To restore the saved time on **Resume** and manual loads, turn
off **Settings → General → Keep clock running on load**.

During a link session or with a serial accessory attached, save in the
game before you leave. If vibeEmu cannot save your session, it asks before
closing the game. If it cannot write the in-game save, the game stays open.

[Portrait](screenshots/android-play.png) · [Four buttons held](screenshots/android-held.png) · [Pause menu](screenshots/save-states-android-menu.png)

## Set up your controls

Open **Settings → Controls** to change vibration or adjust the D-pad.
**D-pad diagonals** sets the angle of each highlighted corner. If you
often move diagonally by accident, try 20° instead of the default 45°.
Slide your thumb on the preview to check which arrows light up. Choose
**Four-way** at the far left to turn off touch diagonals. This setting
does not affect a keyboard or a physical controller.

Under **Vibration**, **Touch feedback** responds to the on-screen buttons.
**Cartridge rumble** lets MBC5 and TPP1 games vibrate the active controller
or, if it has no vibration support, the phone. You can turn off either option
independently. Some devices support only one vibration strength.

For MBC7 games, hold the phone flat and tilt it in the direction you want
to move. Holding the D-pad overrides the accelerometer. The D-pad works
on devices without a motion sensor.

### Edit the layout

1. Open **Settings → Layout**. Drag a button or the game screen. You can move
   A, B, Select, Start and Pause independently.
2. Select a control on the preview or from the **Selected** menu.
   Adjust **Size** or **Opacity**. Select **Game screen** to change
   **Integer scaling** or **Allow buttons over screen**. With integer
   scaling on, the Size slider stops at each whole scale that fits
   (1×, 2×, 3× and so on). Turn it off for a continuous percentage slider.
3. Tap **▶** to test at full size. **Done testing** returns to the editor.
   The test uses a sample image and cannot change an open game or its saves.
4. Rotate the device to edit the other orientation. Tap **✓** to apply
   both layouts or **×** to cancel.

![Moving fast-forward below A and B](screenshots/android-arrange.png)

Hold a toolbar icon to see its name. Tap the grid icon to snap a button’s
center to the nearest grid point. The grid is centered in the layout so
opposite edges have equal margins. Turn it off for free movement.
Use **Undo** and **Redo** to step through changes to the current layout.
Open **⋮** and choose
**Reset portrait layout** or **Reset landscape layout** to restore the
default positions for that orientation. To return fast-forward to the
portrait title bar, drag it back to the top.

To move several buttons together, tap one, then **Select multiple**
(the overlapping squares). Tap the other buttons and drag the selection.
**Group** keeps them together for later edits. Use **Ungroup** to move
them separately. The game screen and Pause stay independent.
With a keyboard, focus a control and press **Shift** and an arrow key
to move it one step.

[Moving A independently](screenshots/android-unlink.png) · [Snap grid and Turbo A](screenshots/android-turbo.png)

### Add or remove buttons

Tap **+** to add a button. To remove one, select it and tap the trash
icon. You can add it back later. Pause stays available in every layout.
For a second A, B, Start or Select, select the original and tap **⋮ → Duplicate**.
At 100% size, round shortcuts have a 34 dp circle and a 48 dp touch area.
Their icons use the same scale in the layout editor and during play.

- **Turbo A** and **Turbo B** repeat their input 2–15 times per second of
  game time. Select the button and tap **Turbo** to choose the rate and
  **Hold for turbo** or **Tap to toggle turbo**. Pausing stops turbo.
- **Slow down** runs at half your gameplay speed by default. In
  **Settings → General → Slow down**, choose 1–99% of your gameplay speed.
  Tap the button to toggle or hold for a temporary change. Fast-forward
  and Slow down cancel each other.
- **Mute** switches sound off or on. The pause menu shows the same
  setting. Testing the button in the editor leaves that setting unchanged.
- **Screenshot** opens the screenshot preview. **Restart game** asks
  for confirmation before restarting.
- **Quick save** and **Quick load** use the same slot as the pause menu.
  Saving over an existing state and loading a state require confirmation.
  These buttons are unavailable while a link or accessory uses the serial port.

### Physical controls

**Keyboard keys** and **Gamepad buttons** let you select an action and press
a new key. Assigning one already in use offers to swap the two bindings.
The touch controls can hide when a gamepad connects. Disable **Hide with
a gamepad** to keep them visible. A keyboard and the touchscreen control
player one. Super Game Boy games with multiplayer support can use up to
four gamepads. In other modes the gamepads control the same player.

![Touch settings and D-pad preview on a tablet](screenshots/android-tablet-controls.png)

[Phone controls](screenshots/android-controls.png) · [Landscape layout](screenshots/android-tablet-arrange.png) · [Settings](screenshots/android-settings.png)

## Keep or move your progress

Open **⋮** beside the game and find [Save files in Game details](screenshots/android-in-game-save.png).
Games without a battery hide these actions unless you have a save or backup.

**Export in-game save (.sav)** copies the save the game reads on
startup. To include recent progress, use the game's Save command first.
Resuming a session can put you further along than the game's own save.

MBC7 saves contain the cartridge's EEPROM. MBC6 saves also contain the
downloaded games in flash. If you import only the 32 KiB of MBC6 SRAM,
vibeEmu keeps the flash from that playthrough.

### Back up a library

1. Open **⋮ → Back up progress…** beside the **Library** heading.
2. Save the ZIP outside the app. Keep a copy of each ROM, including the
   exact revision of each patched game.
3. On the destination device, choose **⋮ → Restore progress…** and open
   the ZIP. Tap **Locate** for any missing games. One matching ROM works
   for all of its playthroughs, even if the file name has changed.
4. Review the list. Select the playthroughs, print gallery and touch
   settings you want, then confirm.

The ZIP contains library names, in-game saves, previous saves, clocks,
manual slots, resume points, prints, box art and touch layouts. Keep it private.
It excludes ROMs, boot ROMs, cheat lists, account details and network settings.
For a save patcher, export the individual `.sav` file instead.

Restored playthroughs get new entries. If a name is taken, the new name
ends in **(restored)** or a number. Existing saves stay in place.
An older resume point that no longer matches the in-game save stays in
the ZIP. You can extract its `.vstate` for manual recovery. Restoring
touch settings replaces the current layouts for both orientations.

[Review a restore before confirming](screenshots/android-restore-progress.png)

### Update a game that needs a save patch

1. Use the game's Save command at the location the patcher recommends.
2. Return to the library. Open **⋮ → Export in-game save (.sav)**.
3. Keep the original file. Use the game's patcher on a copy.
4. In the same library entry, choose **Replace ROM** and select the updated game.
5. Choose **Import in-game save (.sav)** and select the patched file.
6. Tap **Play**. Use **Continue** in the game.

An import checks the save format and size against the cartridge. Only the
game can verify your progress. **Restore previous save** recovers the
in-game save kept before the last import. Both operations start the next
game from its title screen.

### Manual save states

Pause and tap **Quick save** to capture a moment. **Quick load** restores
it. Open **Save states** for ten numbered slots, previews, import, export
and **Undo load**. You can also choose **⋮ → Load save state…** from the
library. Loading a state restores the in-game save and applies your
clock setting. A later `.sav` export includes those changes.

[Save states and compatibility](SAVE_STATES.md) · [Slot previews](screenshots/save-states-android.png) · [Manual state selection](screenshots/save-states-android-resume.png)

## Hardware and startup

**Settings → System & Boot** selects the hardware. Automatic mode uses
Game Boy Color for color games and Game Boy otherwise. **Force SGB**
enables Super Game Boy palettes and borders in compatible games.
**GBC + initial SGB border** shows the game's first Super Game Boy border
if available. Monochrome games keep their usual Game Boy Color palette.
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

[Hardware settings](screenshots/android-hardware.png) · [Super Game Boy border](screenshots/android-sgb.png) · [Phone palette editor](screenshots/android-palette.png)

## Picture, sound and screenshots

Open [Video & Colors](screenshots/android-video.png) to choose sharp pixels,
smoothing, scanlines or an LCD grid. Scanlines and the grid appear at 3×
and larger. You can also hide the SGB border.

**Integer scaling** is on by default. The same setting applies in portrait
and landscape. Change it in **Video & Colors** or select **Game screen** in
**Settings → Layout** to [see the scale](screenshots/android-integer-scaling.png).
In the editor, tap **✓** to save the setting. Resizing the screen leaves it
unchanged.

With integer scaling on, the picture uses the largest whole multiple of
160 × 144 pixels that fits in the screen area (256 × 224 with an SGB border).
A 552 × 497 area shows a 480 × 432 picture at 3×. If the area is smaller
than the original frame, **Fit** means the picture shrinks to stay visible.
Turn off integer scaling to fill more of the area while keeping the aspect ratio.

From the library, the editor uses the demo ROM’s screen size for the
selected hardware. During play it uses the current game’s size. You can
change **Show SGB border** and open the editor without resuming the game.

For monochrome games, **Palette** offers Classic, LCD green,
Grayscale and Sunset. Existing Neutral settings appear as LCD green. Choose
**Edit colors** to preview a four-color palette. Select a swatch and
adjust red, green and blue or paste a six-digit hex color. **Blend middle
shades** fills the two middle colors from the endpoints.

**Apply** saves the result as **Custom**. Back leaves the previous palette
in place. Rotating the device keeps your draft and selected swatch.
You can try a preset and return to Custom later. The preview
runs separately from your game.

The default for **CGB colors** is **Unfiltered**. Choose **Game Boy Color LCD**
to approximate the original screen, or **DMG palette** to map brightness
to the four shades in **Palette**. This changes only the CGB picture.
The SGB border keeps its own colors.

![Editing the Sunset palette on a tablet with large text](screenshots/android-tablet-palette.png)

Open [Settings → Audio](screenshots/android-audio.png) to change the
volume or switch to mono. Under **Fast-forward**, choose **Keep pitch**
(the default), **Speed up audio** to raise the pitch, or **Mute**.
This setting applies above 100%, including unlimited speed. Speeds below
100% are silent.

**Pause → Screenshot** previews the original 160 × 144 picture. You can
include the 256 × 224 border if the game has one. Turn on **Apply display
settings** to include the selected CGB colors and display filter at 4×.
**Save image** writes a PNG. **Copy** puts it on the clipboard. **Share**
opens Android’s chooser.

[Screenshot options](screenshots/android-capture.png)

## Cheat codes

Pause the game and tap **Cheats → Add cheat**. Paste a Game Genie or
GameShark code and tap **Save**. Use **+** to add another cheat. Each
playthrough has its own list. Tap the pencil to edit a cheat or delete it.
Use **Duration** to apply a code once or for a set number of frames.
Timed codes are off when you reopen the game.

[Code formats, examples and save precautions](CHEATS.md)

[Cheat list](screenshots/android-cheats.png) · [Add cheat](screenshots/android-cheat-new.png) · [Code editor](screenshots/android-cheat-editor.png)

## RetroAchievements

1. Open a game. Pause it and tap **Achievements**.
2. Enter your [RetroAchievements](https://retroachievements.org/) username and password.
3. To stay signed in after you quit, select **Remember me**.
4. Tap **Sign in**. Check the game title and the list of challenges.
5. Go back and tap **Resume**.

[RetroAchievements sign-in](screenshots/android-achievements.png) ·
[Sample achievement list](screenshots/android-achievement-list.png)

While signed in, the player sends each game's ROM hash, gameplay status
and unlocks to RetroAchievements. The ROM stays on your device.

By default, the player keeps your sign-in in memory until the app closes.
**Remember me** saves your username and a login token with Android Keystore
protection. The player never saves your password. If the token expires, sign
in again. To remove the sign-in, open **Achievements** from the library
or pause menu and tap **Sign out**.

A new unlock appears for four seconds in the title bar or beside the game.
Pausing the game also pauses the notification timer. The picture and touch
controls stay in place. Open **Pause → Achievements**
to see the badges. Tap **Locked** or **Unlocked** to filter the list.
Tap the search icon to find a title or description.
**Challenge active** means you can complete the final condition.
Some challenges show a progress counter during play and in the list.

If you see **Access denied**, sign in on the RetroAchievements website.
Verify your email address and try again in vibeEmu.

The player uses [Casual mode](https://docs.retroachievements.org/general/glossary#casual).
[Save states](SAVE_STATES.md#achievement-progress) include progress on
unfinished challenges. A restart or a state without this data starts
a new attempt. Earned achievements stay unlocked.
If you see **Waiting to sync**, keep the app in the foreground and
the game open until the connection returns. You can pause the game.
Closing the game or signing out discards pending unlocks.

[Supported games and status messages](DESKTOP.md#retroachievements)

## Game Boy Printer

1. Tap the printer in the library or open **Print gallery** from the game
   menu. Turn on **Game Boy Printer**.
2. Resume a compatible game and use its print command. In the demo ROM
   from this version, press **A**. Wait for the game to finish printing.
3. Open **Print gallery** and tap a picture to **Save image**, **Copy**
   or **Share** the original 160-pixel-wide PNG. Tap the heart to keep
   it in your favorites.

[Print gallery](screenshots/android-prints.png) · [Print and share controls](screenshots/android-print.png)

The gallery belongs to this installation. Removing a game keeps its prints.
Export the pictures you want to keep before clearing app data or uninstalling.
Deleting a print leaves exported copies alone.

Adjacent sections join into one picture when the game leaves no gap.
A roll can hold up to 4,608 rows. Paper feeds are omitted and motor timing is
approximate. Turning off the printer, changing games or restarting starts
a fresh roll. Use in-game saves while connected. Turn the printer off
to use save states again.

## Network link cable

Connect two games on Android or [desktop](DESKTOP.md#network-link-cable).
Use a trusted network. The connection is unencrypted, and the first
player to connect can join without a password.

1. Open a compatible game on each device. Pause and open **Settings →
   Peripherals → Serial device → Link cable**.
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

[Link cable settings](screenshots/android-cable.png)

## Four Player Adapter

Each player needs a copy of a game that supports the
[Four Player Adapter](DMG07.md). You can play with up to three other
players on Android or [desktop](DESKTOP.md#four-player-adapter).
Use a trusted network. The room has no password or encryption.

1. Open the game. Pause and choose **Settings → Peripherals →
   Serial device → Four Player Adapter**.
2. On one device, tap **Host room**. Give the other players your
   local IPv4 address and TCP port (5001 by default).
3. On each other device, enter that address and port. Tap **Join room**.
4. Check the player numbers in the lobby.
   The host is Player 1. Resume all games and select multiplayer in each.
   Start the match after all players join.

Opening the pause menu stops the room. **Room paused** means another
player must resume. Tap the message to open your menu. The roster shows
who paused. Use **Leave room** to disconnect. The host can tap **Close
room** to end the session for everyone. Use in-game saves while connected.

[Four Player Adapter lobby](screenshots/android-room.png)

## Mobile Adapter GB

Open **Settings → Peripherals → Serial device → Mobile Adapter GB**.
Under **Adapter settings**, choose the device color, billing mode,
DNS, relay or peer-to-peer port needed by your game and service.
Tap **Apply adapter settings**. The phone number appears when the game
initializes the adapter. Choose **None** to use save states again.

## Help and credits

Open **Help and about** for the author’s note, links to SameBoy and BGB,
the community and bug tracker, and offline licenses. Search **Licenses and
credits** by package or license name. **Android libraries** lists the app’s
Android dependencies.

**Copy troubleshooting info…** shows the app and core versions, Android
architecture and API level, renderer and emulated model. Tap **Copy** to
put that text on the clipboard. **Report a problem** opens GitHub.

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
The gallery command installs both debug APKs and plays the demo ROM.
It checks controls, links, printer output and saves. The achievement list
uses test data and does not connect to RetroAchievements.
Review the full-size screenshots in `target/android-gallery/index.html`.
Pass `--docs` to refresh the phone images in `docs/screenshots/` from a portrait phone.
Use `--tablet-docs` on a landscape tablet to refresh the three tablet screenshots
and build `target/android-tablet-gallery/`. The tablet examples use dark
mode and 145% text. The command refuses physical devices and nonempty
libraries.

For the full device suite on that same isolated installation, run the
instrumentation without the gallery filter. The separate desktop pairing
test needs a running partner. Run it with the [link cable checker](../BUILD.md#verify-link-play).

```sh
adb -s emulator-5554 shell am instrument --no-window-animation -w com.example.vibeemua.test/androidx.test.runner.AndroidJUnitRunner
```
