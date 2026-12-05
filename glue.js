// Kleine Save/Load-Glue fuer das Web-Target:
//   STRG+S  speichert den Spielstand nach localStorage
//   STRG+L  laedt ihn zurueck
// Nutzt die von miniquad exportierten Puffer-Funktionen (allocate_vec_u8)
// sowie die hiesigen Exporte g4x_save_len/g4x_write_save/g4x_read_save
// aus src/main.rs.
(function () {
    "use strict";
    const KEY = "galactic4x-save";

    function onKey(e) {
        if (!e.ctrlKey || typeof wasm_exports === "undefined" || typeof wasm_exports.g4x_save_len !== "function") {
            return;
        }
        if (e.key === "s" || e.key === "S") {
            e.preventDefault();
            const n = wasm_exports.g4x_save_len();
            if (n === 0) {
                return;
            }
            const p = wasm_exports.allocate_vec_u8(n);
            wasm_exports.g4x_write_save(p, n);
            const bytes = new Uint8Array(wasm_memory.buffer, p, n);
            localStorage.setItem(KEY, new TextDecoder().decode(bytes));
        } else if (e.key === "l" || e.key === "L") {
            e.preventDefault();
            const s = localStorage.getItem(KEY);
            if (s === null) {
                return;
            }
            const bytes = new TextEncoder().encode(s);
            const p = wasm_exports.allocate_vec_u8(bytes.length);
            new Uint8Array(wasm_memory.buffer, p, bytes.length).set(bytes);
            wasm_exports.g4x_read_save(p, bytes.length);
        }
    }

    // Capture-Phase, damit die Browser-Defaultaktion (STRG+S = Seite
    // speichern) unterbunden wird.
    window.addEventListener("keydown", onKey, true);
})();