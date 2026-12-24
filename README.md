# Deadlock hover info for Twitch

A Twitch video overlay for Deadlock streams: hover an item or skill in the streamer's HUD to see what
it does. Not affiliated with Valve. Game data from [deadlock-api.com](https://deadlock-api.com).

Early days: the detector reads the hero and items from recordings or a live window and drives the
overlay locally. Nothing is sent to Twitch yet.

## Setup

Needs [Bun](https://bun.sh), [Rust](https://rustup.rs) and ffmpeg.

```sh
cd extension
bun install
bun run fetch:data   # item data and icons
bun run dev          # overlay preview on http://127.0.0.1:3006
```

`CLAUDE.md` explains how it all works.
