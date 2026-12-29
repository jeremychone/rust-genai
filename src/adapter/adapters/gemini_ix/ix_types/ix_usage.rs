use crate::adapter::adapters::support::{
	ensure_usage_object, record_usage_error, sum_usage_tokens, usage_error, usage_tokens,
};
use crate::chat::{CompletionTokensDetails, PromptTokensDetails, Usage, UsageError, UsageParseError};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

/// Token usage as reported by the Interactions API.
///
/// DOC: <https://ai.google.dev/api/interactions#Resource:Interaction> (`usage`)
#[skip_serializing_none]
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(from = "serde_json::Value")]
pub struct IxUsage {
	pub total_input_tokens: Option<i32>,

	/// Input tokens split by modality. The audio share feeds `PromptTokensDetails::audio_tokens`.
	#[serde(default)]
	pub input_tokens_by_modality: Vec<IxModalityTokens>,

	pub total_cached_tokens: Option<i32>,

	pub total_output_tokens: Option<i32>,

	/// Output tokens split by modality. The audio share feeds `CompletionTokensDetails::audio_tokens`.
	#[serde(default)]
	pub output_tokens_by_modality: Vec<IxModalityTokens>,

	pub total_thought_tokens: Option<i32>,

	pub total_tool_use_tokens: Option<i32>,

	/// Server-side tool input (search results, fetched pages) split by modality. Counted as prompt input.
	#[serde(default)]
	pub tool_use_tokens_by_modality: Vec<IxModalityTokens>,

	pub total_tokens: Option<i32>,

	/// Usage parsing problem kept alongside the usable counts, if any.
	#[serde(skip)]
	pub error: Option<UsageError>,
	/// The provider's usage payload, kept to report normalization problems found later.
	#[serde(skip)]
	pub raw_usage: Option<serde_json::Value>,
}

impl From<serde_json::Value> for IxUsage {
	/// Deserializes usage leniently: a malformed count is dropped and recorded in
	/// [`IxUsage::error`] instead of failing the whole interaction.
	fn from(usage_value: serde_json::Value) -> Self {
		if usage_value.is_null() {
			return IxUsage::default();
		}
		let raw_usage = usage_value.clone();
		let mut parse_error: Option<UsageParseError> = None;
		if !ensure_usage_object(&usage_value, &mut parse_error) {
			return IxUsage {
				error: usage_error(raw_usage, parse_error),
				..Default::default()
			};
		}

		let modality = |field: &str, parse_error: &mut Option<UsageParseError>| -> Vec<IxModalityTokens> {
			let Some(value) = usage_value.get(field) else {
				return Vec::new();
			};
			if value.is_null() {
				return Vec::new();
			}
			match serde_json::from_value::<Vec<IxModalityTokens>>(value.clone()) {
				Ok(entries) => entries,
				Err(_) => {
					record_usage_error(
						parse_error,
						UsageParseError::InvalidUsagePayload {
							message: format!("usage field `{field}` is not a list of modality token counts"),
						},
					);
					Vec::new()
				}
			}
		};

		IxUsage {
			total_input_tokens: usage_tokens(&usage_value, "total_input_tokens", &mut parse_error),
			input_tokens_by_modality: modality("input_tokens_by_modality", &mut parse_error),
			total_cached_tokens: usage_tokens(&usage_value, "total_cached_tokens", &mut parse_error),
			total_output_tokens: usage_tokens(&usage_value, "total_output_tokens", &mut parse_error),
			output_tokens_by_modality: modality("output_tokens_by_modality", &mut parse_error),
			total_thought_tokens: usage_tokens(&usage_value, "total_thought_tokens", &mut parse_error),
			total_tool_use_tokens: usage_tokens(&usage_value, "total_tool_use_tokens", &mut parse_error),
			tool_use_tokens_by_modality: modality("tool_use_tokens_by_modality", &mut parse_error),
			total_tokens: usage_tokens(&usage_value, "total_tokens", &mut parse_error),
			error: usage_error(raw_usage.clone(), parse_error),
			raw_usage: Some(raw_usage),
		}
	}
}

/// Token count for one modality.
///
/// DOC: <https://ai.google.dev/api/interactions#Resource:Usage> (`*_tokens_by_modality`)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IxModalityTokens {
	/// `text | image | audio | video | document`. Kept as a string so a new modality cannot break parsing.
	pub modality: String,

	#[serde(default)]
	pub tokens: i32,
}

impl From<IxUsage> for Usage {
	fn from(ix_usage: IxUsage) -> Self {
		let IxUsage {
			total_input_tokens,
			input_tokens_by_modality,
			total_cached_tokens,
			total_output_tokens,
			output_tokens_by_modality,
			total_thought_tokens,
			total_tool_use_tokens,
			tool_use_tokens_by_modality,
			total_tokens,
			error,
			raw_usage,
		} = ix_usage;
		let mut parse_error: Option<UsageParseError> = None;

		let prompt_tokens = match (total_input_tokens, total_tool_use_tokens) {
			(Some(input), Some(tool_use)) => {
				Some(sum_usage_tokens("prompt_tokens", &[input, tool_use], &mut parse_error))
			}
			(None, Some(tool_use)) => Some(tool_use),
			(input, None) => input,
		};

		let cached_tokens = total_cached_tokens.filter(|tokens| *tokens > 0);
		let prompt_audio_tokens = modality_tokens(&[&input_tokens_by_modality, &tool_use_tokens_by_modality], "audio");
		let prompt_tokens_details =
			(cached_tokens.is_some() || prompt_audio_tokens.is_some()).then_some(PromptTokensDetails {
				cache_creation_tokens: None,
				cache_creation_details: None,
				cached_tokens,
				audio_tokens: prompt_audio_tokens,
			});

		let reasoning_tokens = total_thought_tokens.filter(|tokens| *tokens > 0);
		let completion_audio_tokens = modality_tokens(&[&output_tokens_by_modality], "audio");

		// As with `generateContent`, `total_thought_tokens` is NOT included in `total_output_tokens`.
		let completion_tokens = match (total_output_tokens, reasoning_tokens) {
			(Some(output), Some(thought)) => Some(sum_usage_tokens(
				"completion_tokens",
				&[output, thought],
				&mut parse_error,
			)),
			(None, Some(thought)) => Some(thought),
			(output, None) => output,
		};
		let completion_tokens_details =
			(reasoning_tokens.is_some() || completion_audio_tokens.is_some()).then_some(CompletionTokensDetails {
				accepted_prediction_tokens: None,
				rejected_prediction_tokens: None,
				reasoning_tokens,
				audio_tokens: completion_audio_tokens,
			});

		// The reported total wins; the computed sum is only a fallback when both halves are known.
		let total_tokens = total_tokens.or_else(|| {
			prompt_tokens
				.zip(completion_tokens)
				.map(|(prompt, completion)| sum_usage_tokens("total_tokens", &[prompt, completion], &mut parse_error))
		});

		let error = error.or_else(|| {
			parse_error.map(|parse_error| UsageError {
				raw_usage: Box::new(raw_usage.clone().unwrap_or(serde_json::Value::Null)),
				error: parse_error,
			})
		});

		Usage {
			prompt_tokens,
			prompt_tokens_details,
			completion_tokens,
			completion_tokens_details,
			total_tokens,
			error,
		}
	}
}

// region:    --- Support

/// Sums the tokens of one modality across the given breakdowns. `None` when absent or zero.
fn modality_tokens(breakdowns: &[&[IxModalityTokens]], modality: &str) -> Option<i32> {
	let total: i32 = breakdowns
		.iter()
		.flat_map(|entries| entries.iter())
		.filter(|entry| entry.modality == modality)
		.map(|entry| entry.tokens)
		.sum();
	(total > 0).then_some(total)
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "ix_usage_tests.rs"]
mod tests;

// endregion: --- Tests
