# Robots Rush

A fast, phone-first tactical browser game (v0.1.0, **Preview**) inspired by classic BSD Unix `robots`. Outsmart a relentless swarm of pursuing bots on a `11×13` arena grid: every turn you step or wait, every robot steps one tile straight toward you (diagonals allowed), and any robots that collide—or walk into an existing `#` scrap heap—detonate into new scrap.

Play: https://knybbe.github.io/robots-rush/ (Preview)

- **Play & Daily Board**: jump into a fresh random-seed run at any time, or play today's UTC **Daily Board** where everyone gets the exact same board layouts and deterministic teleport rolls, with per-date best scores and one-tap Share.
- **Ghost preview**: toggleable trajectory overlay (ON by default) showing where robots will step if you hold position, collision sparks (`✦`), and hazard brackets when waiting or stepping onto a neighbor would be fatal.
- **Tactical tools**: limited **Safe teleports** (3 at start, +1 every 3rd cleared board up to 5), unlimited risky **Random teleports**, and **Last Stand** (~6 steps/s automated stand-your-ground for **2× kill points**, tap or press any key to cancel).
- **Light & dark**: follows `prefers-color-scheme` automatically using Yearly Labs light/dark tokens (dark default with phosphor-green hero accent) and respects `prefers-reduced-motion`.

## Scoring

| Event | Points |
| --- | --- |
| Robot scrapped by collision | `10 pts` |
| Last Stand bonus (`2×` total per kill during Last Stand) | `+10 pts` |
| Board cleared (starts at 8 robots, `+4` per board) | `+50 pts` |

Total score = `kills × 10 + last_stand_kills × 10 + boards_cleared × 50`, broken down explicitly on the result screen.

## Controls

| Action | Touch | Mouse | Keyboard |
| --- | --- | --- | --- |
| Move 1 step (8 directions) | Tap an adjacent tile | Click an adjacent tile (hover highlights) | Numpad `1–9` (or `1–9`), vi keys `h j k l y u b n`, Arrows + `Home`/`End`/`PgUp`/`PgDn`, or `W A S D` + `Q E Z C` |
| Wait 1 turn | Tap yourself (`@`) | Click yourself (`@`) | `.`, `5` (numpad or top row), or `Space` |
| Safe teleport | `Safe (n)` button | Click `Safe (n)` | `T` |
| Random teleport | `Random` button | Click `Random` | `R` |
| Last Stand (`2×` kills) | `Last Stand` button (tap anywhere to stop) | Click `Last Stand` (click anywhere to stop) | `Shift+L` (`Esc` or move/wait key to stop) |
| Ghost preview toggle | Ghost button in HUD / Pause | Click `Ghosts: ON/OFF` | `G` |
| Pause / Resume | Pause button (top-left) | Click Pause | `P` or `Esc` |
| Sound toggle | Speaker button (top-right) | Click Speaker | `M` |
| New run | Pause / Result → `New run` | Click `New run` | `Shift+N` in-game (`N` or `Enter` on Title/Result) |

**Keyboard accessibility.** Pressing `Tab` cycles through visually hidden accessible `<button>` controls mirroring the active screen (`Move N/NE/…`, `Wait`, `Safe teleport (n left)`, `Random teleport`, `Last stand`, `Ghosts: on/off`, `Pause`/`Resume`, `New run`, `Daily`, `Share`, `Sound: on/off`), drawing a high-contrast focus ring directly on the matching canvas tile or button.

## Daily Seed & Storage

- **Daily Board seed**: the current UTC calendar date (`YYYY-MM-DD`, computed via proleptic Gregorian civil-date math in Rust or overridden with `?daily=YYYY-MM-DD`) is hashed with FNV-1a + a Murmur3 32-bit finalizer (`"robots-rush-daily-v1:" + date`).
- **Platform-neutral PRNG**: a self-contained 32-bit SplitMix PRNG (`SimRng`) drives all robot spawns across boards and all Safe/Random teleport landing choices, producing bit-for-bit identical sequences on 32-bit WebAssembly and 64-bit native targets for the same seed and player actions.
- **Persistence** (`localStorage`, prefixed `robots-rush-`):
  - `robots-rush-best-v1`: all-time best score and board
  - `robots-rush-daily-YYYY-MM-DD`: best score and board for each UTC date
  - `robots-rush-ghosts`, `robots-rush-muted`, `robots-rush-tutorial-seen`
  - Native builds store the same keys under `~/.local/share/robots-rush/`.
- **Share**: copies `Robots Rush Daily YYYY-MM-DD: <score> pts, board <board> https://knybbe.github.io/robots-rush/` via `navigator.clipboard.writeText`, falling back to a visible copyable text toast if clipboard permissions are unavailable.

## Build & Run

Requires Rust (stable) and the `wasm32-unknown-unknown` target:

```sh
rustup target add wasm32-unknown-unknown
```

### Web

```sh
./scripts/build-web.sh                  # builds release wasm and assembles site/
python3 -m http.server 8000 -d site     # open http://127.0.0.1:8000
```

`site/` is a self-contained static bundle (`index.html`, `mq_js_bundle.js`, `robots-rush.wasm`, `.nojekyll`). If `wasm-opt` is installed, `scripts/build-web.sh` runs `wasm-opt -Oz` automatically.

### Native

```sh
cargo run --release
```

On Linux, native audio requires ALSA headers (`cargo run --release --features native-audio`); the WebAssembly build always includes synthesised audio. Native builds read `ROBOTS_DEBUG=1`, `ROBOTS_DAILY=YYYY-MM-DD`, `ROBOTS_SEED=N`, `ROBOTS_THEME=light` and `ROBOTS_REDUCED_MOTION=1`.

### URL Parameters & Debug Telemetry

- `?daily=YYYY-MM-DD` overrides the UTC date for Daily Board.
- `?seed=N` forces a deterministic integer seed in Play mode.
- `?debug=1` logs machine-readable `ROBOTS {...}` JSON lines to the browser console after every state transition and turn (including `screen`, `mode`, `game_state`, `board`, `score`, `turns`, `seed`, `safe_teleports`, `w`, `h`, `board_rect`, `tile_px`, `player`, `robots[]`, `scrap[]`, button rects and keyboard focus rects).

### Tests

```sh
cargo test                                              # pure simulation, teleports, daily seed, last stand, WAVs
cargo clippy --all-targets -- -D warnings               # native lint check
cargo clippy --target wasm32-unknown-unknown -- -D warnings

cd tests/e2e && npm install
BASE_URL=http://127.0.0.1:8000 node run.mjs all         # or: a11y | session | daily | shots
```

## Credits & Licence

Design and code: Kim Nyberg.

© 2026 Kim Nyberg. All rights reserved. **Robots Rush** is proprietary software; see [LICENSE](LICENSE). Third-party Rust crates (such as `macroquad` and its dependencies under MIT / Apache-2.0) retain their own licences.
