//! Adventure with explicit game workflows and complete-picture hardware.

pub mod adventure;
#[cfg(feature = "sdl")]
mod crt_display;
#[cfg(feature = "sdl")]
pub mod hardware;
pub mod input;
pub mod recording;
pub mod replay;
pub mod runtime;
pub mod sound;
#[cfg(feature = "sdl")]
mod streaming_audio;
#[cfg(feature = "validation")]
pub mod validation;
pub mod video;

#[cfg(any(feature = "sdl", all(feature = "web", target_arch = "wasm32")))]
mod crt_source;
#[cfg(any(feature = "sdl", all(feature = "web", target_arch = "wasm32")))]
mod palette;
#[cfg(feature = "player")]
pub mod player;
#[cfg(feature = "player")]
pub mod player_store;
#[cfg(all(feature = "web", target_arch = "wasm32"))]
mod web;
