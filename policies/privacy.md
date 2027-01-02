# Privacy policy

*Last updated January 2, 2027*

This policy applies to the vibeEmu desktop and Android applications and the vibeEmu website.

vibeEmu is free and open-source software. It contains no advertisements, analytics or tracking software.
You do not need an account to use it.

## Servers and retention

The project operates no servers that collect player data. We retain no telemetry in any country.
The services below receive your IP address when you connect.

GitHub hosts the website and handles update checks. GitHub processes data in the United States and other countries.
Its [privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) explains how it determines retention periods.

RetroAchievements operates its own service. Its privacy policy does not specify server countries or a fixed retention period.
For link play and Mobile Adapter GB, the locations depend on the players and services you connect to.

## Local storage

vibeEmu stores your games, save files, save states, settings, cheats, screenshots and printer gallery on your device.
vibeEmu does not upload these files to its developers.
These files stay on your device until you replace or delete them, or clear the app's storage.

Your operating system may include application data in automatic backups, depending on your device settings.

## Update checks

vibeEmu uses the GitHub API to check for new releases.

- **Desktop** checks for updates when you select **Check for Updates**.
- **Android** checks when you tap **Help and about → Check for updates**.
  If you turn on **Check daily**, the app also checks GitHub when you open the library, at most once every 24 hours.
  Starting with 1.1.0 Preview 2, automatic checks are off by default. An update keeps your explicit choice.
  Earlier versions check daily by default. You can turn off **Check daily** in **Help and about**.

GitHub receives your IP address and standard HTTP request information.
Update checks do not include information about your games, saves or accounts.

## RetroAchievements

RetroAchievements integration is optional.

When you sign in, vibeEmu sends your username and password directly to RetroAchievements over HTTPS.
vibeEmu does not save your password.

By default, your login token stays in memory until you sign out or close the app.
If you select **Remember me**, vibeEmu saves your username and token using your device's protected credential storage.
The player removes the saved sign-in when you sign out or RetroAchievements rejects the token.

While you are signed in, vibeEmu sends the following information to RetroAchievements.

- A hash of each game you open to identify it.
- Game activity, including Rich Presence, achievement unlocks and any leaderboard scores you submit.
- Your operating system and emulator version.

vibeEmu does not send your ROM files or their file paths to RetroAchievements.
The player requests badge images from RetroAchievements without sending your login details with the image request.

If you lose your connection, the player keeps pending submissions in memory and retries them while the game is open.
Closing the game or signing out discards pending submissions. Signing out does not delete records already on RetroAchievements.

See the [RetroAchievements Privacy Policy](https://retroachievements.org/terms).

## Network play

The network link cable and Four Player Adapter exchange game data directly between connected devices.
This data may include player names and trades.

These connections are unencrypted. Use them only on trusted networks.

## Mobile Adapter GB

When you enable Mobile Adapter GB, compatible games can communicate with other players, DNS servers, relay servers and online services.

The information exchanged depends on the game and the services you use.
Each service is responsible for its own privacy practices.

## Crash reports

The desktop application saves crash reports locally. They stay on your device until you or your operating system delete them.
These reports may contain system information, file paths and diagnostic information.

vibeEmu does not automatically submit crash reports.
Review them before sharing them in a public bug report.

## Website

The vibeEmu website uses GitHub Pages. GitHub records visitor IP addresses for security purposes.
The download page also requests release information from GitHub.

The website does not use advertising or third-party analytics.

See [GitHub Pages data collection](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages#data-collection).

## Contact

For questions about this policy, contact [vulcandth@gmail.com](mailto:vulcandth@gmail.com).
