# Standing rules

Keep this file lean and current: only what's still true or still to do, no history.

Every bug fix gets a regression test that fails without the fix.

## Anti-cheat rules (never break these)

- Never open, read, hook or inject into the game's process. Find its window by title; get pictures
  only through Windows Graphics Capture.
- Never send input to the game.
- Never show the player anything during a match. It reads only what's on their own HUD, and only
  viewers get it. No enemy tracking, no advice. (The app's own window and tray icon may name the hero whose
  skills viewers have, on the desktop when the streamer opens it: never over the game.)
- Never modify game files. Reading icons from them is fine.

## Cost: $0

Nothing here may be able to cost money, also if it goes viral. Twitch hosts the overlay, GitHub Releases the
app, and the app asks the server for one small pass an hour.

# Deadlock hover info for Twitch

Viewers hover the items and skills in the streamer's Deadlock HUD and get a tooltip, like
Hearthstone's extension. A Twitch **video overlay extension**, so viewers install nothing.

Deadlock window → `detector/` (Rust, inside `app/`) → Twitch Extension PubSub → `extension/` in each
viewer's player.

- `detector/`: Rust library, pictures in, owned items out. `src/main.rs` tries it on recordings.
- `app/`: the exe streamers run. Messages to viewers must be signed with the extension's secret, which can't be in
  an exe, so the app has none. It logs in with Twitch (PKCE; a Twitch app of client type Public, because the
  extension's own ID needs a secret to renew logins), shows that login to the server about once an hour, and gets a pass
  that's good for an hour and only for its own channel's viewers. It sends with that straight to Twitch, and repeats
  the state every 10 s for viewers who join late. When the server doesn't answer it asks the backup (`SERVERS` in
  `twitch.rs`; `TOOLTIPS_SERVER` uses another one).
  `TOOLTIPS_OFFLINE=1 cargo run` works without being live. `cargo test -- --ignored` tries a real pass, with the
  login the app saved.
  The window only opens by itself while Twitch isn't connected. `service.rs` decides when it sleeps (no game
  window, not live, paused); `ui.rs` + `settings.html` are the tray icon (`tray/`: `store/taskbar.svg` with a dot in the
  status color) and window. Its settings and the encrypted
  login are in `%LOCALAPPDATA%\Deadlock Tooltips`.
  `installer.iss` (Inno Setup, for the user only) puts it in `%LOCALAPPDATA%\Programs`, asks about starting with Windows
  and a desktop shortcut,
  and the uninstaller also deletes the login. The app itself never copies itself anywhere, and only its switch touches the
  startup entry: an unsigned exe that does those by itself gets quarantined by Windows Defender.
  `.cargo/config.toml` puts Microsoft's runtime in the exe; Cargo only reads it when run from `app/`.
  It updates itself (`update.rs`, `install.rs`): once a day it looks at the newest release's `update.txt`, and only
  installs an exe that this signs. Never during a game or a stream, nor with the window open; if the new version doesn't say
  that it started, the old one goes back. Test builds only tell. The key is `UPDATE_SIGNING_KEY` in the
  gitignored `.env`: never on GitHub, nor in the workflow. The addresses, the files' names and the key's public half
  are in every app out there: keep them.
- A release: the new version in `app/Cargo.toml` (and `Cargo.lock`: `cargo check`), commit, push, then `bun release.ts` in
  `app/` (needs `gh`, logged in). It pushes the tag (`v0.1.0`), waits for the draft that the build makes, signs its
  `update.exe` (the app without its installer) here with `sign.ts`, adds `update.txt` and asks before publishing, which
  updates everybody's app. Without `update.txt` nobody's app updates.
- `.github/workflows/build.yml`: all the checks and the exe, on pull requests, by hand, and on a version tag, which
  also drafts a release. No secrets in it. Its Bun and Rust versions are pinned.
- `extension/`: React + Bun, no Vite. Run `bun run …` here. Bun only, no npm.
- `data/`: `snapshot.json` (tooltips; committed) and `icons/` + `heroes/` (Valve's art; gitignored; `heroes/` is only for the app's window), all from
  `bun run fetch:data` (deadlock-api.com, plus the installed game's text files for what it lacks, such as new event items' names:
  `scripts/game-text.ts`; `DEADLOCK_DIR` in `extension/.env` when it isn't in Steam's own folder). Rerun after a game patch, then `cargo run --release -- pack` in `detector/`
  (`fingerprints.bin`, committed: what the app carries instead of the icons; a test fails when it's old) and `bun test`: it lists skills without text. The detector tests need the icons.
  `bun run fetch:icons` gets only the pictures, for the committed snapshot: for a fresh clone or GitHub's build,
  which have no game installed.
- `data/state.sample.json`: the message between the two halves; both test against it
  (`detector/src/tracker.rs`, `extension/src/state.ts`).

## Commands

- `extension/`, all on http://127.0.0.1:3006 without Twitch:
  - `bun run dev`: a made-up build over a still frame (`?layout=shop`, `?layout=loading`;
    `detector/frames/{match,shop,loading}.png`)
  - `bun run replay "<recording>.mkv" <from second> <seconds>`: the detector on a piece of a
    recording, at `/replay`
  - `/config` in all of these: the setup page
  - `bun run live`: the detector on the running game, at `/live`. `DEADLOCK_TITLE=<window title>` watches
    another window (such as an ffplay one) instead.
- `extension/`: `bun run build` (→ `extension.zip` for Twitch), `bun run build:demo` (→
  `extension-demo.zip`: a made-up build, to try on Twitch without the detector), `bun test`, `bun run lint`.
- `detector/`: `cargo test`, `cargo clippy --all-targets`, and
  `cargo run --release -- check "<recording>" --from 300 --to 3000 --every 60 --sheet out.png` (prints
  every reading with its scores; the sheet shows each slot over its match, to check by eye).

## Detector

- The item grid is 2x6 at the bottom left, 72 px slots every 82 px at 2560x1440, in two positions
  (match / shop open): `layout.rs`. The skill bar has four (each of those, with or without a seasonal
  event's frames, which spread it out): `skills.rs`. `extension/src/hud.ts` repeats these positions. Only
  16:9 has been measured.
- Items: colour correlation against the shop icons, whole or per pie slice (cooldowns darken a slice),
  inside a circle (active items are round) and without the tier flag's corner.
- Hero: the four skill icons' shapes together, dark on white or white on dark. Silver has two sets (human
  and wolf, `alternate` in the data and the state), the only hero with a second set; the tooltip shows both,
  the current form first.
- Skills that can't be made out (cooldowns, locked) keep the last hero until the match is over (no HUD for
  a minute). No skill bar at all (dead, free camera) shows only the items; the discs' edges tell the two
  apart (`DISCS`).
- The loading screen (`Screen::Loading`, the bar `loading`) is only looked for when there's no HUD: its second page
  ("Joining the fight as...") has the player's hero and four skills, always in the same place. The first page has
  only the players' names and ranks, so the other heroes can't be known there. Its hero isn't kept for the match: they can
  still be swapped before it starts.
- Thresholds (`SURE`, `LEAD`, `EVENT_*`, `DISCS`) come from two whole streams (2026-12-11 and 12-22).
- While the player is dead, the HUD and so the reading are the spectated teammate's: that's wanted.
- Seasonal event items have four small slots right of the grid, one per tier (`event_slot`, `eventBox`); a
  slot is only compared with the event's items of its tier, the grid only with the others. The state has
  them in `event`. They're known by `/seasonal/<event>/` in their icon's address.
- `capture.rs` finds the window by title; never use windows-capture's `process_name` (it opens the process).

## Extension

- Twitch review: helper script first, readable JS (so no minifying), no injected HTML (descriptions are
  stored as text runs, `richText.ts`), no clickable elements in the top max(90px, 12vh), bottom 80px or
  right 80px. The HUD's icons are partly in that bottom strip, where the player controls take the mouse. So a
  larger copy of the items or skills opens above the controls when the mouse comes near them (`enlarged` in
  `hud.ts`), and stays 3 s once the mouse is on the controls. The "Build" button shows everything too.
- `config.html` is the setup page for streamers: where to get the app, and whether its messages arrive. Twitch's rules
  allow asking streamers (never viewers) to install something, but not Twitch's name in the page's text.
- Pages keep Twitch's default names: `video_overlay.html`, `config.html` and `panel.html`. The panel is still a
  placeholder; Twitch rejects types without real function, so build it or untick Panel before review.
- Messages: at most 5 KB, 100 a minute per channel.
- The zones go 35 s after the last message (`fading`), so an app that stops leaves no old build.

## To do

- The listing's images are in `store/` (the icons' and discovery image's sources are the SVGs).
- Not confirmed on stream yet: does the larger copy open and stay under Twitch's own controls, and is
  `hlsLatencyBroadcaster` close enough?
- Sticky Bomb's tooltip has two "Sticky Bomb Damage" rows (+1.0% and +2.5%) with nothing to tell them apart.
