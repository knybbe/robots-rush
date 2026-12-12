# Robots Rush: status (prototype v0.1.0, Preview)

_Updated 2026-12-12._

## Hub-card copy suggestion

> Outsmart a relentless robot swarm on a pocket tactical grid—step, wait, or teleport to lure pursuing bots into explosive scrap-heap pileups. Play quick 3-minute runs or compete on today's deterministic UTC Daily Board with ghost trajectory previews and high-risk 2× Last Stands.

Hub thumbnail (`1280×720`, 2×-supersampled phone arena crop on Yearly Labs dark slate): `shots-010/hub-thumb.png`.

## What works

- **Core BSD `robots` gameplay (`src/sim.rs`)**:
  - Canonical `11×13` portrait-friendly grid (odd×odd symmetric `(5, 6)` center spawn): tiles measure `31 CSS px` on `360×780` portrait phones (`>= 26 px`), `36 px` on `412×915`, `28 px` on `844×390` landscape phones, `73 px` on `820×1180` tablets, and `56 px` on `1440×900` desktops.
  - 8-directional 1-step movement or wait; stepping into `#` scrap heaps or onto robots is blocked without losing a turn; non-adjacent taps flash the 8-neighbor movement ring.
  - Every robot simultaneously steps 1 tile toward the player (cardinal + diagonal Chebyshev chase). Two or more robots landing on the same tile—or any robot walking onto existing scrap—turn into `#` scrap (`10 pts` per robot destroyed). Any robot reaching the player's tile ends the run (`Caught`).
  - **Safe teleport**: starts at `3`, awards `+1` every 3rd cleared board (`3, 6, 9, …`) up to max `5`. Evaluates candidate empty tiles deterministically: prefers tiles that survive the turn with zero adjacent robots afterwards, falling back to non-adjacent-reachable tiles with an escape move, and flagging `unsafe_teleport` only when every tile on the board is covered.
  - **Random teleport**: unlimited, risky jump to any empty tile.
  - **Last Stand**: automated repeated wait at `~6 steps/s` awarding **2× kill points** (`20 pts` per robot destroyed) until all remaining robots are scrap or the player is caught; tapping/clicking anywhere or pressing movement/escape keys cancels immediately.
  - **Ramping multi-board runs**: starts at `8` robots on Board 1, `+4` per cleared board (capped at 40% board density), `+50 pts` per cleared board, with transparent 3-line score breakdown on the Result screen.
- **Play & Daily Board (`src/daily.rs`)**:
  - **Play**: fresh seed each run (or `?seed=N` for deterministic replay).
  - **Daily Board**: UTC calendar date (`YYYY-MM-DD`, overridable via `?daily=YYYY-MM-DD`) hashed via FNV-1a + Murmur3 finalizer into a platform-neutral 32-bit SplitMix PRNG (`SimRng`) driving both spawns and teleport landing choices.
  - Per-date best score stored in `localStorage` (`robots-rush-daily-YYYY-MM-DD`) alongside all-time best (`robots-rush-best-v1`).
  - **Share**: copies `Robots Rush Daily YYYY-MM-DD: <score> pts, board <board> https://knybbe.github.io/robots-rush/` via `navigator.clipboard.writeText` and shows an accessible toast (`Copied!`), falling back to displaying the copyable share text directly in the toast when clipboard access is unavailable.
- **Ghost preview, art & responsive layout (`src/render.rs`, `src/ui.rs`, `src/main.rs`)**:
  - Toggleable Ghost preview (default ON, persisted in `robots-rush-ghosts`, `G` key or HUD/Pause toggle): draws trajectories and hollow ghost bots for "if you stay", gold 4-point collision sparks (`✦`), pulsing corner hazard brackets when waiting is deadly, and corner hazard pips (`×`) on deadly neighbor tiles.
  - Colour is never the sole signal: circular compass-ticked `@` hero beacon, boxy antenna+visor robots, triangular rubble + `#` cross-beam scrap heaps, hollow ghost frames, 4-point star sparks, and corner brackets.
  - Yearly Labs light (`bg hsl(216 100% 97%)`, `primary hsl(201 96% 28%)`) and dark (`bg hsl(223 53% 7%)`, `primary hsl(198 93% 60%)`) themes live-synced with `prefers-color-scheme`; ~120 ms cubic-out step easing, crash spark bursts and subtle screen shake respecting `prefers-reduced-motion`.
  - Responsive layout: top HUD + full-width bottom action bar (`>= 52 px` tall) on portrait/desktop, automatically converting into left HUD + right thumb-column (`>= 48–60 px` buttons) on short landscape viewports (`844×390`) with zero board overlap.
  - First-run 3-line tutorial box on the Title screen (`Tap a tile next to you to move. Tap yourself to wait. Crash robots into each other.`), persisted via `robots-rush-tutorial-seen`.
- **Accessibility & Web shell (`web/index.html`)**:
  - Pure HTML/CSS loader card with animated mini-grid preview, `Preview` pill, load %, WebGL/timeout error card, and `v0.1.0 · <sha>` badge; WASM is fetched only after first paint.
  - `<canvas role="application" tabindex="0">` with comprehensive `aria-label`, visually hidden `<nav id="a11y-controls">` button layer synced from Rust (`Move N/NE/…`, `Wait`, `Safe teleport (n left)`, `Random teleport`, `Last stand`, `Ghosts: on/off`, `Pause`/`Resume`, `New run`, `Daily`, `Share`, `Sound: on/off`), `aria-live="polite"` announcements, and high-contrast canvas focus rings on both buttons and board movement tiles.
  - Fixed logical font sizes `[13, 16, 24, 36]` pre-warmed through `measure_text` at the active `dpi_scale()` so macroquad's glyph atlas never reallocates textures mid-frame on high-DPR mobile screens.

## Bundle sizes

- `site/robots-rush.wasm` (release, `opt-level = "z"`, LTO, `strip = true`; `wasm-opt` not installed on build machine): **459,303 bytes raw (~448.5 KB), 177,309 bytes gzip (~173.2 KB)**.
- `site/mq_js_bundle.js`: **37,407 bytes (~36.5 KB)**.
- `site/index.html`: **15,720 bytes (~15.4 KB)**.

## Verification & test results

- **`cargo test`**: **10 / 10 passed** — cardinal & diagonal robot chase, blocked moves into scrap/robots, multi-robot pileups & multi-turn scrap collision chains, single & double-robot catch detection, tiered safe teleport never landing adjacent-reachable when avoidable (+ impossible-board fallback flag & every-3rd-board refill cap at 5), Daily seed determinism across boards & teleports, Last Stand clear/catch termination & 2× kill scoring, UTC civil-date math, Share string format, and synthesised WAV headers.
- **`cargo clippy`**: **0 warnings** on both native (`--all-targets -- -D warnings`) and `wasm32-unknown-unknown` (`-- -D warnings`).
- **Playwright 1.66 + `@axe-core/playwright` E2E (`tests/e2e/run.mjs all`)**: **PASSED** (0 console errors, 0 page errors, 0 WebGL errors):
  - `a11y`: 0 axe violations (no rules disabled) across loader, title, active game, and 404 error card in both light and dark modes; hidden button layer traversal; 6 pixel-diffed canvas focus ring checks (including board tile `Move N`); keyboard gameplay with vi keys (`hjklyubn`) and numpad (`Numpad1..9`, `Numpad5`); `aria-live` teleport announcement.
  - `session`: `412×915` touch phone and `1440×900` desktop — verified tile size `>= 26 px` and button hit targets `>= 44–48 px` with zero board overlap, exercised Safe teleport, Random teleport, Last Stand, cleared Board 1 (WIN), deliberately got caught on Board 2 (LOSS), and confirmed `best_score` persisted across reload.
  - `daily`: verified identical seed & initial board across separate loads on `?daily=2026-12-12`, distinct seed & board on `?daily=2026-12-13`, per-date `localStorage` isolation, and exact Share string copied to clipboard with visible toast.
  - `shots`: full `5 viewports × light/dark × 6 states` screenshot matrix plus `1280×720` `hub-thumb.png` visually reviewed; curated set committed under `shots-010/`.

## Known weaknesses

- In-canvas typography uses macroquad's built-in pixel-proportioned `ProggyClean` font rather than a vector sans-serif typeface, giving the arena HUD a retro-terminal look that contrasts slightly with the system-UI HTML loader card.
- Ghost preview intentionally shows one-step `"if you stay"` robot destinations plus immediate deadly neighbor pips (`×`), rather than dynamically re-projecting all robot paths on pointer hover/drag.
- `wasm-opt` (Binaryen) is not installed on this local machine (`scripts/build-web.sh` uses it automatically when present, which typically trims another ~15–20% off the raw WASM size).
- Difficulty progression (`8 + 4 × (board - 1)` robots) is tuned via simulation and greedy-bot play; later boards (`Board 7+`) become heavily teleport-dependent and will benefit from human playtest tuning.

## Next ideas (v0.2+)

- Hover / touch-hold preview mode that temporarily shifts ghost trajectories to the highlighted adjacent tile before release.
- Fast-mover ("hunter" `2-step`) or emp-pulse robot variants introduced from Board 5 onward to diversify late-run tactics.
- Daily streak counter and compact emoji turn-by-turn board mini-grid in the Daily Share text.
- Undo-last-move training toggle for non-Daily practice runs.
- Install `binaryen` (`wasm-opt -Oz`) in `.github/workflows/pages.yml` for smaller GitHub Pages deploys.
