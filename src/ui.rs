//! Prozedurale UI-Helfer im Stil von Master of Orion 2.
//!
//! Alles wird mit macroquad-Primitiven gezeichnet (Stahlblau + Gold),
//! keine externen Assets.

use macroquad::prelude::*;

// ── MoO2-Farbschema ─────────────────────────────────────────────────────────

/// Panel-Fuellung: dunkles Stahlblau.
pub fn panel_bg() -> Color {
    Color::new(0.055, 0.085, 0.155, 0.96)
}
/// Aussenkante eines Panels.
pub const PANEL_BORDER: Color = Color::new(0.40, 0.53, 0.74, 1.0);
/// Innenkante (dunkel) fuer den Bevel-Effekt.
pub const PANEL_INNER: Color = Color::new(0.13, 0.18, 0.30, 1.0);
/// Obere Lichtkante.
pub const PANEL_LIGHT: Color = Color::new(0.62, 0.74, 0.95, 0.5);
/// Header-Balken.
pub const HEADER_BG: Color = Color::new(0.12, 0.18, 0.31, 1.0);
pub const HEADER_LIGHT: Color = Color::new(0.32, 0.44, 0.66, 1.0);
/// Gold-Akzent (Titel, Betontext, Hover-Rahmen).
pub const GOLD: Color = Color::new(1.0, 0.84, 0.35, 1.0);
pub const GOLD_DIM: Color = Color::new(0.72, 0.60, 0.26, 1.0);
/// Standardtext / gedimmter Text.
pub const TEXT: Color = Color::new(0.88, 0.92, 1.0, 1.0);
pub const TEXT_DIM: Color = Color::new(0.58, 0.66, 0.80, 1.0);
pub const CYAN: Color = Color::new(0.45, 0.85, 1.0, 1.0);
pub const GREEN: Color = Color::new(0.45, 0.90, 0.55, 1.0);
pub const RED: Color = Color::new(1.0, 0.42, 0.32, 1.0);
/// Schlagschatten fuer Texte.
fn shadow() -> Color {
    Color::new(0.0, 0.0, 0.0, 0.75)
}

// ── Bausteine ───────────────────────────────────────────────────────────────

/// Bevel-Rahmen: Aussenkante + dunkle Innenkante + obere Lichtlinie
/// (typischer MoO2-Rahmen um Panels).
pub fn draw_bevel_frame(x: f32, y: f32, w: f32, h: f32, border: Color) {
    draw_rectangle_lines(x, y, w, h, 1.0, border);
    draw_rectangle_lines(x + 2.0, y + 2.0, w - 4.0, h - 4.0, 1.0, PANEL_INNER);
    draw_line(x + 2.0, y + 1.0, x + w - 2.0, y + 1.0, 1.0, PANEL_LIGHT);
}

/// Text mit Schlagschatten (liesericher auf dunklem Grund).
pub fn draw_text_shadow(x: f32, y: f32, size: f32, text: &str, color: Color) {
    draw_text(text, x + 1.0, y + 1.0, size, shadow());
    draw_text(text, x, y, size, color);
}

/// Horizontale Textbreite in Pixeln.
pub fn text_width(text: &str, size: f32) -> f32 {
    measure_text(text, None, size as u16, 1.0).width
}

#[derive(Clone, Debug)]
pub struct Button {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: &'static str,
}

impl Button {
    pub fn new(x: f32, y: f32, w: f32, h: f32, label: &'static str) -> Self {
        Button { x, y, w, h, label }
    }

    pub fn contains(&self, mx: f32, my: f32) -> bool {
        mx >= self.x && mx <= self.x + self.w && my >= self.y && my <= self.y + self.h
    }
}

/// Erhoehter MoO2-Knopf: oben heller / unten dunkler Verlauf,
/// Bevel-Kanten, Gold-Rahmen bei Hover.
pub fn draw_button(btn: &Button, mouse: (f32, f32)) {
    let hover = btn.contains(mouse.0, mouse.1);
    let (bg_top, bg_bottom) = if hover {
        (
            Color::new(0.27, 0.41, 0.60, 1.0),
            Color::new(0.18, 0.28, 0.44, 1.0),
        )
    } else {
        (
            Color::new(0.16, 0.23, 0.36, 1.0),
            Color::new(0.10, 0.15, 0.26, 1.0),
        )
    };
    draw_rectangle(btn.x, btn.y, btn.w, btn.h * 0.5, bg_top);
    draw_rectangle(btn.x, btn.y + btn.h * 0.5, btn.w, btn.h * 0.5, bg_bottom);
    // Bevel-Kanten: hell oben/links, dunkel unten/rechts
    let hi = if hover {
        Color::new(0.75, 0.88, 1.0, 0.8)
    } else {
        Color::new(0.45, 0.58, 0.78, 0.5)
    };
    let lo = Color::new(0.02, 0.04, 0.08, 0.9);
    draw_line(btn.x + 0.5, btn.y + 0.5, btn.x + btn.w - 1.0, btn.y + 0.5, 1.0, hi);
    draw_line(btn.x + 0.5, btn.y + 0.5, btn.x + 0.5, btn.y + btn.h - 1.0, 1.0, hi);
    draw_line(btn.x + 1.0, btn.y + btn.h - 0.5, btn.x + btn.w - 0.5, btn.y + btn.h - 0.5, 1.0, lo);
    draw_line(btn.x + btn.w - 0.5, btn.y + 1.0, btn.x + btn.w - 0.5, btn.y + btn.h - 1.0, 1.0, lo);
    let border = if hover { GOLD } else { PANEL_BORDER };
    draw_rectangle_lines(btn.x, btn.y, btn.w, btn.h, 1.0, border);
    // Text mit Schlagschatten, zentriert
    let size = 15.0;
    let tw = text_width(btn.label, size);
    let tx = btn.x + (btn.w - tw) / 2.0;
    let ty = btn.y + btn.h * 0.5 + size * 0.36;
    draw_text_shadow(tx, ty, size, btn.label, TEXT);
}

/// Flaches Panel mit MoO2-Bevelrahmen und Schlagschatten.
pub fn draw_panel(x: f32, y: f32, w: f32, h: f32) {
    draw_rectangle(x + 4.0, y + 4.0, w, h, Color::new(0.0, 0.0, 0.0, 0.35));
    draw_rectangle(x, y, w, h, panel_bg());
    draw_bevel_frame(x, y, w, h, PANEL_BORDER);
}

/// Blauer Abschnitts-Header mit goldener Beschriftung.
pub fn draw_section_header(x: f32, y: f32, w: f32, title: &str) {
    draw_rectangle(x, y, w, 24.0, HEADER_BG);
    draw_line(x, y + 0.5, x + w, y + 0.5, 1.0, HEADER_LIGHT);
    draw_line(x, y + 23.5, x + w, y + 23.5, 1.0, Color::new(0.02, 0.04, 0.08, 0.9));
    draw_rectangle_lines(x, y, w, 24.0, 1.0, PANEL_BORDER);
    draw_text_shadow(x + 8.0, y + 17.0, 13.0, title, GOLD);
}

/// Label/Wert-Zeile: Label gedimmt, Wert hell.
pub fn draw_kv_row(x: f32, y: f32, label: &str, value: &str) {
    draw_text(label, x, y, 13.0, TEXT_DIM);
    draw_text(value, x + 130.0, y, 13.0, TEXT);
}

/// Progress-Balken (0.0..1.0) mit Rahmen und Lichtkante.
pub fn draw_bar(x: f32, y: f32, w: f32, h: f32, progress: f32, color: Color) {
    draw_rectangle(x, y, w, h, Color::new(0.05, 0.08, 0.14, 1.0));
    let p = progress.clamp(0.0, 1.0);
    if p > 0.0 {
        draw_rectangle(x, y, w * p, h, color);
        // obere Lichtkante auf dem gefuellten Teil
        if h > 3.0 {
            draw_line(x, y + 0.5, x + w * p, y + 0.5, 1.0, Color::new(1.0, 1.0, 1.0, 0.35));
        }
    }
    draw_rectangle_lines(x, y, w, h, 1.0, Color::new(0.38, 0.52, 0.72, 0.9));
}

/// Zentrierter Text in einem Bereich (mit Schlagschatten).
pub fn draw_centered_text(text: &str, cx: f32, y: f32, size: f32, color: Color) {
    let width = text_width(text, size);
    draw_text_shadow(cx - width / 2.0, y, size, text, color);
}

/// Kleiner runder Knopf (z. B. + / -) mit Bevel-Ring.
pub fn draw_circle_button(cx: f32, cy: f32, r: f32, label: &str, mouse: (f32, f32)) -> bool {
    let dx = mouse.0 - cx;
    let dy = mouse.1 - cy;
    let hover = (dx * dx + dy * dy) <= r * r;
    let bg = if hover {
        Color::new(0.30, 0.50, 0.62, 1.0)
    } else {
        Color::new(0.14, 0.21, 0.33, 1.0)
    };
    draw_circle(cx, cy, r, bg);
    let border = if hover { GOLD } else { PANEL_BORDER };
    draw_circle_lines(cx, cy, r, 1.5, border);
    // Lichtkante oben angetippt
    draw_line(cx - r * 0.6, cy - r * 0.75, cx + r * 0.6, cy - r * 0.75, 1.0, PANEL_LIGHT);
    let text_w = text_width(label, 12.0);
    draw_text_shadow(cx - text_w / 2.0, cy + 4.0, 12.0, label, TEXT);
    hover
}