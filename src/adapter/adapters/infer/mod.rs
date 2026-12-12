//! API Documentation:     <https://infer.flow7.org/docs>
//! Model Names:           <https://infer.flow7.org/models>
//!
//! Infer is an OpenAI-compatible API, selected via the `infer::` namespace.
//! Its `GET /models` also lists generation models, which `all_model_names` leaves out.

// region:    --- Modules

mod adapter_impl;

pub use adapter_impl::*;

// endregion: --- Modules
