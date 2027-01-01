//! This support module is for common constructs and utilities for all the adapter implementations.
//! It should be private to the `crate::adapter::adapters` module.

use crate::ModelIden;
use crate::chat::{ChatOptionsSet, FrameCtx, Usage, UsageError, UsageParseError};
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

/// Keeps the first usage parsing problem for a payload; later ones are lower priority.
pub fn record_usage_error(slot: &mut Option<UsageParseError>, error: UsageParseError) {
	if slot.is_none() {
		*slot = Some(error);
	}
}

/// Builds the [`UsageError`] from the first recorded problem, if any.
///
/// `raw_usage` must be the provider's usage payload only (never the whole response body).
pub fn usage_error(raw_usage: Value, parse_error: Option<UsageParseError>) -> Option<UsageError> {
	parse_error.map(|error| UsageError {
		raw_usage: Box::new(raw_usage),
		error,
	})
}

/// Reads the token count at `usage[field]`, saturating instead of overflowing or truncating.
///
/// Absent or `null` reads as `None` with no diagnostic. A number above `i32::MAX` clamps to
/// `i32::MAX` and records [`UsageParseError::ClippedTokenCount`]. A value that is not a
/// non-negative integer (a string, a fraction, a negative number, ...) reads as `None` and
/// records [`UsageParseError::InvalidTokenCount`]. Kept infallible so a bad count never fails
/// a request.
pub fn usage_tokens(usage: &Value, field: &str, parse_error: &mut Option<UsageParseError>) -> Option<i32> {
	let value = usage.get(field)?;
	if value.is_null() {
		return None;
	}
	let Some(number) = value.as_number() else {
		record_usage_error(
			parse_error,
			UsageParseError::InvalidTokenCount {
				field: field.to_string(),
			},
		);
		return None;
	};
	if let Some(count) = number.as_i64() {
		if count < 0 {
			record_usage_error(
				parse_error,
				UsageParseError::InvalidTokenCount {
					field: field.to_string(),
				},
			);
			return None;
		}
		if count > i64::from(i32::MAX) {
			record_usage_error(
				parse_error,
				UsageParseError::ClippedTokenCount {
					field: field.to_string(),
				},
			);
			return Some(i32::MAX);
		}
		return Some(count as i32);
	}
	if number.as_u64().is_some() {
		// A non-negative integer above `i64::MAX`.
		record_usage_error(
			parse_error,
			UsageParseError::ClippedTokenCount {
				field: field.to_string(),
			},
		);
		return Some(i32::MAX);
	}
	// A fraction is not a token count.
	record_usage_error(
		parse_error,
		UsageParseError::InvalidTokenCount {
			field: field.to_string(),
		},
	);
	None
}

/// Sums usage token counts with saturation, never overflowing, panicking, or wrapping.
///
/// Records [`UsageParseError::ClippedTokenTotal`] for `field` when the sum does not fit `i32`.
pub fn sum_usage_tokens(field: &str, counts: &[i32], parse_error: &mut Option<UsageParseError>) -> i32 {
	let total: i64 = counts.iter().map(|&count| i64::from(count)).sum();
	if total > i64::from(i32::MAX) {
		record_usage_error(
			parse_error,
			UsageParseError::ClippedTokenTotal {
				field: field.to_string(),
			},
		);
		i32::MAX
	} else if total < i64::from(i32::MIN) {
		record_usage_error(
			parse_error,
			UsageParseError::ClippedTokenTotal {
				field: field.to_string(),
			},
		);
		i32::MIN
	} else {
		total as i32
	}
}

/// Marks a usage payload that is present but not a JSON object (the shape every adapter parses).
///
/// Returns `true` when the payload is usable (an object).
pub fn ensure_usage_object(usage: &Value, parse_error: &mut Option<UsageParseError>) -> bool {
	if usage.is_object() {
		return true;
	}
	let kind = match usage {
		Value::Null => "null",
		Value::Bool(_) => "boolean",
		Value::Number(_) => "number",
		Value::String(_) => "string",
		Value::Array(_) => "array",
		Value::Object(_) => "object",
	};
	record_usage_error(
		parse_error,
		UsageParseError::InvalidUsagePayload {
			message: format!("usage payload is a JSON {kind}, expected an object"),
		},
	);
	false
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

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	#[test]
	fn test_usage_tokens_absent_or_null_is_silent() -> Result<()> {
		let mut err = None;
		assert_eq!(usage_tokens(&json!({}), "input_tokens", &mut err), None);
		assert_eq!(
			usage_tokens(&json!({"input_tokens": null}), "input_tokens", &mut err),
			None
		);
		assert!(err.is_none(), "absent or null is not a parsing problem");
		Ok(())
	}

	#[test]
	fn test_usage_tokens_non_integer_is_reported() -> Result<()> {
		for value in [json!("10"), json!(2.5), json!(-3), json!(true), json!({"n": 1})] {
			let mut err = None;
			let count = usage_tokens(&json!({"output_tokens": value}), "output_tokens", &mut err);
			assert_eq!(count, None, "value {value} must read as absent");
			assert_eq!(
				err,
				Some(UsageParseError::InvalidTokenCount {
					field: "output_tokens".to_string()
				}),
				"value {value} must be reported"
			);
		}
		Ok(())
	}

	#[test]
	fn test_usage_tokens_above_i32_max_is_clipped_and_reported() -> Result<()> {
		for value in [json!(i64::from(i32::MAX) + 1), json!(u64::MAX)] {
			let mut err = None;
			let count = usage_tokens(&json!({"input_tokens": value}), "input_tokens", &mut err);
			assert_eq!(count, Some(i32::MAX));
			assert_eq!(
				err,
				Some(UsageParseError::ClippedTokenCount {
					field: "input_tokens".to_string()
				})
			);
		}
		Ok(())
	}

	#[test]
	fn test_usage_tokens_in_range_is_not_reported() -> Result<()> {
		let mut err = None;
		assert_eq!(
			usage_tokens(&json!({"input_tokens": i32::MAX}), "input_tokens", &mut err),
			Some(i32::MAX)
		);
		assert_eq!(
			usage_tokens(&json!({"input_tokens": 0}), "input_tokens", &mut err),
			Some(0)
		);
		assert!(err.is_none());
		Ok(())
	}

	#[test]
	fn test_sum_usage_tokens_clip_is_reported_and_extra_entries_are_free() -> Result<()> {
		let mut err = None;
		assert_eq!(sum_usage_tokens("total_tokens", &[i32::MAX - 1, 1], &mut err), i32::MAX);
		assert!(err.is_none(), "a sum that fits exactly is exact");

		let mut err = None;
		assert_eq!(sum_usage_tokens("total_tokens", &[i32::MAX, 1], &mut err), i32::MAX);
		assert_eq!(
			err,
			Some(UsageParseError::ClippedTokenTotal {
				field: "total_tokens".to_string()
			})
		);
		Ok(())
	}

	#[test]
	fn test_ensure_usage_object_reports_non_object_payloads() -> Result<()> {
		let mut err = None;
		assert!(ensure_usage_object(&json!({"input_tokens": 1}), &mut err));
		assert!(err.is_none());

		for value in [json!(null), json!([1, 2]), json!("usage"), json!(5), json!(true)] {
			let mut err = None;
			assert!(!ensure_usage_object(&value, &mut err), "value {value} is not an object");
			assert!(matches!(err, Some(UsageParseError::InvalidUsagePayload { .. })));
		}
		Ok(())
	}

	#[test]
	fn test_usage_error_keeps_only_the_usage_payload() -> Result<()> {
		let raw = json!({"input_tokens": "ten"});
		let err = UsageError {
			raw_usage: Box::new(raw.clone()),
			error: UsageParseError::InvalidTokenCount {
				field: "input_tokens".to_string(),
			},
		};
		assert_eq!(err.raw_usage.as_ref(), &raw);
		Ok(())
	}
}

// endregion: --- Tests
