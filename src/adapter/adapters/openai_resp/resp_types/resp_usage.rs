use crate::adapter::adapters::support::{ensure_usage_object, record_usage_error, usage_error, usage_tokens};
use crate::chat::{CompletionTokensDetails, PromptTokensDetails, Usage, UsageError, UsageParseError};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

/// Normalized token usage across providers (OpenAI-compatible).
///
/// - Deserialization treats 0 as None for cross-provider consistency. OpenAI often returns 0 for non-applicable counters.
///
/// - `prompt_tokens` and `output_tokens` are the total input/output tokens. The corresponding `*_details` carry provider-specific breakdowns.
///
/// - Gemini: `candidatesTokenCount` excludes "thoughts" (reasoning) tokens. We normalize:
///   `output_tokens = candidatesTokenCount + thoughts_token_count`, and
///   `output_tokens_details.reasoning_tokens = thoughts_token_count`.
#[skip_serializing_none]
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(from = "serde_json::Value")]
pub struct RespUsage {
	/// Total input tokens (formerly `input_tokens`).
	pub input_tokens: Option<i32>,
	pub input_tokens_details: Option<InputTokensDetails>,

	/// Total output (completion) tokens.
	pub output_tokens: Option<i32>,
	pub output_tokens_details: Option<OutputTokensDetails>,

	/// Total tokens as reported by the API, or computed as prompt + completion
	/// (including cache read/creation tokens when applicable).
	pub total_tokens: Option<i32>,

	/// Usage parsing problem kept alongside the usable counts, if any.
	#[serde(skip)]
	pub error: Option<UsageError>,
}

impl RespUsage {
	/// Remove detail objects that contain only `None` fields.
	pub fn compact_details(&mut self) {
		if self.input_tokens_details.as_ref().is_some_and(|d| d.is_empty()) {
			self.input_tokens_details = None;
		}

		if self.output_tokens_details.as_ref().is_some_and(|d| d.is_empty()) {
			self.output_tokens_details = None;
		}
	}
}

/// Zero counts are reported as `None` (OpenAI's convention for non-applicable counters).
fn nonzero(count: Option<i32>) -> Option<i32> {
	count.filter(|count| *count != 0)
}

impl From<serde_json::Value> for RespUsage {
	/// Deserializes usage leniently: a malformed count is dropped and recorded in
	/// [`RespUsage::error`] instead of failing the whole response or stream event.
	fn from(usage_value: serde_json::Value) -> Self {
		if usage_value.is_null() {
			return RespUsage::default();
		}
		let raw_usage = usage_value.clone();
		let mut parse_error: Option<UsageParseError> = None;
		if !ensure_usage_object(&usage_value, &mut parse_error) {
			return RespUsage {
				error: usage_error(raw_usage, parse_error),
				..Default::default()
			};
		}

		let input_tokens = nonzero(usage_tokens(&usage_value, "input_tokens", &mut parse_error));
		let output_tokens = nonzero(usage_tokens(&usage_value, "output_tokens", &mut parse_error));
		let total_tokens = nonzero(usage_tokens(&usage_value, "total_tokens", &mut parse_error));

		let input_tokens_details =
			details_object(&usage_value, "input_tokens_details", &mut parse_error).map(|details| InputTokensDetails {
				cache_write_tokens: nonzero(usage_tokens(details, "cache_write_tokens", &mut parse_error)),
				cached_tokens: nonzero(usage_tokens(details, "cached_tokens", &mut parse_error)),
				audio_tokens: nonzero(usage_tokens(details, "audio_tokens", &mut parse_error)),
			});

		let output_tokens_details =
			details_object(&usage_value, "output_tokens_details", &mut parse_error).map(|details| {
				OutputTokensDetails {
					accepted_prediction_tokens: nonzero(usage_tokens(
						details,
						"accepted_prediction_tokens",
						&mut parse_error,
					)),
					rejected_prediction_tokens: nonzero(usage_tokens(
						details,
						"rejected_prediction_tokens",
						&mut parse_error,
					)),
					reasoning_tokens: nonzero(usage_tokens(details, "reasoning_tokens", &mut parse_error)),
					audio_tokens: nonzero(usage_tokens(details, "audio_tokens", &mut parse_error)),
				}
			});

		let mut usage = RespUsage {
			input_tokens,
			input_tokens_details,
			output_tokens,
			output_tokens_details,
			total_tokens,
			error: usage_error(raw_usage, parse_error),
		};
		usage.compact_details();
		usage
	}
}

/// Returns the details object at `usage[key]`, if present and an object.
///
/// A present, non-object value is recorded as a usage parsing problem instead of failing.
fn details_object<'a>(
	usage: &'a serde_json::Value,
	key: &str,
	parse_error: &mut Option<UsageParseError>,
) -> Option<&'a serde_json::Value> {
	let value = usage.get(key)?;
	if value.is_null() {
		return None;
	}
	if value.is_object() {
		return Some(value);
	}
	record_usage_error(
		parse_error,
		UsageParseError::InvalidUsagePayload {
			message: format!("usage field `{key}` is not an object"),
		},
	);
	None
}

#[skip_serializing_none]
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct InputTokensDetails {
	/// Anthropic: `cache_creation_input_tokens`.
	/// Tokens used to build the cache (not yet cached). These may incur a small surcharge; subsequent requests benefit via `cached_tokens`.
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub cache_write_tokens: Option<i32>,
	/// Anthropic: `cache_read_input_tokens`.
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub cached_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub audio_tokens: Option<i32>,
}

impl InputTokensDetails {
	/// True if all fields are `None`.
	pub fn is_empty(&self) -> bool {
		self.cache_write_tokens.is_none() && self.cached_tokens.is_none() && self.audio_tokens.is_none()
	}
}

#[skip_serializing_none]
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct OutputTokensDetails {
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub accepted_prediction_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub rejected_prediction_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub reasoning_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub audio_tokens: Option<i32>,
}

impl OutputTokensDetails {
	/// True if all fields are `None`.
	pub fn is_empty(&self) -> bool {
		self.accepted_prediction_tokens.is_none()
			&& self.rejected_prediction_tokens.is_none()
			&& self.reasoning_tokens.is_none()
			&& self.audio_tokens.is_none()
	}
}

// region:    --- Intos

impl From<InputTokensDetails> for PromptTokensDetails {
	fn from(value: InputTokensDetails) -> Self {
		PromptTokensDetails {
			cache_creation_tokens: value.cache_write_tokens,
			cache_creation_details: None,
			cached_tokens: value.cached_tokens,
			audio_tokens: value.audio_tokens,
		}
	}
}

impl From<OutputTokensDetails> for CompletionTokensDetails {
	fn from(value: OutputTokensDetails) -> Self {
		CompletionTokensDetails {
			accepted_prediction_tokens: value.accepted_prediction_tokens,
			rejected_prediction_tokens: value.rejected_prediction_tokens,
			reasoning_tokens: value.reasoning_tokens,
			audio_tokens: value.audio_tokens,
		}
	}
}

impl From<RespUsage> for Usage {
	fn from(value: RespUsage) -> Self {
		Usage {
			prompt_tokens: value.input_tokens,
			prompt_tokens_details: value.input_tokens_details.map(Into::into),
			completion_tokens: value.output_tokens,
			completion_tokens_details: value.output_tokens_details.map(Into::into),
			total_tokens: value.total_tokens,
			error: value.error,
		}
	}
}

// endregion: --- Intos

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::RespUsage;
	use crate::chat::Usage;
	use serde_json::json;

	#[test]
	fn test_resp_usage_deserializes_openai_cache_write_tokens() -> Result<(), serde_json::Error> {
		let usage: RespUsage = serde_json::from_value(json!({
			"input_tokens_details": {
				"cache_write_tokens": 77
			}
		}))?;
		let normalized: Usage = usage.into();

		assert_eq!(
			normalized
				.prompt_tokens_details
				.as_ref()
				.and_then(|details| details.cache_creation_tokens),
			Some(77)
		);

		Ok(())
	}

	#[test]
	fn test_resp_usage_malformed_count_keeps_valid_counts() -> Result<(), serde_json::Error> {
		let usage: RespUsage = serde_json::from_value(json!({
			"input_tokens": 20,
			"output_tokens": "many",
			"total_tokens": 35
		}))?;
		let normalized: Usage = usage.into();
		assert_eq!(normalized.prompt_tokens, Some(20));
		assert_eq!(normalized.completion_tokens, None);
		assert_eq!(normalized.total_tokens, Some(35));
		let error = normalized.error.as_ref().expect("usage error expected");
		assert_eq!(
			error.error,
			crate::chat::UsageParseError::InvalidTokenCount {
				field: "output_tokens".to_string()
			}
		);
		assert_eq!(error.raw_usage["output_tokens"], "many");
		Ok(())
	}

	#[test]
	fn test_resp_usage_non_object_payload_is_reported() -> Result<(), serde_json::Error> {
		let usage: RespUsage = serde_json::from_value(json!("oops"))?;
		let normalized: Usage = usage.into();
		assert!(normalized.prompt_tokens.is_none());
		let error = normalized.error.as_ref().expect("usage error expected");
		assert!(matches!(
			error.error,
			crate::chat::UsageParseError::InvalidUsagePayload { .. }
		));
		Ok(())
	}

	#[test]
	fn test_resp_usage_valid_payload_has_no_error() -> Result<(), serde_json::Error> {
		let usage: RespUsage = serde_json::from_value(json!({
			"input_tokens": 20, "output_tokens": 15, "total_tokens": 35
		}))?;
		let normalized: Usage = usage.into();
		assert_eq!(normalized.prompt_tokens, Some(20));
		assert!(normalized.error.is_none());
		Ok(())
	}
}

// endregion: --- Tests
