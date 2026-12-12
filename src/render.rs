//! Board rendering, geometric glyph art (hero `@`, pursuing robots, `#` scrap
//! heaps, ghost previews, collision sparks, hazard markers) and step/crash FX.

use macroquad::prelude::*;

use crate::sim::{pos, GhostPreview, Pos, Run, RunState, TurnReport};
use crate::ui::{draw_rounded_box, draw_rounded_rect, Theme};

const STEP_DURATION: f32 = 0.12;

struct Spark {
    at: Pos,
    t: f32,
}

struct CrashedAnim {
    from: Pos,
    to: Pos,
    t: f32,
}

#[derive(Default)]
pub struct BoardFx {
    pub step_t: f32,
    sparks: Vec<Spark>,
    crashed: Vec<CrashedAnim>,
    pub tele_ring: Option<(Pos, f32)>,
    pub reject_tile: Option<(Pos, f32)>,
    pub hint_ring_t: f32,
    pub shake: f32,
}

impl BoardFx {
    pub fn new() -> Self {
        BoardFx {
            step_t: 1.0,
            ..Default::default()
        }
    }

    pub fn on_turn(&mut self, rep: &TurnReport, teleported: bool, reduced_motion: bool) {
        self.step_t = if reduced_motion { 1.0 } else { 0.0 };
        if teleported {
            self.tele_ring = Some((rep.player_to, 0.0));
        }
        for &(from, to) in &rep.crashed_bots {
            if !reduced_motion {
                self.crashed.push(CrashedAnim { from, to, t: 0.0 });
            }
        }
        for &c in &rep.crashes {
            self.sparks.push(Spark { at: c, t: 0.0 });
        }
        if !reduced_motion {
            if rep.state == RunState::Caught {
                self.shake = 5.0;
            } else if !rep.crashes.is_empty() {
                self.shake = 3.0;
            }
        }
    }

    pub fn on_reject(&mut self, tile: Option<Pos>, far_tap: bool) {
        if let Some(p) = tile {
            self.reject_tile = Some((p, 0.0));
        }
        if far_tap {
            self.hint_ring_t = 0.30;
        }
    }

    pub fn update(&mut self, dt: f32) {
        if self.step_t < 1.0 {
            self.step_t = (self.step_t + dt / STEP_DURATION).min(1.0);
        }
        for c in &mut self.crashed {
            c.t += dt / STEP_DURATION;
        }
        self.crashed.retain(|c| c.t < 1.0);

        for s in &mut self.sparks {
            s.t += dt;
        }
        self.sparks.retain(|s| s.t < 0.38);

        if let Some((_, t)) = &mut self.tele_ring {
            *t += dt;
            if *t > 0.36 {
                self.tele_ring = None;
            }
        }
        if let Some((_, t)) = &mut self.reject_tile {
            *t += dt;
            if *t > 0.28 {
                self.reject_tile = None;
            }
        }
        if self.hint_ring_t > 0.0 {
            self.hint_ring_t = (self.hint_ring_t - dt).max(0.0);
        }
        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 28.0).max(0.0);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoardLayout {
    pub outer: Rect,
    pub grid: Rect,
    pub tile: f32,
    pub cols: i32,
    pub rows: i32,
}

impl BoardLayout {
    pub fn fit(avail: Rect, cols: i32, rows: i32) -> Self {
        let pad = 6.0;
        let max_w = (avail.w - pad * 2.0).max(cols as f32 * 16.0);
        let max_h = (avail.h - pad * 2.0).max(rows as f32 * 16.0);
        let tile = (max_w / cols as f32).min(max_h / rows as f32).floor().max(16.0);
        let gw = tile * cols as f32;
        let gh = tile * rows as f32;
        let gx = (avail.x + (avail.w - gw) * 0.5).round();
        let gy = (avail.y + (avail.h - gh) * 0.5).round();
        let grid = Rect::new(gx, gy, gw, gh);
        let outer = Rect::new(gx - pad, gy - pad, gw + pad * 2.0, gh + pad * 2.0);
        BoardLayout { outer, grid, tile, cols, rows }
    }

    pub fn tile_rect(&self, p: Pos) -> Rect {
        Rect::new(
            self.grid.x + p.x as f32 * self.tile,
            self.grid.y + p.y as f32 * self.tile,
            self.tile,
            self.tile,
        )
    }

    pub fn tile_center(&self, p: Pos) -> Vec2 {
        let r = self.tile_rect(p);
        vec2(r.x + r.w * 0.5, r.y + r.h * 0.5)
    }

    pub fn screen_to_tile(&self, pt: Vec2) -> Option<Pos> {
        if !self.grid.contains(pt) {
            return None;
        }
        let x = ((pt.x - self.grid.x) / self.tile).floor() as i32;
        let y = ((pt.y - self.grid.y) / self.tile).floor() as i32;
        if x >= 0 && x < self.cols && y >= 0 && y < self.rows {
            Some(pos(x, y))
        } else {
            None
        }
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

pub fn draw_board(
    run: &Run,
    layout: &BoardLayout,
    th: &Theme,
    fx: &BoardFx,
    ghosts: Option<&GhostPreview>,
    hover_tile: Option<Pos>,
    time: f32,
) {
    let shake_off = if fx.shake > 0.01 {
        vec2((time * 62.0).sin() * fx.shake, (time * 49.0).cos() * fx.shake * 0.8)
    } else {
        Vec2::ZERO
    };
    let shifted = BoardLayout {
        outer: Rect::new(layout.outer.x + shake_off.x, layout.outer.y + shake_off.y, layout.outer.w, layout.outer.h),
        grid: Rect::new(layout.grid.x + shake_off.x, layout.grid.y + shake_off.y, layout.grid.w, layout.grid.h),
        ..*layout
    };

    draw_rounded_box(shifted.outer, 14.0, 1.5, th.surface, th.surface_edge);

    let tile = shifted.tile;
    let inset = (tile * 0.055).clamp(1.0, 2.5);
    let rad = (tile * 0.16).clamp(3.0, 7.0);
    let playing = run.state == RunState::Playing;

    // 1. Grid tiles + adjacent move highlights + hazard warnings.
    for y in 0..run.h {
        for x in 0..run.w {
            let p = pos(x, y);
            let cell = shifted.tile_rect(p);
            let inner = Rect::new(cell.x + inset, cell.y + inset, cell.w - inset * 2.0, cell.h - inset * 2.0);
            let is_adj_move = playing && p != run.player && run.can_move_to(p).is_ok();
            let is_hovered = playing && hover_tile == Some(p) && run.can_move_to(p).is_ok();

            let base = if is_hovered {
                th.tile_hover
            } else if is_adj_move {
                th.tile_adj
            } else if (x + y) % 2 == 0 {
                th.tile_a
            } else {
                th.tile_b
            };
            draw_rounded_rect(inner, rad, base);

            if is_adj_move {
                let ring_alpha = if fx.hint_ring_t > 0.0 { 0.9 } else { th.tile_adj_edge.a };
                let edge_col = Color::new(th.tile_adj_edge.r, th.tile_adj_edge.g, th.tile_adj_edge.b, ring_alpha);
                draw_rectangle_lines(inner.x + 0.5, inner.y + 0.5, inner.w - 1.0, inner.h - 1.0, 1.2, edge_col);
            }
            if is_hovered {
                draw_rectangle_lines(inner.x, inner.y, inner.w, inner.h, 2.0, th.primary);
            }

            if let Some((rej_p, t)) = fx.reject_tile {
                if rej_p == p {
                    let a = (1.0 - t / 0.28).clamp(0.0, 1.0) * 0.45;
                    draw_rounded_rect(inner, rad, Color::new(th.danger.r, th.danger.g, th.danger.b, a));
                }
            }
        }
    }

    // 2. Deadly tile indicators & Ghost preview ("if you stay").
    if let Some(gp) = ghosts {
        if gp.player_deadly {
            let cell = shifted.tile_rect(run.player);
            draw_hazard_brackets(cell, tile, th.danger, 0.35 + 0.2 * (time * 6.0).sin().abs());
        }
        for &dn in &gp.deadly_neighbors {
            let cell = shifted.tile_rect(dn);
            // Small hazard cross pip in top-right corner of deadly adjacent tiles (shape + color).
            let px = cell.right() - tile * 0.20;
            let py = cell.y + tile * 0.20;
            let s = (tile * 0.08).max(2.2);
            let c = Color::new(th.danger.r, th.danger.g, th.danger.b, 0.85);
            draw_line(px - s, py - s, px + s, py + s, 1.8, c);
            draw_line(px - s, py + s, px + s, py - s, 1.8, c);
        }

        // Subtle trajectory ticks + hollow ghost robots.
        for &(from, to) in &gp.ghosts {
            let a = shifted.tile_center(from);
            let b = shifted.tile_center(to);
            let dir = (b - a).normalize_or_zero();
            let p0 = a + dir * (tile * 0.30);
            let p1 = b - dir * (tile * 0.26);
            draw_line(p0.x, p0.y, p1.x, p1.y, 1.4, Color::new(th.ghost.r, th.ghost.g, th.ghost.b, 0.35));
            // Skip ghost box directly under an existing scrap pile (collision spark marks it).
            if !run.is_scrap(to) {
                draw_ghost_bot(b, tile, th.ghost);
            }
        }

        // Collision sparks where >= 2 ghosts collide or walk into scrap.
        for &cpos in &gp.collisions {
            let c = shifted.tile_center(cpos);
            draw_spark_star(c, tile * 0.24, th.spark);
        }
    }

    // 3. Static `#` scrap heaps.
    for &sp in &run.scraps {
        draw_scrap_heap(shifted.tile_center(sp), tile, th);
    }

    let step_k = ease_out_cubic(fx.step_t);

    // 4. Sliding bots that crashed this turn (during the 120 ms ease).
    for ca in &fx.crashed {
        let k = ease_out_cubic(ca.t);
        let c = shifted.tile_center(ca.from).lerp(shifted.tile_center(ca.to), k);
        draw_robot(c, tile * (1.0 - 0.25 * k), th);
    }

    // 5. Player hero `@` marker.
    let p_center = shifted
        .tile_center(run.player_prev)
        .lerp(shifted.tile_center(run.player), step_k);
    if let Some((tp, t)) = fx.tele_ring {
        let k = (t / 0.36).clamp(0.0, 1.0);
        let tc = shifted.tile_center(tp);
        draw_circle_lines(
            tc.x,
            tc.y,
            tile * (0.28 + 0.55 * k),
            2.2,
            Color::new(th.primary.r, th.primary.g, th.primary.b, 1.0 - k),
        );
    }
    draw_hero(p_center, tile, th, run.state == RunState::Caught);

    // 6. Pursuing geometric robots.
    for r in &run.robots {
        let rc = shifted.tile_center(r.prev).lerp(shifted.tile_center(r.pos), step_k);
        draw_robot(rc, tile, th);
    }

    // 7. Crash spark bursts.
    for sp in &fx.sparks {
        let k = (sp.t / 0.38).clamp(0.0, 1.0);
        let c = shifted.tile_center(sp.at);
        let alpha = 1.0 - k;
        let col = Color::new(th.spark.r, th.spark.g, th.spark.b, alpha);
        for i in 0..8 {
            let ang = i as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
            let r0 = tile * 0.10 * k;
            let r1 = tile * (0.18 + 0.38 * k);
            let a = c + vec2(ang.cos(), ang.sin()) * r0;
            let b = c + vec2(ang.cos(), ang.sin()) * r1;
            draw_line(a.x, a.y, b.x, b.y, 2.2, col);
        }
    }
}

fn draw_hazard_brackets(cell: Rect, tile: f32, col: Color, fill_alpha: f32) {
    let m = (tile * 0.08).max(2.0);
    let r = Rect::new(cell.x + m, cell.y + m, cell.w - m * 2.0, cell.h - m * 2.0);
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(col.r, col.g, col.b, fill_alpha * 0.32));
    let arm = (tile * 0.24).max(5.0);
    let t = 2.4;
    // 4 corner brackets so danger reads by shape as well as color.
    for (x0, y0, sx, sy) in [
        (r.x, r.y, 1.0, 1.0),
        (r.right(), r.y, -1.0, 1.0),
        (r.x, r.bottom(), 1.0, -1.0),
        (r.right(), r.bottom(), -1.0, -1.0),
    ] {
        draw_line(x0, y0, x0 + sx * arm, y0, t, col);
        draw_line(x0, y0, x0, y0 + sy * arm, t, col);
    }
}

fn draw_hero(c: Vec2, tile: f32, th: &Theme, caught: bool) {
    let r = tile * 0.32;
    let main = if caught { th.danger } else { th.hero };
    draw_circle(c.x, c.y, r * 1.26, th.hero_ring);
    // 4 cardinal compass ticks (distinct silhouette from square robots and `#` scrap).
    let tick_out = r * 1.24;
    let tick_in = r * 0.90;
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        draw_line(
            c.x + dx * tick_in,
            c.y + dy * tick_in,
            c.x + dx * tick_out,
            c.y + dy * tick_out,
            2.0,
            main,
        );
    }
    draw_circle(c.x, c.y, r, main);
    // Crisp `@`-inspired inner ring + off-center tail loop.
    draw_circle_lines(c.x, c.y, r * 0.56, (tile * 0.06).max(1.8), th.hero_core);
    draw_circle(c.x, c.y, r * 0.24, th.hero_core);
    draw_line(c.x + r * 0.22, c.y, c.x + r * 0.54, c.y + r * 0.20, (tile * 0.055).max(1.6), th.hero_core);
}

fn draw_robot(c: Vec2, tile: f32, th: &Theme) {
    let bw = tile * 0.56;
    let bh = tile * 0.48;
    let rx = c.x - bw * 0.5;
    let ry = c.y - bh * 0.44;
    // Antenna
    draw_line(c.x, ry - tile * 0.13, c.x, ry, (tile * 0.06).max(1.5), th.robot);
    draw_circle(c.x, ry - tile * 0.14, (tile * 0.055).max(1.5), th.robot);
    // Treads / feet
    let fw = bw * 0.24;
    let fh = (tile * 0.09).max(2.0);
    draw_rectangle(rx + bw * 0.10, ry + bh - 1.0, fw, fh, th.robot_visor);
    draw_rectangle(rx + bw * 0.66, ry + bh - 1.0, fw, fh, th.robot_visor);
    // Boxy chassis
    draw_rounded_rect(Rect::new(rx, ry, bw, bh), (tile * 0.10).max(2.5), th.robot);
    // Visor band + two bright eyes
    let vh = (bh * 0.36).max(4.0);
    let vy = ry + bh * 0.24;
    draw_rectangle(rx + bw * 0.12, vy, bw * 0.76, vh, th.robot_visor);
    let er = (tile * 0.052).max(1.4);
    let eye_col = Color::new(1.0, 0.96, 0.85, 1.0);
    draw_circle(c.x - bw * 0.17, vy + vh * 0.5, er, eye_col);
    draw_circle(c.x + bw * 0.17, vy + vh * 0.5, er, eye_col);
}

fn draw_ghost_bot(c: Vec2, tile: f32, col: Color) {
    let bw = tile * 0.46;
    let bh = tile * 0.40;
    let r = Rect::new(c.x - bw * 0.5, c.y - bh * 0.5, bw, bh);
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(col.r, col.g, col.b, col.a * 0.26));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, col);
    let er = (tile * 0.045).max(1.2);
    draw_circle(c.x - bw * 0.18, c.y - bh * 0.04, er, col);
    draw_circle(c.x + bw * 0.18, c.y - bh * 0.04, er, col);
}

fn draw_scrap_heap(c: Vec2, tile: f32, th: &Theme) {
    let s = tile * 0.30;
    // Rubble mound silhouette + `#` hash beams (distinct from circular hero and boxy robot).
    draw_triangle(
        vec2(c.x - s * 1.05, c.y + s * 0.85),
        vec2(c.x + s * 1.05, c.y + s * 0.85),
        vec2(c.x, c.y - s * 0.75),
        th.scrap_dark,
    );
    let t = (tile * 0.075).max(2.0);
    let o = s * 0.42;
    // `#` grid bars
    draw_line(c.x - o, c.y - s * 0.85, c.x - o * 0.8, c.y + s * 0.85, t, th.scrap);
    draw_line(c.x + o * 0.8, c.y - s * 0.85, c.x + o, c.y + s * 0.85, t, th.scrap);
    draw_line(c.x - s * 0.9, c.y - o * 0.75, c.x + s * 0.9, c.y - o * 0.55, t, th.scrap);
    draw_line(c.x - s * 0.95, c.y + o * 0.65, c.x + s * 0.95, c.y + o * 0.45, t, th.scrap);
    draw_circle(c.x + o * 0.1, c.y + o * 0.1, (tile * 0.045).max(1.3), th.spark);
}

fn draw_spark_star(c: Vec2, r: f32, col: Color) {
    let inner = r * 0.34;
    for i in 0..4 {
        let a0 = i as f32 * std::f32::consts::FRAC_PI_2;
        let a_prev = a0 - std::f32::consts::FRAC_PI_4;
        let a_next = a0 + std::f32::consts::FRAC_PI_4;
        let tip = c + vec2(a0.cos(), a0.sin()) * r;
        let p1 = c + vec2(a_prev.cos(), a_prev.sin()) * inner;
        let p2 = c + vec2(a_next.cos(), a_next.sin()) * inner;
        draw_triangle(c, p1, tip, col);
        draw_triangle(c, tip, p2, col);
    }
}
