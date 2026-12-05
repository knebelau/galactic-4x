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

/// Web-Spielstands-Bruecke: `web/glue.js` (STRG+S/STRG+L) ruft diese
/// Exporte auf und kapselt sie an localStorage. Auf Native unnoetig
/// (dort nutzt das Spiel F5/F9 mit std::fs).
#[cfg(target_arch = "wasm32")]
mod save_bridge {
    /// Laenge des aktuell veroeffentlichten Spielstands in Bytes.
    #[no_mangle]
    pub extern "C" fn g4x_save_len() -> usize {
        galactic_4x::save::latest_len()
    }

    /// Schreibt den aktuellen Spielstand in einen JS-Puffer.
    #[no_mangle]
    pub extern "C" fn g4x_write_save(ptr: *mut u8, len: usize) {
        galactic_4x::save::copy_latest(ptr, len);
    }

    /// Uebergibt einen von JS geladenen Spielstand ans Spiel.
    #[no_mangle]
    pub extern "C" fn g4x_read_save(ptr: *const u8, len: usize) {
        galactic_4x::save::set_pending(ptr, len);
    }
}
