# RetroAchievements integration

The [desktop](../../docs/DESKTOP.md#retroachievements) and
[Android](../../docs/ANDROID.md#retroachievements) players use the
[rcheevos client](vendor/) in Casual mode in public builds.
See the [verification guide](../../docs/RETROACHIEVEMENTS.md) for the private test configuration.
The emulator library has no network dependency.
[RetroArch](../../docs/LIBRETRO.md#achievements-and-other-devices) runs its own client.

## Sessions

The first **Sign in** sends the username and password to RetroAchievements
over HTTPS. The player then uses the [login token](https://github.com/RetroAchievements/rcheevos/wiki/rc_client_begin_login_with_token).
Each loaded cartridge gets a fresh client. While signed in, the player
validates the token before sending the next game's ROM hash.

The token stays in memory until exit unless the player selects **Remember me**.
Windows Credential Manager, macOS Keychain and Linux Secret Service store the
account as one secret. A zero-byte desktop profile marker enables retrieval.
On Android, an Android Keystore key protects the record in the app's
no-backup directory. Sign-out or token rejection removes the saved sign-in.
A connection failure does not invalidate it. The player keeps no credentials
in settings, battery saves, public progress data or save states.

The client identifies the loaded ROM by its hash. During play it can
send game status, presence information and unlocks. It has no access to
the player's file path. All requests use the same endpoint, with
redirects disabled. The HTTP thread receives owned request buffers.
Only the emulator owner can supply a response to the native client.

`Session::frame` evaluates memory after a completed frame, including
frames skipped for display. `Session::idle` handles pending replies and
retries while paused. A reset starts new attempts. Pending network
submissions last until sign-out or game closure. The sign-in token goes
to the account owner separately from display data.

`Session::state_operation` uses the [sized progress APIs](https://github.com/RetroAchievements/rcheevos/wiki/rc_client-integration#managing-save-states)
to capture attempts with the [machine and recovery file](../../docs/SAVE_STATES.md#achievement-progress).
After a successful load, the runtime restores the counters for the same
game. With an absent or incompatible record, it starts new attempts.
A failed load leaves the runtime untouched. In the private review build,
the player selects Casual before restoring a session. A fresh start
enforces the same rules before and after login, sign-out and reset.

## Badges and unlocks

Each list entry uses the locked or earned badge from rcheevos. A new
unlock carries its own title, points and earned badge. Loading a list of
past unlocks does not generate notifications.

The players load visible badges and new unlocks on background threads.
The image client accepts only numeric PNG names under
`https://media.retroachievements.org/Badge/`, including the `_lock` suffix.
It sends no login data and does not follow redirects. Each player keeps
up to 80 images in memory per cartridge. A failed request leaves a trophy
in place and does not delay an award. The Cloudrise icons in
[`tests/fixtures`](tests/fixtures/) are original test data.

## Optional client registration

[Casual mode requires no approval](https://docs.retroachievements.org/general/hardcore-compliance-requirements#casual-mode-does-not-require-approval).
For recognition by name, send **RAdmin** a message on RetroAchievements
with the [project link](https://github.com/vulcandth/vibeEmu) and the
released build's `User-Agent` for each platform. Request a Casual-only entry.

The header has the form `vibeEmu/1.0.0 (windows) rcheevos/12.5`.
The operating system field is `windows`, `macos`, `linux` or `android`.
[The client](src/ffi.rs) uses the packaged player version and the rcheevos
runtime version. Android supplies its `versionName` from Gradle. Local Cargo
builds use the crate version unless you set `VIBEEMU_APP_VERSION`.
The header uses only the numeric part before a preview or build suffix.
Never put account data in a release, issue or test fixture.

## Verification

Run `cargo test --locked -p vibe-emu-achievements`. A local transport
supplies responses to the native client. It checks the login and session
requests, initial unlocks, a memory condition and a multi-frame challenge.
[The UI sample](tests/fixtures/achievements.json) has game ID zero and
exists only in tests.

For a live check, use your own account and a supported game.
Sign in and compare the title and unlocked list with your profile.
If you choose to earn an achievement, wait for it to appear on your profile.
Signing out or restoring a save state cannot undo a recorded unlock.
Change games and check that the player identifies the new title.
Quit and restart with and without **Remember me**. Check that **Sign out**
removes the sign-in before you open another game.
