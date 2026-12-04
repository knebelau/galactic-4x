//! Galactic 4X – Einstiegspunkt.
//!
//! Die gesamte Spiellogik liegt in der Library-Crate (`src/lib.rs`);
//! dieser dünne Binary-Einstieg ruft nur `run()` auf und liefert die
//! Fenster-Konfiguration für das `#[macroquad::main]`-Makro.

#[macroquad::main(window_conf)]
async fn main() {
    galactic_4x::run().await
}

fn window_conf() -> macroquad::prelude::Conf {
    macroquad::prelude::Conf {
        window_title: "Galactic 4X".to_owned(),
        window_width: 1280,
        window_height: 760,
        window_resizable: true,
        ..Default::default()
    }
}
