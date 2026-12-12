//! Screen-space UI helpers, fixed glyph atlas, rounded geometry, Yearly Labs
//! light/dark palettes, buttons, icons and visible keyboard focus ring.

use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub struct Theme {
    pub light: bool,
    pub bg: Color,
    pub surface: Color,
    pub surface_edge: Color,
    pub tile_a: Color,
    pub tile_b: Color,
    pub tile_adj: Color,
    pub tile_adj_edge: Color,
    pub tile_hover: Color,
    pub ink: Color,
    pub ink_dim: Color,
    pub primary: Color,
    pub primary_hot: Color,
    pub primary_ink: Color,
    pub btn: Color,
    pub btn_hot: Color,
    pub btn_edge: Color,
    pub btn_disabled: Color,
    pub hero: Color,
    pub hero_core: Color,
    pub hero_ring: Color,
    pub robot: Color,
    pub robot_visor: Color,
    pub ghost: Color,
    pub scrap: Color,
    pub scrap_dark: Color,
    pub spark: Color,
    pub danger: Color,
    pub focus_inner: Color,
    pub focus_outer: Color,
}

impl Theme {
    /// Default dark theme: deep slate (`hsl(223 53% 7%)`), Yearly Labs sky
    /// primary (`hsl(198 93% 60%)`) and phosphor-green terminal hero accent.
    pub fn dark() -> Self {
        Theme {
            light: false,
            bg: Color::new(0.033, 0.059, 0.110, 1.0),
            surface: Color::new(0.059, 0.094, 0.165, 1.0),
            surface_edge: Color::new(0.18, 0.29, 0.45, 1.0),
            tile_a: Color::new(0.082, 0.128, 0.214, 1.0),
            tile_b: Color::new(0.070, 0.110, 0.188, 1.0),
            tile_adj: Color::new(0.096, 0.172, 0.252, 1.0),
            tile_adj_edge: Color::new(0.22, 0.72, 0.55, 0.42),
            tile_hover: Color::new(0.14, 0.27, 0.37, 1.0),
            ink: Color::new(0.95, 0.97, 1.0, 1.0),
            ink_dim: Color::new(0.63, 0.73, 0.85, 1.0),
            primary: Color::new(0.22, 0.74, 0.97, 1.0),
            primary_hot: Color::new(0.46, 0.84, 0.99, 1.0),
            primary_ink: Color::new(0.033, 0.059, 0.110, 1.0),
            btn: Color::new(0.090, 0.145, 0.245, 1.0),
            btn_hot: Color::new(0.140, 0.225, 0.365, 1.0),
            btn_edge: Color::new(0.23, 0.37, 0.55, 1.0),
            btn_disabled: Color::new(0.062, 0.098, 0.162, 1.0),
            hero: Color::new(0.22, 0.91, 0.56, 1.0),
            hero_core: Color::new(0.03, 0.12, 0.08, 1.0),
            hero_ring: Color::new(0.22, 0.91, 0.56, 0.24),
            robot: Color::new(0.97, 0.41, 0.35, 1.0),
            robot_visor: Color::new(0.18, 0.06, 0.08, 1.0),
            ghost: Color::new(0.42, 0.82, 0.98, 0.55),
            scrap: Color::new(0.67, 0.74, 0.83, 1.0),
            scrap_dark: Color::new(0.20, 0.26, 0.35, 1.0),
            spark: Color::new(1.0, 0.84, 0.30, 1.0),
            danger: Color::new(1.0, 0.36, 0.33, 1.0),
            focus_inner: Color::new(1.0, 0.95, 0.48, 1.0),
            focus_outer: Color::new(0.01, 0.03, 0.08, 0.96),
        }
    }

    /// Yearly Labs light theme (`bg hsl(216 100% 97%)`, `primary hsl(201 96% 28%)`).
    pub fn light() -> Self {
        Theme {
            light: true,
            bg: Color::new(0.941, 0.965, 1.0, 1.0),
            surface: Color::new(1.0, 1.0, 1.0, 1.0),
            surface_edge: Color::new(0.72, 0.82, 0.94, 1.0),
            tile_a: Color::new(0.922, 0.950, 0.990, 1.0),
            tile_b: Color::new(0.892, 0.928, 0.982, 1.0),
            tile_adj: Color::new(0.835, 0.930, 0.955, 1.0),
            tile_adj_edge: Color::new(0.06, 0.54, 0.36, 0.40),
            tile_hover: Color::new(0.74, 0.88, 0.96, 1.0),
            ink: Color::new(0.044, 0.098, 0.176, 1.0),
            ink_dim: Color::new(0.18, 0.26, 0.37, 1.0),
            primary: Color::new(0.018, 0.298, 0.439, 1.0),
            primary_hot: Color::new(0.015, 0.235, 0.355, 1.0),
            primary_ink: Color::new(1.0, 1.0, 1.0, 1.0),
            btn: Color::new(0.945, 0.972, 1.0, 1.0),
            btn_hot: Color::new(0.865, 0.925, 0.990, 1.0),
            btn_edge: Color::new(0.58, 0.71, 0.87, 1.0),
            btn_disabled: Color::new(0.915, 0.945, 0.985, 1.0),
            hero: Color::new(0.04, 0.56, 0.34, 1.0),
            hero_core: Color::new(1.0, 1.0, 1.0, 1.0),
            hero_ring: Color::new(0.04, 0.56, 0.34, 0.20),
            robot: Color::new(0.80, 0.19, 0.16, 1.0),
            robot_visor: Color::new(0.18, 0.05, 0.06, 1.0),
            ghost: Color::new(0.03, 0.38, 0.58, 0.50),
            scrap: Color::new(0.32, 0.38, 0.47, 1.0),
            scrap_dark: Color::new(0.74, 0.80, 0.88, 1.0),
            spark: Color::new(0.86, 0.48, 0.02, 1.0),
            danger: Color::new(0.82, 0.14, 0.14, 1.0),
            focus_inner: Color::new(0.02, 0.26, 0.42, 1.0),
            focus_outer: Color::new(1.0, 0.82, 0.18, 1.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Pointer {
    pub pos: Vec2,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub press_at: Option<Vec2>,
    pub consumed: bool,
}

pub struct Ui {
    pub dpi: f32,
    pub k: f32,
    pub theme: Theme,
    pub p: Pointer,
    warmed_dpi: u32,
    pub buttons: Vec<(String, Rect)>,
}

const GLYPHS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~·×©";
const FONT_SIZES: [u16; 4] = [13, 16, 24, 36];

pub fn draw_rounded_rect(r: Rect, radius: f32, color: Color) {
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    if rad < 1.0 {
        draw_rectangle(r.x, r.y, r.w, r.h, color);
        return;
    }
    draw_rectangle(r.x + rad, r.y, (r.w - rad * 2.0).max(0.0), r.h, color);
    draw_rectangle(r.x, r.y + rad, rad, (r.h - rad * 2.0).max(0.0), color);
    draw_rectangle(r.right() - rad, r.y + rad, rad, (r.h - rad * 2.0).max(0.0), color);
    let segs = 6;
    let step = std::f32::consts::FRAC_PI_2 / segs as f32;
    for (cx, cy, a_start) in [
        (r.x + rad, r.y + rad, std::f32::consts::PI),
        (r.right() - rad, r.y + rad, 3.0 * std::f32::consts::FRAC_PI_2),
        (r.right() - rad, r.bottom() - rad, 0.0),
        (r.x + rad, r.bottom() - rad, std::f32::consts::FRAC_PI_2),
    ] {
        let center = vec2(cx, cy);
        for i in 0..segs {
            let a0 = a_start + i as f32 * step;
            let a1 = a0 + step;
            draw_triangle(
                center,
                vec2(cx + a0.cos() * rad, cy + a0.sin() * rad),
                vec2(cx + a1.cos() * rad, cy + a1.sin() * rad),
                color,
            );
        }
    }
}

pub fn draw_rounded_box(r: Rect, radius: f32, border: f32, fill: Color, edge: Color) {
    draw_rounded_rect(r, radius, edge);
    let inner = Rect::new(
        r.x + border,
        r.y + border,
        (r.w - border * 2.0).max(1.0),
        (r.h - border * 2.0).max(1.0),
    );
    draw_rounded_rect(inner, (radius - border).max(0.0), fill);
}

impl Ui {
    pub fn new(p: Pointer) -> Ui {
        Ui {
            dpi: 1.0,
            k: 1.0,
            theme: Theme::dark(),
            p,
            warmed_dpi: 0,
            buttons: Vec::new(),
        }
    }

    /// Pre-warm all fixed logical font sizes at the active `miniquad::window::dpi_scale()`
    /// before any draw batch is queued so macroquad's glyph atlas never reallocates mid-frame.
    pub fn warm_fonts(&mut self) {
        let bits = self.dpi.to_bits();
        if self.warmed_dpi == bits {
            return;
        }
        self.warmed_dpi = bits;
        for fs in FONT_SIZES {
            let _ = measure_text(GLYPHS, None, fs, 1.0);
        }
    }

    fn font_px(&self, size: f32) -> (u16, f32) {
        let want = size.max(6.0);
        let fs = FONT_SIZES
            .into_iter()
            .min_by(|&a, &b| (a as f32 - want).abs().partial_cmp(&(b as f32 - want).abs()).unwrap())
            .unwrap_or(22);
        (fs, want / fs as f32)
    }

    pub fn text_size(&self, s: &str, size: f32) -> Vec2 {
        let (fs, scale) = self.font_px(size);
        let d = measure_text(s, None, fs, scale);
        vec2(d.width, size)
    }

    /// Fit font size so `s` never exceeds `max_w`.
    pub fn fit_size(&self, s: &str, ideal: f32, max_w: f32) -> f32 {
        let w = self.text_size(s, ideal).x;
        if w <= max_w || w <= 1.0 {
            ideal
        } else {
            (ideal * (max_w / w)).max(9.0)
        }
    }

    pub fn text(&self, s: &str, x: f32, cy: f32, size: f32, color: Color, align: Align) {
        let (fs, scale) = self.font_px(size);
        let d = measure_text(s, None, fs, scale);
        let x = match align {
            Align::Left => x,
            Align::Center => x - d.width / 2.0,
            Align::Right => x - d.width,
        };
        let y = cy - d.height / 2.0 + d.offset_y;
        let params = TextParams { font_size: fs, font_scale: scale, color, ..Default::default() };
        draw_text_ex(s, x.round(), y.round(), params);
    }

    pub fn card(&self, r: Rect, radius: f32) {
        let shadow = if self.theme.light {
            Color::new(0.04, 0.10, 0.20, 0.08)
        } else {
            Color::new(0.0, 0.0, 0.0, 0.35)
        };
        draw_rounded_rect(Rect::new(r.x, r.y + 3.0, r.w, r.h), radius, shadow);
        draw_rounded_box(r, radius, 1.5, self.theme.surface, self.theme.surface_edge);
    }

    pub fn hot(&self, r: Rect) -> bool {
        r.contains(self.p.pos)
    }

    pub fn button_frame_ex(&mut self, id: &str, r: Rect, enabled: bool, primary: bool) -> bool {
        self.buttons.push((id.to_string(), r));
        let hot = enabled && self.hot(r);
        let pressed_inside = enabled && self.p.press_at.is_some_and(|s| r.contains(s));
        if self.p.pressed && self.hot(r) {
            self.p.consumed = true;
        }
        let active = pressed_inside && self.p.down;
        let rad = (r.h * 0.24).clamp(8.0, 14.0);
        let th = &self.theme;
        let (fill, edge) = if !enabled {
            (th.btn_disabled, th.surface_edge)
        } else if primary {
            let f = if active || (hot && !self.p.down) { th.primary_hot } else { th.primary };
            (f, th.primary_hot)
        } else {
            let f = if active || (hot && !self.p.down) { th.btn_hot } else { th.btn };
            let e = if active || hot { th.primary } else { th.btn_edge };
            (f, e)
        };
        draw_rounded_box(r, rad, 1.5, fill, edge);
        enabled && self.p.released && hot && pressed_inside
    }

    pub fn button(&mut self, id: &str, r: Rect, label: &str) -> bool {
        self.button_enabled(id, r, label, true)
    }

    pub fn button_enabled(&mut self, id: &str, r: Rect, label: &str, enabled: bool) -> bool {
        let clicked = self.button_frame_ex(id, r, enabled, false);
        let ideal = (r.h * 0.36).min(19.0 * self.k);
        let size = self.fit_size(label, ideal, (r.w - 14.0).max(20.0));
        let col = if enabled { self.theme.ink } else { self.theme.ink_dim };
        self.text(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, col, Align::Center);
        clicked
    }

    pub fn button_primary(&mut self, id: &str, r: Rect, label: &str) -> bool {
        let clicked = self.button_frame_ex(id, r, true, true);
        let ideal = (r.h * 0.38).min(20.0 * self.k);
        let size = self.fit_size(label, ideal, (r.w - 16.0).max(20.0));
        self.text(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, self.theme.primary_ink, Align::Center);
        clicked
    }

    /// Two-line action button for the bottom/side bar (title + small sub-label).
    pub fn action_button(
        &mut self,
        id: &str,
        r: Rect,
        title: &str,
        sub: &str,
        enabled: bool,
        accent: bool,
    ) -> bool {
        let clicked = self.button_frame_ex(id, r, enabled, accent && enabled);
        let (fg, sub_fg) = if !enabled {
            (self.theme.ink_dim, self.theme.ink_dim)
        } else if accent {
            (self.theme.primary_ink, self.theme.primary_ink)
        } else {
            (self.theme.ink, self.theme.ink_dim)
        };
        let pad_w = (r.w - 12.0).max(24.0);
        if sub.is_empty() {
            let sz = self.fit_size(title, (r.h * 0.35).min(18.0 * self.k), pad_w);
            self.text(title, r.x + r.w / 2.0, r.y + r.h / 2.0, sz, fg, Align::Center);
        } else {
            let t_sz = self.fit_size(title, (r.h * 0.32).min(17.5 * self.k), pad_w);
            let s_sz = self.fit_size(sub, (r.h * 0.25).clamp(13.0, 14.0 * self.k), pad_w);
            self.text(title, r.x + r.w / 2.0, r.y + r.h * 0.36, t_sz, fg, Align::Center);
            self.text(sub, r.x + r.w / 2.0, r.y + r.h * 0.72, s_sz, sub_fg, Align::Center);
        }
        clicked
    }

    pub fn pill(&self, label: &str, x: f32, cy: f32, size: f32, align: Align) -> Rect {
        let tw = self.text_size(label, size).x;
        let px = size * 0.7;
        let h = (size * 1.7).round();
        let w = (tw + px * 2.0).round();
        let rx = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let ry = (cy - h / 2.0).round();
        let rect = Rect::new(rx, ry, w, h);
        draw_rounded_rect(rect, h * 0.5, self.theme.primary);
        self.text(label, rx + w / 2.0, cy, size, self.theme.primary_ink, Align::Center);
        rect
    }
}

pub fn focus_ring(r: Rect, th: &Theme) {
    let tint = if th.light {
        Color::new(1.0, 0.85, 0.15, 0.22)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.18)
    };
    draw_rectangle(r.x, r.y, r.w, r.h, tint);
    let o = 3.0;
    draw_rectangle_lines(
        r.x - o - 2.0,
        r.y - o - 2.0,
        r.w + (o + 2.0) * 2.0,
        r.h + (o + 2.0) * 2.0,
        2.5,
        th.focus_outer,
    );
    draw_rectangle_lines(
        r.x - o,
        r.y - o,
        r.w + o * 2.0,
        r.h + o * 2.0,
        3.0,
        th.focus_inner,
    );
}

pub fn icon_pause(r: Rect, c: Color) {
    let w = (r.w * 0.13).max(3.0);
    let h = r.h * 0.40;
    let cx = r.x + r.w / 2.0;
    let cy = r.y + r.h / 2.0;
    draw_rectangle(cx - w * 1.5, cy - h / 2.0, w, h, c);
    draw_rectangle(cx + w * 0.5, cy - h / 2.0, w, h, c);
}

pub fn icon_speaker(r: Rect, c: Color, danger: Color, muted: bool) {
    let s = r.w.min(r.h) * 0.46;
    let cx = r.x + r.w / 2.0 - s * 0.22;
    let cy = r.y + r.h / 2.0;
    draw_rectangle(cx - s * 0.5, cy - s * 0.2, s * 0.3, s * 0.4, c);
    draw_triangle(
        vec2(cx - s * 0.25, cy - s * 0.2),
        vec2(cx + s * 0.2, cy - s * 0.52),
        vec2(cx + s * 0.2, cy + s * 0.52),
        c,
    );
    draw_triangle(
        vec2(cx - s * 0.25, cy - s * 0.2),
        vec2(cx + s * 0.2, cy + s * 0.52),
        vec2(cx - s * 0.25, cy + s * 0.2),
        c,
    );
    let t = (s * 0.11).max(1.8);
    if muted {
        let a = vec2(cx + s * 0.38, cy - s * 0.28);
        let b = vec2(cx + s * 0.88, cy + s * 0.28);
        draw_line(a.x, a.y, b.x, b.y, t, danger);
        draw_line(a.x, b.y, b.x, a.y, t, danger);
    } else {
        draw_line(cx + s * 0.42, cy - s * 0.2, cx + s * 0.42, cy + s * 0.2, t, c);
        draw_line(cx + s * 0.66, cy - s * 0.38, cx + s * 0.66, cy + s * 0.38, t, c);
    }
}

pub fn icon_ghost(r: Rect, c: Color, danger: Color, on: bool) {
    let s = r.w.min(r.h) * 0.42;
    let cx = r.x + r.w / 2.0;
    let cy = r.y + r.h / 2.0;
    let col = if on { c } else { Color::new(c.r, c.g, c.b, 0.45) };
    draw_circle(cx, cy - s * 0.14, s * 0.38, col);
    draw_rectangle(cx - s * 0.38, cy - s * 0.14, s * 0.76, s * 0.46, col);
    let eye = Color::new(0.04, 0.08, 0.14, 0.9);
    draw_circle(cx - s * 0.14, cy - s * 0.14, (s * 0.08).max(1.4), eye);
    draw_circle(cx + s * 0.14, cy - s * 0.14, (s * 0.08).max(1.4), eye);
    if !on {
        draw_line(cx - s * 0.46, cy + s * 0.42, cx + s * 0.46, cy - s * 0.42, 2.2, danger);
    }
}
