//! Experimental native Guppie compiler components.
pub mod native_logic;
pub mod native_models;
pub mod native_scene;
pub mod native_3d;
pub mod native_ui;
pub mod native_bindings;
#[cfg(not(target_arch = "wasm32"))]
pub mod interpreter;
#[cfg(all(not(target_arch = "wasm32"), feature = "guppie-preview"))]
pub mod preview;
