[Getting started](../start/) · [Debugger walkthrough](../debugger/) · [Source code](https://github.com/vulcandth/vibeEmu/tree/main)

## Games and controls

A ROM file contains the program and data from one cartridge.
Use a `.gb` or `.gbc` file.
The player reads the cartridge header to select a memory controller, battery type and hardware model.

### Install the desktop player

Open [Downloads](../get/) to see the files available for each release.
Select a file for your operating system and processor.
Installed and portable copies use the same [settings](#desktop-profile) and saves.

| System | Install | Use a portable copy |
| --- | --- | --- |
| Windows | Run the setup program. Open vibeEmu from the Start menu. | Extract the ZIP. Open `vibeEmu.exe`. |
| macOS | Open the disk image. Drag vibeEmu to Applications and eject the image. | Extract the ZIP. Open `vibeEmu.app`. |
| Linux | Open the DEB with the package manager on a compatible Debian or Ubuntu system. | Extract the `.tar.gz` file. Run `./vibeEmu` in that folder. |

The same Mac download works on Intel and Apple silicon.
The player uses OpenGL on Intel and prefers Metal on Apple silicon.

On Windows, Setup installs the player for your account.
The desktop shortcut is optional.
To remove the player, use **Installed apps**.
On macOS, move the app to the Trash.
On Linux, use the package manager to remove `vibeemu`.

### Check for updates

**Desktop**

1. On Windows or Linux, select **Help → Check for Updates**.
   On macOS, select **vibeEmu → Check for Updates**.
2. To see prereleases, select **Include preview builds**.
3. Select **View release** to open the download page in your browser.
4. Download the file and close the player.
5. Run Setup on Windows, replace the app in Applications on macOS, or install the new DEB on Linux.
   For a portable copy, extract the new archive to a fresh folder. Keep your ROMs and saves.

The player checks the public GitHub release list only when you use this command.
It sends no game or account data with the request.
Stable builds check for stable releases by default.
Preview and development builds also include prereleases.
A source build shows the latest published version without comparing it to your source code.

**Android**

Open **Help and about → Check for updates** to check GitHub once.
Turn on **Check daily** for automatic checks when you open the library, at most once every 24 hours.
Starting with 1.1.0 Preview 2, this switch defaults to off. An update keeps your explicit choice.
Earlier versions check daily by default.
The request contains no game, save or account data.

Tap the notice to open the release page, or dismiss it to skip that version.
Stable builds only offer stable releases. Preview builds also offer new previews.
Tap the APK in your downloads and confirm the update.

**Caution.** Uninstalling the app removes the library and its saves.
Install the new APK over the existing app.
If Android asks you to uninstall first, stop and check the [update instructions](../android/#updates).

### Open a ROM

**Desktop.** Select **File → Open ROM** or drag the file into the player.
To keep a game in the recent list, select **File → Recent ROMs → Pin ROM**.
Use **File → Reload ROM** after you rebuild a game.

**Android.** Open the file in your file manager and select **vibeEmu**.
For a new game, check the name and tap **Add and play**.
If your file manager does not list vibeEmu, tap **Add game** in the library.

The app keeps a private copy.
Opening the same ROM again selects the matching entry, even if the filename changed.
If there are several matches, select a playthrough.
Disconnect a link before you open another game.

### Android library

Each library entry has its own name, in-game save, manual states and [automatic session](#android-sessions).
Use **Add game** to keep two playthroughs of the same ROM.

| Control | Result |
| --- | --- |
| Heart | Adds the game to Favorites or removes it from Favorites. |
| Search | Matches the game name or the original filename. |
| Sort | Changes the order by name, play date or import date. |
| **⋮ → Game details** | Opens the file and save controls for this copy. |
| **Play** | Starts the game with the current in-game save. |
| **Resume** | Continues the last session. |
| **Start from title screen** | Ends the session and starts the game with its in-game save. |
| **Load save state…** | Opens the manual slots for this ROM. |

**Caution.** **Remove game** deletes this copy and its saves.
[Back up your progress](#back-up-an-android-library) first.

To use a cover image, open **Game details → Add box art…**.
Select a PNG, JPEG or WebP file up to 16 MiB and 8192 pixels per side.
**Remove box art** restores the game preview. Your original image stays in place.

Opening a changed ROM from a file manager creates a new entry.
Use **Replace ROM** in **Game details** to keep the current in-game save.
This ends the automatic session. Manual states stay with their ROM version.
Some games also require a [save patch](#update-a-rom-and-its-save).

### Desktop controls

Use **Command** in place of **Ctrl** on macOS unless the table gives a separate shortcut.

| Action | Default keys |
| --- | --- |
| Move | Arrow keys |
| A / B | A / S |
| Start / Select | Enter (Return on Mac) / Tab |
| Pause or resume | P |
| Fast-forward | Hold Space |
| Game menu | Escape |
| Open a ROM | Ctrl+O |
| Reload the ROM | Ctrl+Shift+R |
| Close the ROM | Ctrl+W |
| Run or pause | F9 on Windows and Linux, Command+P on macOS |
| [Cheat codes](#cheat-codes) | Ctrl+K |
| Play / Develop | Ctrl+1 / Ctrl+2 |
| Picture only | Ctrl+3 |
| Full screen | F11 or Control+Command+F on Mac |
| Settings | Ctrl+, |
| Help | F1 or Command+Shift+/ on Mac |
| Screenshot | F12 |

On macOS, **Command+W** closes a focused tool window first.
In the player, it closes the game. Use **Command+Q** to quit.

Open **Emulation → Controls** on Windows and Linux or **vibeEmu → Controls** on macOS.
Select **Keyboard** to change a game key.
Select the action and press the new key.
If the key has another action, you can swap the two assignments.
Select **Unbind** to remove an assignment.

**Escape** closes an open menu first.
It also exits full screen or **Picture only** before the configured quit action can run.
In a normal window, it opens the game menu by default.

On Windows and Linux, **F10** opens **File**. **Alt** with the first letter opens a menu by name.
Use the arrow keys to move between items and submenus. Press **Enter** to select an item.
On macOS, use the system menu bar.

[Save shortcuts](#save-states) · [Debugger commands](#execution-commands)

### Touch controls

In portrait orientation, the controls sit below the picture.
In landscape orientation, they sit on each side.
To press A and B together, use two fingers. With the default spacing,
you can also roll your thumb from B to A.

Open **Settings → Controls** to set haptic feedback or adjust the D-pad.
Open **Settings → Layout** to move the buttons or the game screen.

#### Move and resize buttons

1. Drag a button or the game picture into position.
2. Adjust **Size** or **Opacity** for the selected button.
3. Tap the triangle to test the layout with a sample picture.
4. Tap **Done testing** to return to the editor.
5. Rotate the device to edit the other orientation.
6. Tap **✓** to apply both layouts or **×** to discard the changes.

To reach fast-forward with your thumb, drag it down from the top of the screen.
To put a button on the picture, select the picture and enable **Allow buttons over screen**.
You can move Pause. It stays available in each layout.
The game screen and Pause cannot join a group.

**Integer scaling** is on by default.
Select **Game screen** to change it for both orientations.
Resizing the game screen keeps this setting.
In 1.1.0 Preview 2, the **Size** slider stops at each whole scale that fits.
Turn off integer scaling for a continuous percentage slider.

| Control | Function |
| --- | --- |
| **Snap to grid** | Aligns button centers to grid points. Turn it off for free movement. |
| **Select multiple** | Lets you drag several buttons together. |
| **Group** or **Ungroup** | Keeps the selected buttons together or lets you move them separately. |
| **Undo** or **Redo** | Reverses or repeats an edit. |
| **⋮** | Opens layout options. Select **Reset portrait layout** or **Reset landscape layout** to reset that orientation. |

Hold a toolbar icon to see its name.
Use **Selected** to choose a button that is hard to reach.
With a keyboard, focus the button and press **Shift** and an arrow key to move it one step.

#### Add or remove buttons

Tap **+** to add a button.
To remove a button, select it and tap the trash icon.
You can add it again later.
To make a second A, B, Start or Select button, select the original.
Tap **⋮ → Duplicate**.

| Button | Function |
| --- | --- |
| Turbo A or Turbo B | Repeats the input at the selected rate. |
| Slow down | Runs at half speed by default. In 1.1.0 Preview 2, choose 1–99% of gameplay speed in **Settings → General**. Tap to toggle or hold for a temporary change. |
| Mute | Turns sound off or on. The pause menu uses the same setting. |
| Screenshot | Opens the picture preview. |
| Restart game | Asks for confirmation before a restart. |
| Quick save or Quick load | Uses the same Quick slot as the pause menu. |

Select a turbo button and tap **Turbo** to set 2 to 15 presses per second of game time.
With **Hold for turbo**, release the button to stop.
With **Tap to toggle turbo**, tap once to start and again to stop.
Pausing the game stops turbo.

Fast-forward and Slow down cancel each other.
The player asks before it loads a state or overwrites an occupied slot.
Disconnect links and serial accessories before you use Quick save or Quick load.

#### Adjust diagonal input

Each highlighted corner of the D-pad accepts two directions at once.
The default angle is 45°. If you make diagonal moves by accident, try 20°.
To disable diagonals, drag **D-pad diagonals** to **Four-way**.
Slide a thumb around the preview to check which arrows light up.

This setting affects only the touchscreen.
If you use a controller, clear **Hide with a gamepad** to keep the touch controls visible.

### Android keyboard and gamepad

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Move | Arrow keys | D-pad or left stick |
| A / B | X / Z | A / B |
| Start / Select | Enter / Left Shift | Start / Select |
| Pause or resume | Escape, Menu or Back | Mode or Back |
| Fast-forward | Hold Tab | Hold R2 |

Use **Keyboard keys** or **Gamepad buttons** in **Settings → Controls** to change an assignment.
A game button on Tab or R2 takes priority over fast-forward.
The touchscreen and keyboard control player one.
Compatible Super Game Boy games can use up to four local controllers.

### Pause and speed

Desktop **P** and Android **Pause** stop the game.
On Android, opening a menu or switching apps also pauses the game.
Use **Resume** to continue. **Return to library** writes the battery save and normally [saves your session](#android-sessions).

Use **Settings → General** to set normal speed and fast-forward speed separately.
On desktop, fast-forward starts at twice normal speed.
You can set a limit up to 10× or select **Unlimited**.
On Android, tap the fast-forward button to switch speeds or hold it for a short interval.

The desktop status bar shows the target speed.
Point to **FPS** to see the measured speed.
The count includes emulated frames between screen updates.

Sound speeds up with the game. To turn it off above 100%, select [Mute during fast-forward](#audio).

### Cheat codes

**Caution.** A game can save the effects of a code.
[Keep a copy of the in-game save](#transfer-a-battery-save) before you use codes.

1. Open **Emulation → Cheats** on desktop or **Pause → Cheats** on Android.
2. Select **Add cheat** or **+**.
3. Enter a Game Genie or GameShark code.
4. Select **Duration**.
5. Select **Save**.

| Duration | When the code stops |
| --- | --- |
| Once (1 frame) | At the next vertical blank. A GameShark code writes once. |
| Set frame count | After the specified number of frames, from 1 to 999,999. |
| Until turned off | When you switch it off. This is the default. |

Timed codes start off when you reopen the game.
A desktop list belongs to the ROM. An Android list belongs to one playthrough.

[Code formats, memory banks and examples](CHEATS.md) · [Cheats in RetroArch](LIBRETRO.md#cheat-codes)

### RetroAchievements

The desktop and Android players support [RetroAchievements](https://retroachievements.org/) in Casual mode.
You can use save states, the debugger and fast-forward.
The players do not submit leaderboard scores or support Hardcore mode.
RetroArch has its own achievement settings.

While you are signed in, vibeEmu sends the service a hash of each ROM you open, game status and unlocks.
The ROM stays on your device.

1. Open a game.
2. On desktop, select **Emulation → Achievements**. On Android, tap **Pause → Achievements**.
3. Enter your RetroAchievements username and password.
4. To stay signed in after you close the app, select **Remember me**.
5. Select **Sign in**.
6. Check the game title before you play.

By default, the session ends when you quit the player.
**Remember me** stores your username and a login token.
The player never saves your password.
Windows Credential Manager, macOS Keychain or Linux Secret Service protects the desktop record.
Android uses an Android Keystore key.
If the token expires, sign in again.

Open **Achievements** to see each challenge.
Select **Locked** or **Unlocked** to filter the list.
Use **Find an achievement** to search titles and descriptions.
The player loads a badge for each visible challenge.
The badge changes when you earn the achievement.

An unlock notification lasts four seconds.

- On desktop, look in the status bar. If it is hidden, check the margin around the picture or the window title.
- On Android, look above the picture or beside the controls. Opening a menu or leaving the app pauses the timer.

If there is no space outside the picture, open **Achievements** to check the list.
[Save states](#save-states) can restore unfinished attempts.
Earned achievements stay unlocked.

| Status | Action |
| --- | --- |
| **Access denied** | Sign in on the RetroAchievements website. Verify your email address. Sign in again in vibeEmu. |
| **No achievement set found** | Check **Supported Game Files** on the game's RetroAchievements page. Check the region, revision and patches. |
| **Waiting to sync** | Keep the game open and stay signed in until the connection returns. Pending submissions exist only in memory. |
| **Unsupported** | The current client cannot evaluate this challenge. |

Select **Sign out** in **Achievements** to remove the token.
On Android, you can also open **Achievements** from the library.
