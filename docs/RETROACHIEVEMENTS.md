# RetroAchievements verification

Public desktop and Android releases use **Casual**. Keep Hardcore unavailable
until [RetroAchievements approves the client](https://docs.retroachievements.org/general/hardcore-compliance-requirements).
An unregistered client cannot issue verified Hardcore awards. The private
configuration below is for review only.

## Scope

Both players use the same [client](../crates/vibe-emu-achievements/README.md)
and the [vibe-emu-core](../crates/vibe-emu-core/) Game Boy and Game Boy Color
emulator. This is the only emulation core in these players.
vibeEmu is free and has no paid features.

- [Source and MIT license](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE)
- [Third-party notices](../THIRD_PARTY_LICENSES.md), including [rcheevos](https://github.com/RetroAchievements/rcheevos)
- [Privacy policy](https://vulcandth.github.io/vibeEmu/privacy/)

The [libretro build](LIBRETRO.md#achievements-and-other-devices) is a core.
RetroArch runs its own achievement client and controls the system and core
setting checks. The standalone players do not load libretro cores.

## What to verify

Use the [requirements](https://docs.retroachievements.org/general/hardcore-compliance-requirements)
as the source of truth. Repeat these checks on each candidate.

| Area | Expected behavior |
| --- | --- |
| Achievements | Open **Emulation → Achievements** on desktop or **Pause → Achievements** on Android. Check the game, account, mode, locked and earned items. |
| Conditions | A measured counter and an active challenge appear during play and in the list. They update or disappear when the condition changes. Only completed frames count. |
| Rich Presence | Check the game status in the list and in a session ping. Pausing cannot advance an achievement. |
| Leaderboards | In the private configuration, start an attempt. Check the tracker, cancel, retry and submit. Verify the result and rank. Neither scores nor Rich Presence have an off switch. |
| Network loss | After a game loads, disconnect, earn an award and reconnect. Check for one confirmed award. Repeat while paused. Use the local transport for these tests. |
| Save files | Export the cartridge save and check it in a compatible emulator. Use the same game revision. Keep a copy of the original. |
| Save states | In Casual, save partway through a challenge and reload it. Check the hit counter and existing awards. Test an older state without progress, too. |

The native client keeps pending submissions in process memory and retries
over HTTPS. A foreground Android menu and a paused desktop game both
service retries. Closing the game, quitting or signing out ends this queue.
There is no on-disk award file. See the
[RetroArch session behavior](https://docs.libretro.com/guides/retroachievements/)
and [save state format](SAVE_STATES.md#achievement-progress).

### Restricted play

[Launch rules](../crates/vibe-emu-achievements/src/rules.rs) apply from
power-on. A clean start in a review build selects Hardcore. Check the mode
notice when the game connects. Android selects Casual before restoring
an automatic session or opening a slot from the library. Sign-in,
reconnection, sign-out and reset cannot promote that running session.
To start a new Hardcore attempt, close the game and boot from the cartridge.

- Try to load a quick save, a numbered slot, a recovery state and a state
  file. All must fail before the machine or recovery slot changes.
  Creating and exporting states must still work.
- Leave a cheat enabled in a test profile. Restart in restricted play.
  The player must ignore the file and preserve its contents. Test the
  cheat editor, external files, menu actions, touch buttons and shortcuts.
- Try a saved speed below 100%, slow motion, stepping, memory editing,
  breakpoints and detached developer windows. Check both native and
  in-window menus. Pause, normal resume and fast-forward must work.
- There is no rewind, mountable cheat cartridge interface, script engine or
  recorded-input player. Review new input, device and debugging features
  against sections B and G before shipping.

### Automated checks

The tests use original fixtures, an in-process server and the real rcheevos
runtime. They need no player credentials. From the repository root, run
the ordinary tests first.

```sh
cargo test --locked -p vibe-emu-achievements -p vibe-emu-android
cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui hardcore_review
```

Run these commands in a POSIX shell to exercise the private rules. In
PowerShell, set `$env:VIBEEMU_RA_REVIEW = "1"` for the test process
and remove it afterwards with `Remove-Item Env:VIBEEMU_RA_REVIEW`.

```sh
VIBEEMU_RA_REVIEW=1 cargo test --locked -p vibe-emu-achievements -p vibe-emu-android
VIBEEMU_RA_REVIEW=1 cargo test --locked -p vibe-emu-ui --bin vibe-emu-ui hardcore_review
VIBEEMU_RA_REVIEW=1 cargo test --locked --release -p vibe-emu-achievements
```

The last command must still select Casual. The flag is read at compile
time and requires debug assertions. The review desktop uses a separate
profile and credential entry. Use a disposable ROM copy since cartridge
saves can live next to the ROM.

On a disposable Android emulator, run the achievement tests twice.
The review APK uses `com.example.vibeemua.review`, a separate native
library directory and the debug signing key. Gradle excludes release
variants and rejects distribution version properties in this configuration.

```sh
cd android
./gradlew :app:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=com.example.vibeemua.AchievementsTest
./gradlew -PvibeEmuHardcoreReview=true :app:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=com.example.vibeemua.AchievementsTest
```

## Before contacting RetroAchievements

1. Count six months from the [first stable release](https://github.com/vulcandth/vibeEmu/releases/tag/app-v1.0.0),
   published December 30, 2026 UTC. **June 30, 2027** is the conservative
   target. Section D refers to the first public release. This date excludes
   previews by choice.
2. Reread sections A through H. Check the deployed privacy policy, including
   retention and hosting countries. The project runs no telemetry service.
   Confirm any required third-party details with the service operators.
3. Confirm the candidate version and record the exact Connect user agent
   on each platform. For example, version 1.0.0 on Windows uses
   `vibeEmu/1.0.0 (windows) rcheevos/12.5`. One HTTP client supplies
   the same header for all Connect requests. Use a new, increasing numeric
   version for the minimum approved release. Do not reuse a preview's
   numeric version. Include any history of a different client identity.
4. Test the candidate on each supported platform. Agree on a private
   test route with the reviewers before any live Hardcore checks.
   Confirm pending award retries, scores and presence against the service.
   Do not publish the review build.
5. Send [RAdmin](https://retroachievements.org/user/RAdmin) a short on-site
   message. Include the [website](https://vulcandth.github.io/vibeEmu/),
   [source](https://github.com/vulcandth/vibeEmu), [public download](https://github.com/vulcandth/vibeEmu/releases/latest),
   first release, systems, core, license and privacy links, user agents
   and minimum compliant version. Keep the existing public controls until
   approval. If a later regression affects eligibility, notify RAdmin.

Casual recognition is independent. For a published build, send RAdmin
the project link and its exact user agents. Ask for a Casual-only listing.

### Windows toolkit

[RAIntegration](https://github.com/RetroAchievements/RAIntegration) is optional.
The current [rcheevos bridge](../crates/vibe-emu-achievements/src/client.c)
owns the client, reads game memory and routes UI events. The Windows
toolkit would also need window, menu and memory-bank integration.
It is not included. Review any future toolkit work separately and
keep editing and debugging unavailable in Hardcore.
