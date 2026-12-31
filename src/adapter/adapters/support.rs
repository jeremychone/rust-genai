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

/// Merges `overlay` into `target`, object by object. Any other value replaces the one in `target`.
pub fn deep_merge(target: &mut Value, overlay: Value) {
	match (target, overlay) {
		(Value::Object(target_map), Value::Object(overlay_map)) => {
			for (key, overlay_value) in overlay_map {
				match target_map.get_mut(&key) {
					Some(target_value) => deep_merge(target_value, overlay_value),
					None => {
						target_map.insert(key, overlay_value);
					}
				}
			}
		}
		(target, overlay) => *target = overlay,
	}
}

// region:    --- Usage Tokens

/// Reads the token count at `usage[field]`, saturating instead of overflowing or truncating.
///
/// Absent, `null`, or non-integer values read as `None`. An integer above `i32::MAX` clamps to
/// `i32::MAX` instead of truncating or vanishing; a negative value passes through (a real provider
/// never sends one). Kept infallible so a bad count never fails a request.
pub fn usage_tokens(usage: &Value, field: &str) -> Option<i32> {
	let number = usage.get(field)?.as_number()?;
	if let Some(count) = number.as_i64() {
		return Some(count.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
	}
	// A positive count above `i64::MAX` is the only other integer shape; it clamps too.
	number.as_u64().map(|_| i32::MAX)
}

/// Sums usage token counts with saturation, never overflowing, panicking, or wrapping.
pub fn sum_usage_tokens(counts: &[i32]) -> i32 {
	counts.iter().copied().fold(0_i32, |sum, count| sum.saturating_add(count))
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
