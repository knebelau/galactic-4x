//! Prozedurale UI-Helfer (Buttons, Panels, Texte).
//!
//! Alles wird mit macroquad-Primitiven gezeichnet, keine externen Assets.

use macroquad::prelude::*;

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

pub fn draw_button(btn: &Button, mouse: (f32, f32)) {
    let hover = btn.contains(mouse.0, mouse.1);
    let bg = if hover {
        Color::new(0.25, 0.45, 0.55, 1.0)
    } else {
        Color::new(0.14, 0.20, 0.30, 1.0)
    };
    let border = if hover {
        Color::new(0.70, 0.90, 1.00, 1.0)
    } else {
        Color::new(0.40, 0.55, 0.75, 1.0)
    };
    draw_rectangle(btn.x, btn.y, btn.w, btn.h, bg);
    draw_rectangle_lines(btn.x, btn.y, btn.w, btn.h, 1.5, border);
    draw_text(
        btn.label,
        btn.x + 14.0,
        btn.y + btn.h * 0.66,
        18.0,
        WHITE,
    );
}

pub fn draw_panel(x: f32, y: f32, w: f32, h: f32) {
    draw_rectangle(x, y, w, h, Color::new(0.045, 0.065, 0.11, 0.94));
    draw_rectangle_lines(
        x,
        y,
        w,
        h,
        1.5,
        Color::new(0.32, 0.48, 0.68, 0.9),
    );
}

pub fn draw_section_header(x: f32, y: f32, w: f32, title: &str) {
    draw_rectangle(x, y, w, 24.0, Color::new(0.10, 0.16, 0.26, 1.0));
    draw_text(
        title,
        x + 8.0,
        y + 17.0,
        15.0,
        Color::new(0.75, 0.88, 1.00, 1.0),
    );
}

pub fn draw_kv_row(x: f32, y: f32, label: &str, value: &str) {
    draw_text(
        label,
        x,
        y,
        13.0,
        Color::new(0.62, 0.72, 0.85, 1.0),
    );
    draw_text(value, x + 130.0, y, 13.0, WHITE);
}

/// Progress-Balken (0.0..1.0).
pub fn draw_bar(x: f32, y: f32, w: f32, h: f32, progress: f32, color: Color) {
    draw_rectangle(x, y, w, h, Color::new(0.08, 0.12, 0.20, 1.0));
    draw_rectangle(x, y, w * progress.clamp(0.0, 1.0), h, color);
    draw_rectangle_lines(x, y, w, h, 1.0, Color::new(0.40, 0.55, 0.75, 0.8));
}

/// Zentrierter Text in einem Bereich.
pub fn draw_centered_text(text: &str, cx: f32, y: f32, size: f32, color: Color) {
    let width = text.len() as f32 * size * 0.55;
    draw_text(text, cx - width / 2.0, y, size, color);
}

/// Kleiner Kreis-Button (z. B. + / -).
pub fn draw_circle_button(cx: f32, cy: f32, r: f32, label: &str, mouse: (f32, f32)) -> bool {
    let dx = mouse.0 - cx;
    let dy = mouse.1 - cy;
    let hover = (dx * dx + dy * dy) <= r * r;
    let bg = if hover {
        Color::new(0.30, 0.55, 0.65, 1.0)
    } else {
        Color::new(0.16, 0.24, 0.36, 1.0)
    };
    draw_circle(cx, cy, r, bg);
    draw_circle_lines(cx, cy, r, 1.5, Color::new(0.60, 0.85, 1.00, 1.0));
    let text_w = label.len() as f32 * 12.0 * 0.55;
    draw_text(label, cx - text_w / 2.0, cy + 4.0, 12.0, WHITE);
    hover
}
