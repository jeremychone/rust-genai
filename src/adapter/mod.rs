//! The Adapter layer allows adapting client requests/responses to various AI providers.
//! Currently, it employs a static dispatch pattern with the `Adapter` trait and `AdapterDispatcher` implementation.
//! Adapter implementations are organized by adapter type under the `adapters` submodule.
//!
//! Notes:
//! - All `Adapter` trait methods take the `AdapterKind` as an argument, and for now, the `Adapter` trait functions
//!   are all static (i.e., no `&self`). This reduces state management and ensures that all states are passed as arguments.
//! - Only `AdapterKind` from `AdapterConfig` is publicly exported.

// region:    --- Modules

mod macros;

mod adapter_kind;
mod adapter_types;
mod adapters;
mod dispatcher;
mod to_web_request_options;

// -- Flatten (private, crate, public)
// use adapters::*;

pub(crate) use adapter_types::*;
pub(crate) use dispatcher::*;
pub(crate) use to_web_request_options::ToWebRequestOptions;

pub use adapter_kind::*;

pub mod gemini_ix {
	pub use super::adapters::gemini_ix::{EnrichedEvent, GroundingToolCount, UrlCitation};
}

// -- Crate modules
pub(crate) mod inter_stream;

// endregion: --- Modules
