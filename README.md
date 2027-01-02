# vibeEmu website

[Visit the site](https://vulcandth.github.io/vibeEmu/) · [Emulator source](https://github.com/vulcandth/vibeEmu/tree/main)

GitHub Pages publishes the `docs/` directory of this independent `gh-pages`
branch. Keep the generated HTML, screenshots and demo in the commit so Pages
can serve them directly. The site shows screenshots. Running a ROM requires
a separate emulator.

## Refresh a guide or screenshot

In a checkout of `main`, use a second worktree for the site. With Python 3.12
and Node 22 available, run the following from the emulator checkout. Install
the Python dependency inside a virtual environment if you prefer.

```sh
git fetch origin gh-pages
git worktree add ../vibeemu-site gh-pages
python -m pip install -r ../vibeemu-site/requirements.txt
python ../vibeemu-site/tools/build.py .
python ../vibeemu-site/tools/check.py .
node --test ../vibeemu-site/tools/downloads.test.js
python -m http.server --bind 127.0.0.1 --directory ../vibeemu-site/docs 8000
```

Visit [the local preview](http://127.0.0.1:8000/). Inspect the changes with
`git -C ../vibeemu-site status` and `git -C ../vibeemu-site diff`. Commit the
reviewed sources and generated output there and push `gh-pages` to publish.
The 404 page uses the production project prefix `/vibeEmu/`.

- Edit the [Privacy policy](policies/privacy.md) and [Code signing policy](policies/code-signing.md)
  in `policies/`. Update the date when a policy changes. The builder publishes
  both pages and links them from the shared footer.
  Keep only the reviewed public OpenPGP export in `policies/vibeEmu-release.asc`.
  Check the full fingerprint before updating the policy and the pinned
  SHA-256 digest in `tools/check.py`.
- Edit Getting started and the Technical manual in `manual/` on this
  branch. Keep chapters in reading order in `tools/manual.py`. Use stable
  section names for deep links. Search uses the rendered headings and text.
- Write a single action per numbered step and put cautions before the
  applicable procedure. Use the same names as the app. The editorial
  checks use the sentence and paragraph limits in
  [ASD-STE100 Issue 9](https://www.asd-ste100.org/assets/files/ASD-STE100_ISSUE9.pdf)
  as review aids. Check technical terms, grammar and meaning by hand.
  The checks also compare CLI flags and model names with the desktop
  argument parser and condition examples with the app's offline help.
- Edit the in-app help, walkthroughs, the author’s note, Cloudrise, icons and emulator screenshots
  on `main`. The builder reads these files from the path you supply. Run the
  builder again after changing them.
- The [Android gallery](https://github.com/vulcandth/vibeEmu/blob/main/docs/ANDROID.md#verify-the-player)
  uses Cloudrise on a disposable virtual device. Refresh the phone screenshots
  with `--docs` and the landscape tablet preview with `--tablet-docs`.
  Give each screenshot its own caption. In galleries listed in `PAIRS`,
  add a joint caption for each pair of adjacent windows that should share
  a slide on wide displays. Super Game Boy borders appear individually
  in Play so the whole 512 × 496 window fits.
- Edit the tour and site copy in `tools/pages.py` and the shared layout in
  `tools/build.py`. The homepage banner uses the same `APP_VERSION` as the
  downloads. Keep its frames at native resolution in `docs/assets/banner-*.png`.
  Adjust the crops in `docs/assets/site.css` for both wide and narrow screens.
  CSS and JavaScript live directly in `docs/assets`. Remove unused images when
  replacing a gallery item. The checker flags orphaned files.
- The Accuracy page reads the ROM section of `TEST_STATUS.md`, verifies
  the counts against the case results and excludes other test categories.
  When a new suite or failing case appears, add a plain-language explanation
  in `tools/accuracy.py` before rebuilding. Keep the original report intact.
- The ROM hacking walkthrough uses the published crate. Run
  `python tools/check_probe.py` from this branch with Cargo on PATH to
  test the exact Rust download against the demo and symbols served here.
  To test before publication, pass `--local-core PATH` to `tools/check_probe.py`
  with the path to the extracted crate.
- After a stable release, update `APP_VERSION` in `tools/pages.py`. Keep
  `PACKAGES` and `CORES` in sync with the release workflows. The static page
  works without JavaScript. On each visit, the Get page also checks the
  100 most recent GitHub releases. A newer stable `app-vX.Y.Z` replaces the
  links only when the entire set and `SHA256SUMS.txt` are available.
  Run `node --test tools/downloads.test.js` after rebuilding the site.

## Credits

The site code, Cloudrise sprites and demo are under the project’s
[MIT license](LICENSE). The banner uses frames captured in vibeEmu v1.0.0
from Pokémon Silver, Wario Land 3 and Tetris. The respective owners retain
rights to the games and their artwork. The Silver replay uses inputs from
[CasualPokePlayer and EZGames69](https://tasvideos.org/6793S).
The Wario Land 3 replay uses inputs from [k80may](https://tasvideos.org/9402S).
The gallery screenshots come from the
[emulator’s review suite](https://github.com/vulcandth/vibeEmu/tree/main/docs/screenshots).

The [original hardware photograph](https://commons.wikimedia.org/wiki/File:Pokemon_Crystal_Mobile_System_GB.webp)
by Luckless Heaven Arcade appears unchanged in `docs/assets/mobile-system-gb.webp`
under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
The cable color illustration is original SVG artwork under the site's MIT license.

DM Sans is bundled locally from
[@fontsource-variable/dm-sans 5.3.1](https://www.npmjs.com/package/@fontsource-variable/dm-sans/v/5.3.1)
under the [SIL Open Font License 1.1](docs/assets/DM-Sans-OFL.txt).


The [Discord](https://icons.getbootstrap.com/icons/discord/) and
[GitHub](https://icons.getbootstrap.com/icons/github/) marks are distributed
with Bootstrap Icons 1.13.1, copyright 2019–2024 The Bootstrap Authors.
See the [MIT license](docs/assets/Bootstrap-Icons-LICENSE.txt).
