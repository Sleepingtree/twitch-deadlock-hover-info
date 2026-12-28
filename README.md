# Deadlock hover info for Twitch

Viewers of a Deadlock stream hover an item or skill in the streamer's HUD, right in the Twitch player, and
see what it does. Viewers install nothing.

![A tooltip over an item in the streamer's HUD](store/screenshot-1-item.png)

**Still being tested.** The Twitch extension isn't released yet, so for now this only works on
Sleepingtree's channel.

## For streamers

You'll need two things: the extension on your channel (once Twitch has approved it), and a small Windows
app that sees which hero and items you have.

1. Download `Deadlock-Tooltips-Setup.exe` from
   [Releases](https://github.com/Sleepingtree/twitch-deadlock-hover-info/releases) and open it. Windows may warn that it doesn't know the app: "More info", then "Run anyway".
2. Press **Connect with Twitch**. Twitch opens in your browser and asks whether the app may know who you
   are. There are no keys to make, and it asks for no permissions on your channel.
3. That's all. The app starts with Windows, unless you unticked that, and stays next to the clock. It sleeps until you're live and
   Deadlock is running.

Its icon is gray while you aren't in a game, yellow while viewers can't see your hero's skills (such as when you're not
live yet), and green when it all works. Click it to pause the app, disconnect Twitch, stop it from starting with
Windows or let the window's X quit it.

It updates itself, for example when a game patch changes the icons, but never while you're playing or live. You can
switch that off in its window. It only installs versions signed with a key that isn't kept on GitHub.

So far it has only been tried on Windows 11 with the game at 2560x1440. Screens that aren't 16:9 don't work yet.

### Is it safe to use with the game?

The app takes pictures of the game's window the way OBS does, and compares the icons in your HUD with the
game's. It never opens or changes the game, never sends it any input, and never shows you anything over it.

### What it sends

- **To Twitch:** your hero, your items and where they are on the screen, for your viewers' tooltips. No
  pictures leave your PC.
- **To sleepingtree.tv, about once an hour while you play live:** your Twitch login, to get a pass that lets the
  app message your own channel's viewers. Neither is stored there. See the
  [privacy policy](https://sleepingtree.tv/privacy).
- **To GitHub, about once a day:** a look at whether there's a newer version of the app.

Your login is kept encrypted on your PC.

### Removing it

Right-click its icon next to the clock and choose **Quit**. Then uninstall **Deadlock Tooltips** in Windows'
Settings, under Apps. That also deletes its settings and your login.

You can also take away its access under
[Connections](https://www.twitch.tv/settings/connections) in Twitch's settings.

## For developers

| Folder | What it is |
|---|---|
| `extension/` | The overlay in the viewer's Twitch player (React, Bun) |
| `detector/` | Reads the hero and items from a picture of the game (Rust) |
| `app/` | The Windows app: login, tray icon and sending (Rust) |
| `data/` | What the tooltips say |

You need Windows, [Bun](https://bun.sh) and [Rust](https://rustup.rs).

```sh
cd extension
bun install
bun run fetch:icons   # the game's pictures, which aren't in this repo
bun test

cd ../detector && cargo test

cd ../app && cargo test
TOOLTIPS_OFFLINE=1 cargo run   # Git Bash; also works while you're not live
```

The installer is `app/installer.iss`, for [Inno Setup](https://jrsoftware.org/isinfo.php) 6.
`CLAUDE.md` explains how it all works.

## Credits and license

The code is under the [MIT license](LICENSE). That doesn't cover Deadlock's names, texts, icons and
screenshots: those are Valve's. This is a fan project, not affiliated with Valve or Twitch. Game data from
[deadlock-api.com](https://deadlock-api.com).
