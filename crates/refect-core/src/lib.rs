//! Refect's preset library, settings and equalizer state, without an interface.
// The appearance JSON is one large `json!`; its macro expands deeply.
#![recursion_limit = "256"]

pub mod appearance;
mod autoeq_data;
pub mod color;
pub mod control;
pub mod instance;
pub mod omarchy;
pub mod paths;
pub mod presets;
pub mod settings;
pub mod state;
pub mod suggest;
pub mod themes;
