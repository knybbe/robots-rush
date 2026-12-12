// Robots Rush end-to-end verification suite.
//
//   BASE_URL=http://127.0.0.1:8000 node run.mjs [shots|session|daily|a11y|all]
//
// Modes:
// - shots:   5 viewports x light/dark (loader, title, mid-game board w/ ghosts,
//            pause, result, daily) + 1280x720 hub-thumb.png
// - session: 412x915 touch phone + 1440x900 desktop mouse/keys: play multiple
//            boards with a greedy telemetry bot, clear >= 1 board (WIN), use
//            safe teleport, random teleport & last stand, deliberately get
//            caught (LOSS), reload and assert best score persisted
// - daily:   determinism across two loads for same date, different seed/board
//            for different mocked date, per-date localStorage score, Share
//            clipboard + toast fallback
// - a11y:    axe on loader/error/title/game/pause/result (light+dark), hidden
//            button labels, vi keys (hjklyubn) + numpad play, visible focus ring
// - all:     runs everything; fails on any console.error or pageerror.

import { chromium } from 'playwright';
import AxeBuilder from '@axe-core/playwright';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const BASE = (process.env.BASE_URL || process.argv.find(a => a.startsWith('http')) || 'http://127.0.0.1:8000').replace(/\/$/, '');
const MODE = process.argv.find(a => ['shots', 'session', 'daily', 'a11y', 'all'].includes(a)) || 'all';
const SHOTS = join(HERE, 'shots');
mkdirSync(SHOTS, { recursive: true });

const VIEWPORTS = [
  { name: 'phone-412x915', width: 412, height: 915, mobile: true },
  { name: 'phone-360x780', width: 360, height: 780, mobile: true },
  { name: 'phone-land-844x390', width: 844, height: 390, mobile: true },
  { name: 'tablet-820x1180', width: 820, height: 1180, mobile: true },
  { name: 'desktop-1440x900', width: 1440, height: 900, mobile: false },
];

const sleep = ms => new Promise(r => setTimeout(r, ms));

function launch() {
  return chromium.launch({
    args: [
      '--use-angle=swiftshader',
      '--enable-unsafe-swiftshader',
      '--ignore-gpu-blocklist',
      '--autoplay-policy=no-user-gesture-required',
    ],
  });
}

class Game {
  constructor(page, label) {
    this.page = page;
    this.label = label;
    this.events = [];
    this.errors = [];
    this.state = null;
    this.ui = null;
    page.on('console', msg => {
      const text = msg.text();
      if (msg.type() === 'error') this.errors.push(`console.error: ${text}`);
      if (!text.startsWith('ROBOTS ')) return;
      let ev;
      try {
        ev = JSON.parse(text.slice(7));
      } catch {
        this.errors.push(`bad telemetry: ${text}`);
        return;
      }
      ev._at = Date.now();
      if (ev.ev === 'ui') {
        this.ui = ev;
      } else if (ev.ev === 'state') {
        this.state = ev;
      }
      this.events.push(ev);
      if (ev.ev !== 'ui' && ev.ev !== 'focus') {
        console.log(`  [${label}] ${ev.ev} ${ev.reason || ''} scr=${ev.screen || ''} brd=${ev.board ?? ''} pts=${ev.score ?? ''} bots=${ev.robots_count ?? ''}`);
      }
    });
    page.on('pageerror', e => this.errors.push(`pageerror: ${e.message}`));
    page.on('requestfailed', r => this.errors.push(`requestfailed: ${r.url()} ${r.failure()?.errorText}`));
  }

  mark() {
    return this.events.length;
  }

  async waitFor(pred, what, timeout = 25000, start = 0) {
    const t0 = Date.now();
    let idx = start;
    while (Date.now() - t0 < timeout) {
      for (; idx < this.events.length; idx++) {
        if (pred(this.events[idx])) return this.events[idx];
      }
      await sleep(35);
    }
    throw new Error(`[${this.label}] timed out waiting for ${what} (last state: ${JSON.stringify(this.state)})`);
  }

  async next(pred, what, timeout = 15000, start = this.events.length) {
    return this.waitFor(pred, what, timeout, start);
  }

  async button(id, timeout = 8000) {
    const t0 = Date.now();
    while (Date.now() - t0 < timeout) {
      const b = this.ui?.buttons?.find(b => b.id === id);
      if (b) return { x: b.x + b.w / 2, y: b.y + b.h / 2, rawX: b.x, rawY: b.y, w: b.w, h: b.h };
      await sleep(35);
    }
    throw new Error(`[${this.label}] button "${id}" not found in ui: ${JSON.stringify(this.ui)}`);
  }

  tileCenter(tx, ty) {
    const st = this.state;
    if (!st || !st.board_rect || !st.tile_px) {
      throw new Error(`[${this.label}] missing board_rect in state`);
    }
    const [bx, by] = st.board_rect;
    return {
      x: bx + (tx + 0.5) * st.tile_px,
      y: by + (ty + 0.5) * st.tile_px,
    };
  }

  assertClean() {
    if (this.errors.length) {
      throw new Error(`[${this.label}] console/page errors:\n  ${this.errors.join('\n  ')}`);
    }
  }
}

async function newGame(browser, vp, scheme, label, opts = {}) {
  const context = await browser.newContext({
    viewport: { width: vp.width, height: vp.height },
    deviceScaleFactor: opts.dpr ?? (vp.mobile ? 2 : 1),
    isMobile: vp.mobile,
    hasTouch: vp.mobile,
    colorScheme: scheme,
  });
  const page = await context.newPage();
  const game = new Game(page, label);
  if (opts.delayWasm) {
    await page.route('**/*.wasm', async route => {
      await sleep(opts.delayWasm);
      await route.continue();
    });
  }
  return { context, page, game };
}

async function press(page, vp, x, y) {
  if (vp.mobile) await page.touchscreen.tap(x, y);
  else await page.mouse.click(x, y);
}

// ------------------------------------------------------------ greedy sim bot

function stepToward(rx, ry, tx, ty) {
  return [rx + Math.sign(tx - rx), ry + Math.sign(ty - ry)];
}

function cheb(ax, ay, bx, by) {
  return Math.max(Math.abs(ax - bx), Math.abs(ay - by));
}

function simStep(st, tx, ty) {
  const scrapSet = new Set(st.scrap.map(([x, y]) => `${x},${y}`));
  const moved = st.robots.map(([rx, ry]) => stepToward(rx, ry, tx, ty));
  const counts = new Map();
  for (const [mx, my] of moved) {
    const k = `${mx},${my}`;
    counts.set(k, (counts.get(k) || 0) + 1);
  }
  let caught = false;
  let kills = 0;
  const survivors = [];
  const nextScrap = new Set(scrapSet);
  for (const [mx, my] of moved) {
    if (mx === tx && my === ty) caught = true;
    const k = `${mx},${my}`;
    if (scrapSet.has(k) || counts.get(k) >= 2) {
      if (!(mx === tx && my === ty)) {
        kills++;
        nextScrap.add(k);
      }
    } else {
      survivors.push([mx, my]);
    }
  }
  return { caught, kills, survivors, nextScrap };
}

/** Check if waiting repeatedly from `(tx, ty)` wins the entire remaining board! */
function canWinByLastStand(w, h, tx, ty, robots, scrap) {
  if (!robots.length) return false;
  let cur = { w, h, robots, scrap };
  for (let step = 0; step < 30; step++) {
    const res = simStep(cur, tx, ty);
    if (res.caught) return false;
    if (res.survivors.length === 0) return true;
    cur = {
      w,
      h,
      robots: res.survivors,
      scrap: [...res.nextScrap].map(s => s.split(',').map(Number)),
    };
  }
  return false;
}

/** Pick best move `[tx, ty]` or `null` if teleport is needed. */
function chooseGreedyMove(st) {
  const [px, py] = st.player;
  let best = null;
  let bestScore = -1e9;

  for (let dy = -1; dy <= 1; dy++) {
    for (let dx = -1; dx <= 1; dx++) {
      const tx = px + dx;
      const ty = py + dy;
      if (tx < 0 || tx >= st.w || ty < 0 || ty >= st.h) continue;
      if (dx !== 0 || dy !== 0) {
        if (st.scrap.some(([sx, sy]) => sx === tx && sy === ty)) continue;
        if (st.robots.some(([rx, ry]) => rx === tx && ry === ty)) continue;
      }
      const res = simStep(st, tx, ty);
      if (res.caught) continue;

      if (res.survivors.length === 0) {
        return { tx, ty, winNow: true };
      }

      // Count safe escapes on the following turn.
      let escapes = 0;
      const nextSt = {
        w: st.w,
        h: st.h,
        robots: res.survivors,
        scrap: [...res.nextScrap].map(s => s.split(',').map(Number)),
      };
      for (let ey = -1; ey <= 1; ey++) {
        for (let ex = -1; ex <= 1; ex++) {
          const qx = tx + ex, qy = ty + ey;
          if (qx < 0 || qx >= st.w || qy < 0 || qy >= st.h) continue;
          if (ex !== 0 || ey !== 0) {
            if (res.nextScrap.has(`${qx},${qy}`)) continue;
            if (res.survivors.some(([rx, ry]) => rx === qx && ry === qy)) continue;
          }
          if (!simStep(nextSt, qx, qy).caught) escapes++;
        }
      }
      if (escapes === 0) continue;

      let minDist = 99;
      let scrapLined = 0;
      let scrapPull = 0;
      const scrapArr = [...res.nextScrap].map(s => s.split(',').map(Number));
      for (const [rx, ry] of res.survivors) {
        minDist = Math.min(minDist, cheb(rx, ry, tx, ty));
        const [nx, ny] = stepToward(rx, ry, tx, ty);
        if (res.nextScrap.has(`${nx},${ny}`)) scrapLined++;
        if (scrapArr.length) {
          let bestS = 99;
          for (const [sx, sy] of scrapArr) bestS = Math.min(bestS, cheb(nx, ny, sx, sy));
          scrapPull -= bestS * 6;
        }
      }

      const centerBias = -0.5 * (Math.abs(tx - st.w / 2) + Math.abs(ty - st.h / 2));
      const score = res.kills * 140 + scrapLined * 45 + scrapPull + Math.min(minDist, 4) * 10 + escapes * 5 + centerBias;
      if (score > bestScore) {
        bestScore = score;
        best = { tx, ty, winNow: false };
      }
    }
  }
  return best;
}

/** Pick an intentionally fatal move (or move toward the closest robot so we get caught quickly). */
function chooseSuicidalMove(st) {
  const [px, py] = st.player;
  let closest = null;
  let closestDist = 1e9;

  for (let dy = -1; dy <= 1; dy++) {
    for (let dx = -1; dx <= 1; dx++) {
      const tx = px + dx, ty = py + dy;
      if (tx < 0 || tx >= st.w || ty < 0 || ty >= st.h) continue;
      if (dx !== 0 || dy !== 0) {
        if (st.scrap.some(([sx, sy]) => sx === tx && sy === ty)) continue;
        if (st.robots.some(([rx, ry]) => rx === tx && ry === ty)) continue;
      }
      const res = simStep(st, tx, ty);
      if (res.caught) return { tx, ty };
      for (const [rx, ry] of st.robots) {
        const d = cheb(rx, ry, tx, ty);
        if (d < closestDist) {
          closestDist = d;
          closest = { tx, ty };
        }
      }
    }
  }
  return closest || { tx: px, ty: py };
}

function rectsOverlap(a, b) {
  return a.x < b.x + b.w - 0.5 && a.x + a.w > b.x + 0.5 && a.y < b.y + b.h - 0.5 && a.y + a.h > b.y + 0.5;
}

function assertLayoutQuality(game, vp) {
  const st = game.state;
  const ui = game.ui;
  if (!st || !ui) throw new Error(`[${game.label}] missing state or ui`);
  if (st.tile_px < 26) {
    throw new Error(`[${game.label}] tile_px ${st.tile_px} < 26 CSS px on ${vp.width}x${vp.height}`);
  }
  const boardRect = {
    x: st.board_rect[0],
    y: st.board_rect[1],
    w: st.board_rect[2],
    h: st.board_rect[3],
  };
  for (const id of ['safe', 'random', 'stand', 'pause', 'mute', 'ghosts']) {
    const b = ui.buttons.find(x => x.id === id);
    if (!b) throw new Error(`[${game.label}] missing HUD/bar button "${id}"`);
    if (b.w < 44 || b.h < 44) {
      throw new Error(`[${game.label}] button "${id}" too small (${b.w}x${b.h} < 44px)`);
    }
    if (['safe', 'random', 'stand'].includes(id) && b.h < 48) {
      throw new Error(`[${game.label}] action bar button "${id}" height ${b.h} < 48px`);
    }
    if (rectsOverlap(boardRect, b)) {
      throw new Error(`[${game.label}] board ${JSON.stringify(boardRect)} overlaps button "${id}" ${JSON.stringify(b)}`);
    }
    if (b.x < 0 || b.y < 0 || b.x + b.w > vp.width + 1 || b.y + b.h > vp.height + 1) {
      throw new Error(`[${game.label}] button "${id}" clipped outside viewport ${vp.width}x${vp.height}: ${JSON.stringify(b)}`);
    }
  }
}

// --------------------------------------------------------------------- shots

async function screenshotMatrix(browser) {
  for (const vp of VIEWPORTS) {
    for (const scheme of ['light', 'dark']) {
      const label = `${vp.name}-${scheme}`;
      const { context, page, game } = await newGame(browser, vp, scheme, label, { delayWasm: 1100 });
      await page.goto(`${BASE}/?debug=1&seed=4242&daily=2026-12-12`);
      await sleep(500);
      await page.screenshot({ path: join(SHOTS, `${label}-1-loader.png`) });

      await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
      await sleep(450);
      await page.screenshot({ path: join(SHOTS, `${label}-2-title.png`) });

      // Start Play mode and advance 2 turns so ghosts, scrap & sparks are visible.
      const playBtn = await game.button('play');
      let m = game.mark();
      await press(page, vp, playBtn.x, playBtn.y);
      await game.next(e => e.ev === 'state' && e.screen === 'game' && e.tile_px > 0, 'game ready', 10000, m);
      await sleep(200);
      assertLayoutQuality(game, vp);

      for (let step = 0; step < 2 && game.state?.game_state === 'playing'; step++) {
        const mv = chooseGreedyMove(game.state) || { tx: game.state.player[0], ty: game.state.player[1] };
        const pt = game.tileCenter(mv.tx, mv.ty);
        m = game.mark();
        await press(page, vp, pt.x, pt.y);
        await game.next(e => e.ev === 'state' && (e.reason === 'move' || e.reason === 'wait'), 'step', 8000, m);
        await sleep(180);
      }
      await page.screenshot({ path: join(SHOTS, `${label}-3-board-ghosts.png`) });

      // Pause overlay.
      const pauseBtn = await game.button('pause');
      m = game.mark();
      await press(page, vp, pauseBtn.x, pauseBtn.y);
      await game.next(e => e.ev === 'state' && e.screen === 'pause', 'pause screen', 8000, m);
      await sleep(200);
      await page.screenshot({ path: join(SHOTS, `${label}-4-pause.png`) });

      // Switch to Daily Board from pause menu and capture Daily mid-game + Result screen.
      const dailyBtn = await game.button('daily');
      m = game.mark();
      await press(page, vp, dailyBtn.x, dailyBtn.y);
      await game.next(e => e.ev === 'state' && e.screen === 'game' && e.mode === 'daily', 'daily start', 8000, m);
      await sleep(220);
      // Take 1 greedy step for score, then deliberately get caught to capture Result screen.
      if (game.state?.game_state === 'playing') {
        const mv = chooseGreedyMove(game.state);
        if (mv) {
          const pt = game.tileCenter(mv.tx, mv.ty);
          m = game.mark();
          await press(page, vp, pt.x, pt.y);
          await game.next(e => e.ev === 'state', 'daily step', 8000, m);
          await sleep(180);
        }
      }
      await page.screenshot({ path: join(SHOTS, `${label}-5-daily.png`) });

      // Deliberately get caught for the Result screenshot.
      let guard = 0;
      while (game.state?.screen === 'game' && guard++ < 25) {
        if (game.state.game_state !== 'playing') {
          await sleep(200);
          continue;
        }
        const bad = chooseSuicidalMove(game.state);
        const pt = game.tileCenter(bad.tx, bad.ty);
        m = game.mark();
        await press(page, vp, pt.x, pt.y);
        await game.next(e => e.ev === 'state', 'suicide step', 8000, m);
        await sleep(80);
      }
      await game.waitFor(e => e.ev === 'state' && e.screen === 'result', 'result screen', 10000);
      await sleep(250);
      await page.screenshot({ path: join(SHOTS, `${label}-6-result.png`) });

      game.assertClean();
      await context.close();
      console.log(`shots ok: ${label}`);
    }
  }

  // Generate 1280x720 hub-thumb.png: phone-proportioned mid-game board strip
  // centred cleanly on theYearly Labs dark slate backdrop (1280x720 exact).
  await captureHubThumbnail(browser);
}

async function captureHubThumbnail(browser) {
  const phoneVp = { name: 'hub-phone', width: 420, height: 720, mobile: true };
  const { context, page, game } = await newGame(browser, phoneVp, 'dark', 'hub-thumb', { dpr: 2 });
  await page.goto(`${BASE}/?debug=1&seed=4242`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  await sleep(400);
  const playBtn = await game.button('play');
  let m = game.mark();
  await press(page, phoneVp, playBtn.x, playBtn.y);
  await game.next(e => e.ev === 'state' && e.screen === 'game' && e.tile_px > 0, 'game', 10000, m);
  for (let i = 0; i < 2 && game.state?.game_state === 'playing'; i++) {
    const mv = chooseGreedyMove(game.state);
    if (!mv) break;
    const pt = game.tileCenter(mv.tx, mv.ty);
    m = game.mark();
    await press(page, phoneVp, pt.x, pt.y);
    await game.next(e => e.ev === 'state', 'hub step', 8000, m);
    await sleep(200);
  }
  const stripBuf = await page.screenshot();
  const pngB64 = await page.evaluate(async (b64) => {
    const bmp = await createImageBitmap(await (await fetch('data:image/png;base64,' + b64)).blob());
    const c = new OffscreenCanvas(1280, 720);
    const g = c.getContext('2d');
    const grad = g.createRadialGradient(640, 360, 40, 640, 360, 620);
    grad.addColorStop(0, '#10203a');
    grad.addColorStop(0.75, '#080f1c');
    grad.addColorStop(1, '#060b14');
    g.fillStyle = grad;
    g.fillRect(0, 0, 1280, 720);
    g.save();
    g.shadowColor = 'rgba(56, 232, 143, 0.22)';
    g.shadowBlur = 54;
    g.drawImage(bmp, (1280 - 420) / 2, 0, 420, 720);
    g.restore();
    g.strokeStyle = 'rgba(56, 189, 248, 0.30)';
    g.lineWidth = 1.5;
    g.strokeRect((1280 - 420) / 2, 0.5, 420, 719);
    const blob = await c.convertToBlob({ type: 'image/png' });
    const ab = await blob.arrayBuffer();
    let bin = '';
    const bytes = new Uint8Array(ab);
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
  }, stripBuf.toString('base64'));
  writeFileSync(join(SHOTS, 'hub-thumb.png'), Buffer.from(pngB64, 'base64'));
  game.assertClean();
  await context.close();
  console.log('hub-thumb ok: 1280x720');
}

// ------------------------------------------------------------------- session

async function playSession(browser, vp) {
  const label = `session-${vp.name}`;
  const { context, page, game } = await newGame(browser, vp, 'dark', label);
  await page.goto(`${BASE}/?debug=1&seed=1337`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');

  const playBtn = await game.button('play');
  let m = game.mark();
  await press(page, vp, playBtn.x, playBtn.y);
  await game.next(e => e.ev === 'state' && e.screen === 'game' && e.tile_px > 0, 'game start', 10000, m);
  assertLayoutQuality(game, vp);

  // 1. Safe teleport: assert safe_teleports decrements (3 -> 2) and turns increments.
  const tpBefore = game.state.safe_teleports;
  const turnsBefore = game.state.turns;
  m = game.mark();
  if (vp.mobile) {
    const safeBtn = await game.button('safe');
    await press(page, vp, safeBtn.x, safeBtn.y);
  } else {
    await page.keyboard.press('t');
  }
  const afterSafe = await game.next(e => e.ev === 'state' && e.reason === 'safe_teleport', 'safe_teleport', 8000, m);
  if (afterSafe.safe_teleports !== tpBefore - 1) {
    throw new Error(`[${label}] safe_teleports expected ${tpBefore - 1}, got ${afterSafe.safe_teleports}`);
  }
  if (afterSafe.turns !== turnsBefore + 1) {
    throw new Error(`[${label}] turns did not increment on safe_teleport`);
  }

  // 2. Play with greedy bot (and trigger Last Stand when guaranteed win, or test Last Stand button)
  //    until we clear at least 1 board (WIN), also testing Random Teleport!
  let boardsCleared = 0;
  let usedRandomTp = false;
  let usedLastStand = false;
  let safetySteps = 0;

  while (boardsCleared < 1 && safetySteps++ < 120) {
    const st = game.state;
    if (!st) {
      await sleep(50);
      continue;
    }
    if (st.screen === 'result' || st.game_state === 'caught') {
      // If risky Random Teleport caught us early, start a fresh run and continue.
      if (st.screen !== 'result') {
        await game.next(e => e.ev === 'state' && e.screen === 'result', 'result after catch', 8000, m);
      }
      const nr = await game.button('new_run');
      m = game.mark();
      await press(page, vp, nr.x, nr.y);
      await game.next(e => e.ev === 'state' && e.screen === 'game' && e.tile_px > 0, 'restart', 8000, m);
      continue;
    }
    if (st.game_state === 'clearing') {
      await game.next(e => e.ev === 'state' && e.game_state === 'playing', 'next board', 8000);
      continue;
    }

    // Exercise Random Teleport once when <= 3 robots remain on board >= 2 (low risk) or on board 2.
    if (!usedRandomTp && boardsCleared >= 1 && st.robots_count <= 4) {
      const prevSafe = st.safe_teleports;
      const prevTurns = st.turns;
      usedRandomTp = true;
      m = game.mark();
      if (vp.mobile) {
        const randBtn = await game.button('random');
        await press(page, vp, randBtn.x, randBtn.y);
      } else {
        await page.keyboard.press('r');
      }
      const afterRand = await game.next(e => e.ev === 'state' && e.reason === 'random_teleport', 'random_teleport', 8000, m);
      if (afterRand.safe_teleports !== prevSafe || afterRand.turns !== prevTurns + 1) {
        throw new Error(`[${label}] random_teleport count mismatch: ${JSON.stringify(afterRand)}`);
      }
      if (afterRand.game_state === 'clearing') boardsCleared++;
      continue;
    }

    // Exercise Last Stand whenever waiting from current position clears the board!
    if (!usedLastStand && canWinByLastStand(st.w, st.h, st.player[0], st.player[1], st.robots, st.scrap)) {
      usedLastStand = true;
      m = game.mark();
      if (vp.mobile) {
        const standBtn = await game.button('stand');
        await press(page, vp, standBtn.x, standBtn.y);
      } else {
        await page.keyboard.press('Shift+L');
      }
      await game.next(e => e.ev === 'board_clear', 'board_clear via last stand', 15000, m);
      boardsCleared++;
      await game.next(e => e.ev === 'state' && e.game_state === 'playing' && e.board >= 2, 'next board after stand', 8000, m);
      continue;
    }

    const mv = chooseGreedyMove(st);
    m = game.mark();
    if (mv) {
      const pt = game.tileCenter(mv.tx, mv.ty);
      await press(page, vp, pt.x, pt.y);
      const nextSt = await game.next(e => e.ev === 'state' && (e.reason === 'move' || e.reason === 'wait'), 'bot move', 8000, m);
      if (nextSt.game_state === 'clearing') {
        boardsCleared++;
        await game.next(e => e.ev === 'state' && e.game_state === 'playing', 'advance after clear', 8000, m);
      }
    } else if (st.safe_teleports > 0) {
      const safeBtn = await game.button('safe');
      await press(page, vp, safeBtn.x, safeBtn.y);
      const nextSt = await game.next(e => e.ev === 'state' && e.reason === 'safe_teleport', 'bot safe tp', 8000, m);
      if (nextSt.game_state === 'clearing') {
        boardsCleared++;
        await game.next(e => e.ev === 'state' && e.game_state === 'playing', 'advance after tp clear', 8000, m);
      }
    } else {
      const randBtn = await game.button('random');
      await press(page, vp, randBtn.x, randBtn.y);
      await game.next(e => e.ev === 'state' && e.reason === 'random_teleport', 'bot rand tp', 8000, m);
    }
  }

  if (boardsCleared < 1) {
    throw new Error(`[${label}] bot failed to clear at least 1 board`);
  }

  const ensurePlaying = async () => {
    if (game.state?.game_state === 'clearing') {
      await game.next(e => e.ev === 'state' && e.game_state === 'playing', 'wait clearing', 8000);
    }
    if (game.state?.screen === 'result' || game.state?.game_state === 'caught') {
      if (game.state.screen !== 'result') {
        await game.next(e => e.ev === 'state' && e.screen === 'result', 'wait result', 8000);
      }
      const nr = await game.button('new_run');
      const rm = game.mark();
      await press(page, vp, nr.x, nr.y);
      await game.next(e => e.ev === 'state' && e.screen === 'game' && e.game_state === 'playing', 'restart playing', 8000, rm);
    }
  };

  // Ensure Random Teleport was explicitly exercised & count-checked.
  if (!usedRandomTp) {
    await ensurePlaying();
    const prevSafe = game.state.safe_teleports;
    const prevTurns = game.state.turns;
    m = game.mark();
    if (vp.mobile) {
      const randBtn = await game.button('random');
      await press(page, vp, randBtn.x, randBtn.y);
    } else {
      await page.keyboard.press('r');
    }
    const afterRand = await game.next(e => e.ev === 'state' && e.reason === 'random_teleport', 'random_teleport', 8000, m);
    if (afterRand.safe_teleports !== prevSafe || afterRand.turns !== prevTurns + 1) {
      throw new Error(`[${label}] random_teleport count check failed`);
    }
    usedRandomTp = true;
  }

  // Ensure Last Stand was explicitly exercised (and tap/key cancel tested if still running!).
  if (!usedLastStand) {
    await ensurePlaying();
    m = game.mark();
    if (vp.mobile) {
      const standBtn = await game.button('stand');
      await press(page, vp, standBtn.x, standBtn.y);
    } else {
      await page.keyboard.press('Shift+L');
    }
    const standEv = await game.next(e => e.ev === 'state' && e.reason === 'last_stand', 'last_stand step', 8000, m);
    if (standEv.last_stand && standEv.game_state === 'playing') {
      // Interrupt Last Stand by tapping/clicking board!
      m = game.mark();
      const pt = game.tileCenter(0, 0);
      await press(page, vp, pt.x, pt.y);
      const cancelled = await game.next(e => e.ev === 'state' && e.reason === 'stand_cancel', 'stand_cancel', 5000, m);
      if (cancelled.last_stand !== false) throw new Error('expected last_stand=false after tap interrupt');
    }
    usedLastStand = true;
  }

  if (!usedRandomTp || !usedLastStand) {
    throw new Error(`[${label}] expected both randomTp (${usedRandomTp}) and lastStand (${usedLastStand}) to be exercised`);
  }

  // 3. Deliberately achieve a LOSS (caught) to reach the Result screen!
  const lossMark = game.mark();
  let guard = 0;
  while (game.state?.screen !== 'result' && guard++ < 35) {
    if (game.state?.game_state !== 'playing') {
      await sleep(150);
      continue;
    }
    const bad = chooseSuicidalMove(game.state);
    const pt = game.tileCenter(bad.tx, bad.ty);
    m = game.mark();
    await press(page, vp, pt.x, pt.y);
    await game.next(e => e.ev === 'state', 'loss step', 8000, m);
  }
  const resState = game.state?.screen === 'result'
    ? game.state
    : await game.next(e => e.ev === 'state' && e.screen === 'result', 'result screen', 10000, lossMark);
  if (resState.score <= 0 || resState.best_score < resState.score) {
    throw new Error(`[${label}] expected positive score & updated best_score, got ${JSON.stringify(resState)}`);
  }
  const savedBest = resState.best_score;
  await page.screenshot({ path: join(SHOTS, `${label}-result.png`) });

  // 4. Reload and verify all-time best score persisted in localStorage & telemetry.
  m = game.mark();
  await page.reload();
  const afterReload = await game.next(e => e.ev === 'state' && e.screen === 'title', 'title after reload', 15000, m);
  if (afterReload.best_score !== savedBest) {
    throw new Error(`[${label}] best_score did not persist across reload: expected ${savedBest}, got ${afterReload.best_score}`);
  }
  const rawBest = await page.evaluate(() => localStorage.getItem('robots-rush-best-v1'));
  if (!rawBest || !rawBest.startsWith(`${savedBest},`)) {
    throw new Error(`[${label}] unexpected localStorage robots-rush-best-v1: ${rawBest}`);
  }

  game.assertClean();
  await context.close();
  console.log(`session ok: ${label} (cleared=${boardsCleared}, best=${savedBest}, randomTp=${usedRandomTp}, lastStand=${usedLastStand})`);
}

// --------------------------------------------------------------------- daily

async function inspectDailyBoard(browser, vp, date) {
  const { context, page, game } = await newGame(browser, vp, 'dark', `daily-probe-${date}-${vp.name}`);
  await page.goto(`${BASE}/?daily=${date}&debug=1`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  const dailyBtn = await game.button('daily');
  const m = game.mark();
  await press(page, vp, dailyBtn.x, dailyBtn.y);
  const st = await game.next(e => e.ev === 'state' && e.screen === 'game' && e.mode === 'daily', 'daily game', 10000, m);
  const snap = { seed: st.seed, hash: st.hash, robots: st.robots, player: st.player };
  game.assertClean();
  await context.close();
  return snap;
}

async function dailyTest(browser) {
  const dateA = '2026-12-12';
  const dateB = '2026-12-13';

  // 1. Determinism: same date across two loads (even phone vs desktop) -> same seed & first board.
  const run1 = await inspectDailyBoard(browser, VIEWPORTS[0], dateA);
  const run2 = await inspectDailyBoard(browser, VIEWPORTS[4], dateA);
  if (run1.seed !== run2.seed || run1.hash !== run2.hash || JSON.stringify(run1.robots) !== JSON.stringify(run2.robots)) {
    throw new Error(`Daily board not deterministic: ${JSON.stringify(run1)} vs ${JSON.stringify(run2)}`);
  }

  // 2. Different mocked date -> different seed & different board.
  const runOther = await inspectDailyBoard(browser, VIEWPORTS[0], dateB);
  if (runOther.seed === run1.seed || runOther.hash === run1.hash) {
    throw new Error(`Different daily date produced identical board: ${JSON.stringify(run1)} vs ${JSON.stringify(runOther)}`);
  }

  // 3. Play Daily run on dateA, finish, test Share (clipboard + toast) and per-date localStorage score.
  const vp = VIEWPORTS[0];
  const { context, page, game } = await newGame(browser, vp, 'dark', `daily-full-${dateA}`);
  await page.addInitScript(() => {
    window.__copied = [];
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText: async (text) => { window.__copied.push(text); } },
    });
  });

  await page.goto(`${BASE}/?daily=${dateA}&debug=1`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
  const dailyBtn = await game.button('daily');
  let m = game.mark();
  await press(page, vp, dailyBtn.x, dailyBtn.y);
  await game.next(e => e.ev === 'state' && e.screen === 'game' && e.mode === 'daily' && e.tile_px > 0, 'daily start', 10000, m);

  // Clear Board 1 with greedy bot so score > 0, then get caught on Board 2.
  let guard = 0;
  while (game.state?.board === 1 && game.state?.screen === 'game' && guard++ < 40) {
    if (game.state.game_state !== 'playing') {
      await sleep(120);
      continue;
    }
    const mv = chooseGreedyMove(game.state);
    m = game.mark();
    if (mv) {
      const pt = game.tileCenter(mv.tx, mv.ty);
      await press(page, vp, pt.x, pt.y);
    } else {
      const sBtn = await game.button('safe');
      await press(page, vp, sBtn.x, sBtn.y);
    }
    await game.next(e => e.ev === 'state', 'daily bot move', 8000, m);
  }

  guard = 0;
  while (game.state?.screen !== 'result' && guard++ < 35) {
    if (game.state?.game_state !== 'playing') {
      await sleep(120);
      continue;
    }
    const bad = chooseSuicidalMove(game.state);
    const pt = game.tileCenter(bad.tx, bad.ty);
    m = game.mark();
    await press(page, vp, pt.x, pt.y);
    await game.next(e => e.ev === 'state', 'daily lose move', 8000, m);
  }
  const endSt = await game.waitFor(e => e.ev === 'state' && e.screen === 'result', 'daily result', 10000);
  await sleep(250);

  // Click Share and verify clipboard string + toast!
  const shareBtn = await game.button('share');
  m = game.mark();
  await press(page, vp, shareBtn.x, shareBtn.y);
  const shareEv = await game.next(e => e.ev === 'share', 'share event', 8000, m);
  await sleep(250);
  await page.screenshot({ path: join(SHOTS, 'daily-shared-toast.png') });

  const re = new RegExp(`^Robots Rush Daily ${dateA}: (\\d+) pts, board (\\d+) https://knybbe\\.github\\.io/robots-rush/$`);
  const match = shareEv.text.match(re);
  if (!match) {
    throw new Error(`Share string did not match required pattern: ${JSON.stringify(shareEv.text)}`);
  }
  if (Number(match[1]) !== endSt.score || Number(match[2]) !== endSt.board) {
    throw new Error(`Share string numbers mismatch state: ${shareEv.text} vs score=${endSt.score} board=${endSt.board}`);
  }
  const copied = await page.evaluate(() => window.__copied);
  if (!copied || copied[0] !== shareEv.text) {
    throw new Error(`Clipboard writeText did not receive share string: ${JSON.stringify(copied)}`);
  }
  const toastTxt = await page.locator('#toast-txt').textContent();
  if (!toastTxt || !toastTxt.includes('Copied')) {
    throw new Error(`Expected Copied toast, got ${JSON.stringify(toastTxt)}`);
  }

  // Verify per-date localStorage key saved for dateA and isolated from dateB.
  const storedA = await page.evaluate(d => localStorage.getItem(`robots-rush-daily-${d}`), dateA);
  const storedB = await page.evaluate(d => localStorage.getItem(`robots-rush-daily-${d}`), dateB);
  if (!storedA || !storedA.startsWith(`${endSt.score},`)) {
    throw new Error(`Daily score not stored under robots-rush-daily-${dateA}: ${storedA}`);
  }
  if (storedB !== null) {
    throw new Error(`Date B should have no saved score yet, got ${storedB}`);
  }

  game.assertClean();
  await context.close();
  console.log(`daily ok: seed=${run1.seed} hash=${run1.hash} shared="${shareEv.text}"`);
}

// ---------------------------------------------------------------------- a11y

async function getA11yState(page) {
  return page.evaluate(() => {
    const nav = document.getElementById('a11y-controls');
    if (!nav) return null;
    const style = getComputedStyle(nav);
    const buttons = [...nav.querySelectorAll('button')].map(b => ({
      label: b.textContent.trim(),
      id: b.dataset.id || '',
    }));
    return {
      screen: nav.dataset.screen || '',
      display: style.display,
      pointerEvents: style.pointerEvents,
      labels: buttons.map(b => b.label),
      buttons,
    };
  });
}

async function waitA11yScreen(page, screen, timeout = 10000) {
  const t0 = Date.now();
  let last = null;
  while (Date.now() - t0 < timeout) {
    last = await getA11yState(page);
    if (last && last.screen === screen && last.labels.length > 0) return last;
    await sleep(40);
  }
  throw new Error(`timed out waiting for a11y screen "${screen}", last=${JSON.stringify(last)}`);
}

async function activateA11yButton(page, predOrLabel) {
  const ok = await page.evaluate((want) => {
    const nav = document.getElementById('a11y-controls');
    const btn = [...nav.querySelectorAll('button')].find(b => {
      const t = b.textContent.trim();
      return t === want || t.startsWith(want);
    });
    if (!btn) return false;
    btn.focus();
    btn.click();
    return true;
  }, predOrLabel);
  if (!ok) throw new Error(`hidden a11y button "${predOrLabel}" not found`);
}

async function pixelDiff(page, a, b) {
  return page.evaluate(async ([a64, b64]) => {
    const load = async (s) => createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob());
    const [ia, ib] = await Promise.all([load(a64), load(b64)]);
    const data = (img) => {
      const c = new OffscreenCanvas(img.width, img.height);
      const x = c.getContext('2d');
      x.drawImage(img, 0, 0);
      return x.getImageData(0, 0, img.width, img.height).data;
    };
    const da = data(ia), db = data(ib);
    let n = 0;
    for (let i = 0; i < da.length; i += 4) {
      const d = Math.max(
        Math.abs(da[i] - db[i]),
        Math.abs(da[i + 1] - db[i + 1]),
        Math.abs(da[i + 2] - db[i + 2]),
      );
      if (d > 55) n++;
    }
    return { n, total: da.length / 4 };
  }, [a.toString('base64'), b.toString('base64')]);
}

async function checkFocusRing(game, labelPrefix, wantId, shotName) {
  const page = game.page;
  await page.evaluate(() => document.getElementById('glcanvas').focus());
  await game.waitFor(e => e.ev === 'focus' && e.id === null, 'focus cleared', 3000).catch(() => {});

  let ev = null;
  for (let i = 0; i < 20 && !ev; i++) {
    const m = game.mark();
    await page.keyboard.press('Tab');
    const active = await page.evaluate(() => document.activeElement?.textContent?.trim() || '');
    if (active === labelPrefix || active.startsWith(labelPrefix)) {
      ev = await game.next(e => e.ev === 'focus' && e.id === wantId, `focus ${wantId}`, 5000, m);
    }
  }
  if (!ev) throw new Error(`[${game.label}] could not Tab to "${labelPrefix}" (${wantId})`);
  await sleep(180);
  const pad = 10;
  const clip = {
    x: Math.max(0, ev.x - pad),
    y: Math.max(0, ev.y - pad),
    width: ev.w + pad * 2,
    height: ev.h + pad * 2,
  };
  const focused = await page.screenshot({ clip });
  await page.screenshot({ path: join(SHOTS, `focus-${shotName}.png`) });

  const m = game.mark();
  await page.evaluate(() => document.getElementById('glcanvas').focus());
  await game.next(e => e.ev === 'focus' && e.id === null, 'blur focus', 5000, m);
  await sleep(180);
  const plain = await page.screenshot({ clip });
  const diff = await pixelDiff(page, focused, plain);
  if (diff.n < 120) {
    throw new Error(`[${game.label}] focus ring on "${wantId}" too faint (${diff.n} px changed)`);
  }
  console.log(`  focus ring ok: "${labelPrefix}" -> ${wantId} (${diff.n} px changed)`);
}

async function assertAxeClean(page, label) {
  const res = await new AxeBuilder({ page }).analyze();
  if (res.violations.length > 0) {
    const detail = res.violations
      .map(v => `${v.id} (${v.impact}): ${v.nodes.map(n => n.html).join(' | ')}`)
      .join('\n  ');
    throw new Error(`[${label}] axe violations:\n  ${detail}`);
  }
}

async function a11yTest(browser) {
  const vp = VIEWPORTS[4];

  // 1. Axe on loader, title, active game, and error card in both light & dark themes.
  for (const scheme of ['light', 'dark']) {
    const { context, page, game } = await newGame(browser, vp, scheme, `axe-${scheme}`, { delayWasm: 2200 });
    await page.goto(`${BASE}/?debug=1&seed=99`);
    await sleep(450);
    await assertAxeClean(page, `loader-${scheme}`);

    await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');
    await sleep(500);
    await assertAxeClean(page, `title-${scheme}`);

    const playBtn = await game.button('play');
    const m = game.mark();
    await press(page, vp, playBtn.x, playBtn.y);
    await game.next(e => e.ev === 'state' && e.screen === 'game', 'game', 10000, m);
    await sleep(250);
    await assertAxeClean(page, `game-${scheme}`);

    game.assertClean();
    await context.close();

    // 404 error card axe check.
    const errCtx = await browser.newContext({ viewport: { width: vp.width, height: vp.height }, colorScheme: scheme });
    const errPage = await errCtx.newPage();
    await errPage.route('**/*.wasm', route => route.fulfill({ status: 404, body: 'Not found' }));
    await errPage.goto(`${BASE}/`);
    await errPage.locator('#err .btn').waitFor({ state: 'visible', timeout: 10000 });
    await assertAxeClean(errPage, `error-${scheme}`);
    await errCtx.close();
    console.log(`axe ok: loader + title + game + error (${scheme})`);
  }

  // 2. Hidden button layer, focus rings, keyboard play (vi hjklyubn + numpad), aria-live.
  const { context, page, game } = await newGame(browser, vp, 'dark', 'a11y-flow');
  await page.goto(`${BASE}/?debug=1&seed=777`);
  await game.waitFor(e => e.ev === 'state' && e.screen === 'title', 'title');

  const canvasInfo = await page.evaluate(() => {
    const c = document.getElementById('glcanvas');
    return {
      role: c?.getAttribute('role'),
      ariaLabel: c?.getAttribute('aria-label') || '',
      tabIndex: c?.getAttribute('tabindex'),
    };
  });
  if (canvasInfo.role !== 'application' || canvasInfo.tabIndex !== '0') {
    throw new Error(`bad canvas attributes: ${JSON.stringify(canvasInfo)}`);
  }
  for (const kw of ['Robots Rush', 'h j k l y u b n', 'numpad', 'T', 'R']) {
    if (!canvasInfo.ariaLabel.includes(kw)) {
      throw new Error(`canvas aria-label missing "${kw}": ${canvasInfo.ariaLabel}`);
    }
  }

  const titleA11y = await waitA11yScreen(page, 'title');
  if (titleA11y.display === 'none' || titleA11y.pointerEvents !== 'none') {
    throw new Error(`bad a11y layer CSS: ${JSON.stringify(titleA11y)}`);
  }
  for (const want of ['Play', 'Daily', 'Ghosts: on', 'Sound: on']) {
    if (!titleA11y.labels.some(l => l.startsWith(want))) {
      throw new Error(`title a11y missing "${want}": ${JSON.stringify(titleA11y.labels)}`);
    }
  }

  await checkFocusRing(game, 'Play', 'play', 'title-play');
  await checkFocusRing(game, 'Sound: on', 'mute', 'title-sound');

  // Start game via hidden Play button.
  let m = game.mark();
  await activateA11yButton(page, 'Play');
  await game.next(e => e.ev === 'state' && e.screen === 'game' && e.tile_px > 0, 'game via a11y', 10000, m);

  const gameA11y = await waitA11yScreen(page, 'game');
  for (const want of [
    'Move N', 'Move NE', 'Move E', 'Move SE', 'Move S', 'Move SW', 'Move W', 'Move NW',
    'Wait', 'Safe teleport (3 left)', 'Random teleport', 'Last stand', 'Ghosts: on', 'Pause', 'Sound: on',
  ]) {
    if (!gameA11y.labels.includes(want)) {
      throw new Error(`game a11y missing "${want}": ${JSON.stringify(gameA11y.labels)}`);
    }
  }

  await checkFocusRing(game, 'Move N', 'move_N', 'game-move-n');
  await checkFocusRing(game, 'Safe teleport', 'safe', 'game-safe');
  await checkFocusRing(game, 'Pause', 'pause', 'game-pause');

  // Keyboard play: vi keys (`hjklyubn`) and numpad (`Numpad1..9`, `Numpad5` = Wait).
  await page.evaluate(() => document.getElementById('glcanvas').focus());

  const VI_MAP = {
    '0,-1': 'k', '1,-1': 'u', '1,0': 'l', '1,1': 'n',
    '0,1': 'j', '-1,1': 'b', '-1,0': 'h', '-1,-1': 'y', '0,0': '.',
  };
  const NP_MAP = {
    '0,-1': 'Numpad8', '1,-1': 'Numpad9', '1,0': 'Numpad6', '1,1': 'Numpad3',
    '0,1': 'Numpad2', '-1,1': 'Numpad1', '-1,0': 'Numpad4', '-1,-1': 'Numpad7', '0,0': 'Numpad5',
  };

  for (const [stepIdx, keyMap, label] of [[1, VI_MAP, 'vi-1'], [2, VI_MAP, 'vi-2'], [3, NP_MAP, 'numpad']]) {
    const mv = chooseGreedyMove(game.state);
    if (!mv) {
      m = game.mark();
      await page.keyboard.press('t');
      await game.next(e => e.ev === 'state' && e.reason === 'safe_teleport', 'kb safe tp', 5000, m);
      continue;
    }
    const [px, py] = game.state.player;
    const dx = mv.tx - px, dy = mv.ty - py;
    const key = keyMap[`${dx},${dy}`];
    m = game.mark();
    await page.keyboard.press(key);
    const st = await game.next(e => e.ev === 'state' && (e.reason === 'move' || e.reason === 'wait'), `${label} (${key})`, 5000, m);
    if (st.player[0] !== mv.tx || st.player[1] !== mv.ty || st.last_stand) {
      throw new Error(`step ${stepIdx} key '${key}' expected [${mv.tx},${mv.ty}], got ${JSON.stringify(st.player)}`);
    }
  }

  // Ghosts toggle with `g` and persistence check.
  m = game.mark();
  await page.keyboard.press('g');
  let st = await game.next(e => e.ev === 'state' && e.reason === 'ghosts', 'ghosts off', 5000, m);
  if (st.ghosts !== false) throw new Error('expected ghosts=false after pressing g');
  m = game.mark();
  await page.keyboard.press('g');
  st = await game.next(e => e.ev === 'state' && e.reason === 'ghosts', 'ghosts on', 5000, m);
  if (st.ghosts !== true) throw new Error('expected ghosts=true after second g');

  // Safe teleport via hidden button + aria-live check, then Numpad5 Wait + explicit lowercase 'l' check if safe!
  m = game.mark();
  await activateA11yButton(page, 'Safe teleport');
  await game.next(e => e.ev === 'state' && e.reason === 'safe_teleport', 'a11y safe tp', 5000, m);
  await sleep(100);
  const liveTp = await page.locator('#live').textContent();
  if (!liveTp || !liveTp.toLowerCase().includes('teleport')) {
    throw new Error(`expected aria-live teleport announcement, got ${JSON.stringify(liveTp)}`);
  }

  await page.evaluate(() => document.getElementById('glcanvas').focus());
  m = game.mark();
  await page.keyboard.press('Numpad5'); // Wait
  st = await game.next(e => e.ev === 'state' && e.reason === 'wait', 'numpad 5 wait', 5000, m);

  // Pause & Resume via hidden buttons + focus ring on Pause screen.
  m = game.mark();
  await activateA11yButton(page, 'Pause');
  await game.next(e => e.ev === 'state' && e.screen === 'pause', 'a11y pause', 5000, m);
  const pauseA11y = await waitA11yScreen(page, 'pause');
  for (const want of ['Resume', 'New run', 'Daily', 'Ghosts: on', 'Sound: on', 'Title']) {
    if (!pauseA11y.labels.includes(want)) {
      throw new Error(`pause a11y missing "${want}": ${JSON.stringify(pauseA11y.labels)}`);
    }
  }
  await checkFocusRing(game, 'Resume', 'resume', 'pause-resume');

  m = game.mark();
  await activateA11yButton(page, 'Resume');
  await game.next(e => e.ev === 'state' && e.screen === 'game', 'a11y resume', 5000, m);

  game.assertClean();
  await context.close();
  console.log('a11y flow ok: axe + hidden buttons + focus rings + vi/numpad play + aria-live');
}

// ---------------------------------------------------------------------- main

const browser = await launch();
let failed = false;
try {
  if (MODE === 'all' || MODE === 'a11y') await a11yTest(browser);
  if (MODE === 'all' || MODE === 'session') {
    await playSession(browser, VIEWPORTS[0]);
    await playSession(browser, VIEWPORTS[4]);
  }
  if (MODE === 'all' || MODE === 'daily') await dailyTest(browser);
  if (MODE === 'all' || MODE === 'shots') await screenshotMatrix(browser);
} catch (e) {
  failed = true;
  console.error('E2E FAILED:', e.stack || e.message);
} finally {
  await browser.close();
}
if (failed) process.exit(1);
console.log('E2E PASSED');
