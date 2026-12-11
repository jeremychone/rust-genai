//! This support module is for common constructs and utilities for all the adapter implementations.
//! It should be private to the `crate::adapter::adapters` module.

use crate::ModelIden;
use crate::chat::{ChatOptionsSet, FrameCtx, Usage};
use crate::resolver::AuthData;
use crate::webc::FrameTap;
use crate::{Error, Result};
use serde_json::Value;

pub fn get_api_key(auth: AuthData, model: &ModelIden) -> Result<String> {
	auth.single_key_value().map_err(|resolver_error| Error::Resolver {
		model_iden: model.clone(),
		resolver_error,
	})
}

/// Builds the tap that feeds a user `ChatFrameSink`, when one is configured.
pub fn new_frame_tap(model_iden: &ModelIden, options_set: &ChatOptionsSet<'_, '_>) -> Option<FrameTap> {
	let sink = options_set.raw_frame_sink()?;
	Some(FrameTap::new(sink, FrameCtx::new(model_iden.clone())))
}

// region:    --- Usage Tokens

/// Reads the token count at `usage[field]`. Absent, null, or non-integer values read as `None`;
/// an integer that is negative or does not fit in `i32` is an error rather than a silent `None`.
pub fn usage_tokens(usage: &Value, field: &'static str, model_iden: &ModelIden) -> Result<Option<i32>> {
	let Some(number) = usage.get(field).and_then(Value::as_number) else {
		return Ok(None);
	};
	if number.is_f64() {
		return Ok(None);
	}
	number
		.as_i64()
		.and_then(|count| i32::try_from(count).ok())
		.filter(|count| *count >= 0)
		.map(Some)
		.ok_or_else(|| Error::UsageTokensOutOfRange {
			model_iden: model_iden.clone(),
			field,
		})
}

/// Sums usage token counts, failing instead of overflowing `i32`.
pub fn sum_usage_tokens(counts: &[i32], field: &'static str, model_iden: &ModelIden) -> Result<i32> {
	counts
		.iter()
		.try_fold(0_i32, |sum, count| sum.checked_add(*count))
		.ok_or_else(|| Error::UsageTokensOutOfRange {
			model_iden: model_iden.clone(),
			field,
		})
}

// endregion: --- Usage Tokens

// region:    --- StreamerChatOptions

#[derive(Debug)]
pub struct StreamerOptions {
	pub capture_usage: bool,
	pub capture_reasoning_content: bool,
	pub capture_content: bool,
	pub capture_tool_calls: bool,
	pub model_iden: ModelIden,
}

impl StreamerOptions {
	pub fn new(model_iden: ModelIden, options_set: ChatOptionsSet<'_, '_>) -> Self {
		let accumulate = options_set.stream_accumulation().unwrap_or_default().is_full();
		Self {
			capture_usage: true,
			capture_content: accumulate,
			capture_reasoning_content: accumulate,
			capture_tool_calls: accumulate,
			model_iden,
		}
	}
}

// endregion: --- StreamerChatOptions

// region:    --- Streamer Captured Data

#[derive(Debug, Default)]
pub struct StreamerCapturedData {
	pub usage: Option<Usage>,
	pub stop_reason: Option<String>,
	pub content: Option<String>,
	pub reasoning_content: Option<String>,
	pub tool_calls: Option<Vec<crate::chat::ToolCall>>,
	pub thought_signatures: Option<Vec<String>>,
}

// endregion: --- Streamer Captured Data

/// Is this `Custom` part one of OpenRouter's `reasoning_details` entries
/// (`reasoning.text`, `reasoning.encrypted`, `reasoning.summary`, …)?
pub fn is_reasoning_detail(custom: &crate::chat::CustomPart) -> bool {
	custom.typ().is_some_and(|typ| typ.starts_with("reasoning."))
}
