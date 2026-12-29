use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

/// Normalized token usage across providers (OpenAI-compatible).
///
/// - Deserialization treats 0 as None for cross-provider consistency. OpenAI often returns 0 for non-applicable counters.
///
/// - `prompt_tokens` and `completion_tokens` are the total input/output tokens. The corresponding `*_details` carry provider-specific breakdowns.
///
/// - Gemini: `candidatesTokenCount` excludes "thoughts" (reasoning) tokens. We normalize:
///   `completion_tokens = candidatesTokenCount + thoughts_token_count`, and
///   `completion_tokens_details.reasoning_tokens = thoughts_token_count`.
#[skip_serializing_none]
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
	/// Total input tokens (formerly `input_tokens`).
	pub prompt_tokens: Option<i32>,
	pub prompt_tokens_details: Option<PromptTokensDetails>,

	/// Total output (completion) tokens.
	pub completion_tokens: Option<i32>,
	pub completion_tokens_details: Option<CompletionTokensDetails>,

	/// Total tokens as reported by the API, or computed as prompt + completion
	/// (including cache read/creation tokens when applicable).
	pub total_tokens: Option<i32>,

	/// Non-fatal usage parsing problem reported by the adapter, if any.
	///
	/// `None` when the usage was valid or absent. When the provider sent malformed usage, the
	/// response is still returned with whatever counts could be read, and the problem is
	/// described here instead of failing the call or the stream.
	pub error: Option<UsageError>,
}

impl Usage {
	/// Remove detail objects that contain only `None` fields.
	pub fn compact_details(&mut self) {
		if self.prompt_tokens_details.as_ref().is_some_and(|d| d.is_empty()) {
			self.prompt_tokens_details = None;
		}

		if self.completion_tokens_details.as_ref().is_some_and(|d| d.is_empty()) {
			self.completion_tokens_details = None;
		}
	}
}

/// A non-fatal usage parsing problem kept alongside an otherwise usable response.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageError {
	/// The provider's usage payload, as received (only the usage object, not the whole response).
	///
	/// The library never logs this automatically. Boxed to keep [`Usage`] small, since it is
	/// carried in stream events.
	pub raw_usage: Box<serde_json::Value>,
	/// What was wrong with the payload.
	pub error: UsageParseError,
}

/// The kind of usage parsing problem recorded in [`UsageError`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UsageParseError {
	/// A usage field carried a value that is not a token count (e.g. a string or a fraction).
	InvalidTokenCount {
		/// Field name within the usage payload.
		field: String,
	},
	/// A token count was above `i32::MAX` and was clamped to `i32::MAX`.
	ClippedTokenCount {
		/// Field name within the usage payload.
		field: String,
	},
	/// A token count sum did not fit `i32` (it overflowed `i32::MAX`) and was clamped.
	ClippedTokenTotal {
		/// Human-readable name of the total that was clipped (e.g. `total_tokens`).
		field: String,
	},
	/// The usage payload could not be deserialized as a usage object (e.g. wrong shape or type).
	InvalidUsagePayload {
		/// Deserializer error message.
		message: String,
	},
}

/// Breakdown of cache creation tokens by TTL.
#[skip_serializing_none]
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheCreationDetails {
	/// Tokens written to 5-minute ephemeral cache.
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub ephemeral_5m_tokens: Option<i32>,
	/// Tokens written to 1-hour ephemeral cache.
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub ephemeral_1h_tokens: Option<i32>,
}

impl CacheCreationDetails {
	/// True if all fields are `None`.
	pub fn is_empty(&self) -> bool {
		self.ephemeral_5m_tokens.is_none() && self.ephemeral_1h_tokens.is_none()
	}
}

#[skip_serializing_none]
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptTokensDetails {
	/// Anthropic: `cache_creation_input_tokens`.
	/// Tokens used to build the cache (not yet cached). These may incur a small surcharge; subsequent requests benefit via `cached_tokens`.
	#[serde(alias = "cache_write_tokens", default, deserialize_with = "crate::support::zero_as_none")]
	pub cache_creation_tokens: Option<i32>,
	/// Breakdown of cache creation tokens by TTL (5m vs 1h).
	/// Only populated when the provider returns TTL-specific breakdown.
	pub cache_creation_details: Option<CacheCreationDetails>,
	/// Anthropic: `cache_read_input_tokens`.
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub cached_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub audio_tokens: Option<i32>,
}

impl PromptTokensDetails {
	/// True if all fields are `None`.
	pub fn is_empty(&self) -> bool {
		self.cache_creation_tokens.is_none()
			&& self.cache_creation_details.as_ref().map(|d| d.is_empty()).unwrap_or(true)
			&& self.cached_tokens.is_none()
			&& self.audio_tokens.is_none()
	}
}

#[skip_serializing_none]
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionTokensDetails {
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub accepted_prediction_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub rejected_prediction_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub reasoning_tokens: Option<i32>,
	#[serde(default, deserialize_with = "crate::support::zero_as_none")]
	pub audio_tokens: Option<i32>,
}

impl CompletionTokensDetails {
	/// True if all fields are `None`.
	pub fn is_empty(&self) -> bool {
		self.accepted_prediction_tokens.is_none()
			&& self.rejected_prediction_tokens.is_none()
			&& self.reasoning_tokens.is_none()
			&& self.audio_tokens.is_none()
	}
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::{Usage, UsageError, UsageParseError};
	use serde_json::json;

	#[test]
	fn test_deserializes_openai_cache_write_tokens() -> Result<(), serde_json::Error> {
		let usage: Usage = serde_json::from_value(json!({
			"prompt_tokens_details": {
				"cache_write_tokens": 123,
				"cached_tokens": 456
			}
		}))?;

		assert_eq!(
			usage
				.prompt_tokens_details
				.as_ref()
				.and_then(|details| details.cache_creation_tokens),
			Some(123)
		);
		assert_eq!(
			usage.prompt_tokens_details.as_ref().and_then(|details| details.cached_tokens),
			Some(456)
		);

		let serialized = serde_json::to_value(&usage)?;
		assert_eq!(serialized["prompt_tokens_details"]["cache_creation_tokens"], 123);
		assert!(serialized["prompt_tokens_details"].get("cache_write_tokens").is_none());

		Ok(())
	}

	#[test]
	fn test_openai_cache_write_tokens_zero_is_none() -> Result<(), serde_json::Error> {
		let usage: Usage = serde_json::from_value(json!({
			"prompt_tokens_details": {
				"cache_write_tokens": 0
			}
		}))?;

		assert!(
			usage
				.prompt_tokens_details
				.as_ref()
				.and_then(|details| details.cache_creation_tokens)
				.is_none()
		);

		Ok(())
	}

	#[test]
	fn test_usage_error_is_omitted_when_none_and_round_trips_when_present() -> Result<(), serde_json::Error> {
		let usage = Usage {
			prompt_tokens: Some(10),
			total_tokens: Some(10),
			error: None,
			..Default::default()
		};
		let serialized = serde_json::to_value(&usage)?;
		assert!(serialized.get("error").is_none(), "None error must be omitted");

		let usage = Usage {
			prompt_tokens: Some(10),
			error: Some(UsageError {
				raw_usage: Box::new(json!({"prompt_tokens": "ten"})),
				error: UsageParseError::InvalidTokenCount {
					field: "prompt_tokens".to_string(),
				},
			}),
			..Default::default()
		};
		let serialized = serde_json::to_value(&usage)?;
		let reparsed: Usage = serde_json::from_value(serialized)?;
		assert_eq!(reparsed, usage);
		Ok(())
	}

	#[test]
	fn test_existing_usage_json_without_error_still_deserializes() -> Result<(), serde_json::Error> {
		let usage: Usage = serde_json::from_value(json!({
			"prompt_tokens": 5,
			"completion_tokens": 7,
			"total_tokens": 12
		}))?;
		assert_eq!(usage.prompt_tokens, Some(5));
		assert!(usage.error.is_none());
		Ok(())
	}
}

// endregion: --- Tests
