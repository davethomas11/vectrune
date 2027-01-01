//! Deduplicated, gzip-compressed runtime JS assets (decompressed lazily on native).

#[cfg(not(target_arch = "wasm32"))]
fn decompress_gz(bytes: &[u8]) -> String {
    use std::io::Read;
    let mut decoder = flate2::read::GzDecoder::new(bytes);
    let mut out = String::new();
    decoder
        .read_to_string(&mut out)
        .expect("embedded runtime JS gzip decompression failed");
    out
}

macro_rules! embedded_js {
    ($fn_name:ident, $static_name:ident, $file:literal) => {
        #[cfg(not(target_arch = "wasm32"))]
        pub fn $fn_name() -> &'static str {
            static CACHE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
                decompress_gz(include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".gz")))
            });
            CACHE.as_str()
        }

        #[cfg(target_arch = "wasm32")]
        pub fn $fn_name() -> &'static str {
            include_str!(concat!("../runtime/rune-web/dist/", $file))
        }
    };
}

embedded_js!(rune_runtime, RUNE_RUNTIME, "rune-runtime.js");
embedded_js!(rune_pixel_3d, RUNE_PIXEL_3D, "rune-pixel-3d.js");
embedded_js!(rune_sprite2d, RUNE_SPRITE2D, "rune-sprite2d.js");
embedded_js!(rune_pixel, RUNE_PIXEL, "rune-pixel.js");
embedded_js!(rune_logic_test, RUNE_LOGIC_TEST, "rune-logic-test.js");
embedded_js!(rune_guppie_audio, RUNE_GUPPIE_AUDIO, "rune-guppie-audio.js");
embedded_js!(rune_retro_rpg, RUNE_RETRO_RPG, "rune-retro-rpg.js");
embedded_js!(rune_retro_gamepad, RUNE_RETRO_GAMEPAD, "rune-retro-gamepad.js");
embedded_js!(rune_retro_preview, RUNE_RETRO_PREVIEW, "rune-retro-preview.js");
embedded_js!(rune_retro_cabinet_css, RUNE_RETRO_CABINET_CSS, "rune-retro-cabinet.css");
