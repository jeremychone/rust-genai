//! This is support implementation of the Ollama Adapter which can also be called by other Ollama Adapter Variants

use super::OllamaAdapter;
use crate::Headers;
use crate::adapter::AdapterKind;
use crate::adapter::adapters::support::{sum_usage_tokens, usage_error, usage_tokens};
use crate::chat::{
	Binary, BinarySource, ChatRequest, ChatResponseFormat, ContentPart, PromptTokensDetails, Tool, ToolName, Usage,
	UsageParseError,
};
use crate::resolver::Endpoint;
use crate::webc::WebClient;
use crate::{Error, Result};
use serde_json::{Value, json};
use value_ext::JsonValueExt;

/// Support functions for other adapters that share Ollama APIs
impl OllamaAdapter {
	/// The value of Ollama's top-level `format` param for a response format: `"json"` for JSON mode,
	/// or the JSON Schema itself for structured output.
	/// See <https://docs.ollama.com/capabilities/structured-outputs>
	pub(in crate::adapter::adapters) fn response_format_to_format(format: &ChatResponseFormat) -> Value {
		match format {
			ChatResponseFormat::JsonMode => json!("json"),
			ChatResponseFormat::JsonSpec(spec) => spec.schema.clone(),
		}
	}

	pub(in crate::adapter::adapters) async fn list_model_names(
		adapter_kind: AdapterKind,
		endpoint: Endpoint,
		headers: Headers,
		web_client: &WebClient,
	) -> Result<Vec<String>> {
		let base_url = endpoint.base_url();
		let url = format!("{base_url}api/tags");

		let mut res = web_client
			.do_get(&url, &headers)
			.await
			.map_err(|webc_error| Error::WebAdapterCall {
				adapter_kind,
				webc_error,
			})?;

		let mut models: Vec<String> = Vec::new();

		if let Value::Array(models_value) = res.body.x_take("models")? {
			for mut model in models_value {
				let model_name: String = model.x_take("name")?;
				models.push(model_name);
			}
		} else {
			// TODO: Need to add tracing
			// error!("OllamaAdapter::list_models did not have any models {res:?}");
		}

		Ok(models)
	}

	/// Extracts only Ollama's token-count fields from a response body.
	///
	/// Ollama reports counts at the body root (next to the content), so this keeps the
	/// `raw_usage` diagnostic payload limited to the usage fields.
	pub(in crate::adapter::adapters) fn usage_payload(body: &Value) -> Value {
		const FIELDS: [&str; 3] = ["prompt_eval_count", "prompt_eval_cached_count", "eval_count"];
		let mut payload = serde_json::Map::new();
		for field in FIELDS {
			if let Some(value) = body.get(field) {
				payload.insert(field.to_string(), value.clone());
			}
		}
		Value::Object(payload)
	}

	pub(in crate::adapter::adapters) fn into_usage(body: &Value) -> Usage {
		let raw_usage = Self::usage_payload(body);
		let mut parse_error: Option<UsageParseError> = None;

		let prompt_tokens = usage_tokens(body, "prompt_eval_count", &mut parse_error);
		// `prompt_eval_cached_count` is the subset of the prompt tokens served
		// from the KV cache; `prompt_eval_count` remains the full input count.
		// Ref: https://docs.ollama.com/api/usage
		let cached_tokens = usage_tokens(body, "prompt_eval_cached_count", &mut parse_error).filter(|v| *v > 0);
		let completion_tokens = usage_tokens(body, "eval_count", &mut parse_error);
		let total_tokens = match (prompt_tokens, completion_tokens) {
			(Some(p), Some(c)) => Some(sum_usage_tokens("total_tokens", &[p, c], &mut parse_error)),
			_ => None,
		};

		Usage {
			prompt_tokens,
			prompt_tokens_details: cached_tokens.map(|n| PromptTokensDetails {
				cached_tokens: Some(n),
				..Default::default()
			}),
			completion_tokens,
			total_tokens,
			error: usage_error(raw_usage, parse_error),
			..Default::default()
		}
	}

	/// Takes the GenAI ChatMessages and constructs the JSON Messages for Ollama.
	pub(in crate::adapter::adapters) fn into_ollama_request_parts(chat_req: ChatRequest) -> Result<OllamaRequestParts> {
		let mut messages = Vec::new();

		// -- System
		if let Some(system) = chat_req.system {
			messages.push(json!({
				"role": "system",
				"content": system,
			}));
		}

		// -- Messages
		for msg in chat_req.messages {
			let mut ollama_msg = json!({
				"role": msg.role.to_string().to_lowercase(),
			});

			let mut content = String::new();
			let mut images = Vec::new();
			let mut tool_calls = Vec::new();
			// Ollama takes one `tool` message per tool result, so each response gets its own message.
			let mut tool_responses = Vec::new();

			for part in msg.content {
				match part {
					ContentPart::Text(txt) => content.push_str(&txt),
					ContentPart::Binary(Binary {
						content_type,
						source: BinarySource::Base64(data),
						..
					}) if content_type.starts_with("image/") => {
						// Note: Ollama native API expects images in base64 format in a field named "images" as an array.
						images.push(data);
					}
					ContentPart::ToolCall(tool_call) => {
						tool_calls.push(json!({
							"function": {
								"name": tool_call.fn_name,
								"arguments": tool_call.fn_arguments,
							}
						}));
					}
					ContentPart::ToolResponse(tr) => {
						// Note: Ollama native API expects role "tool" for tool response
						tool_responses.push(json!({
							"role": "tool",
							"content": tr.content,
						}));
					}
					_ => {}
				}
			}

			let has_tool_responses = !tool_responses.is_empty();
			messages.extend(tool_responses);
			if has_tool_responses && content.is_empty() && images.is_empty() && tool_calls.is_empty() {
				continue;
			}

			if !content.is_empty() {
				ollama_msg.x_insert("content", content)?;
			}
			if !images.is_empty() {
				ollama_msg.x_insert("images", images)?;
			}
			if !tool_calls.is_empty() {
				ollama_msg.x_insert("tool_calls", tool_calls)?;
			}

			messages.push(ollama_msg);
		}

		// -- Tools
		let tools = chat_req
			.tools
			.map(|tools| tools.into_iter().map(Self::tool_to_ollama_tool).collect::<Result<Vec<Value>>>())
			.transpose()?;

		Ok(OllamaRequestParts { messages, tools })
	}

	pub(in crate::adapter::adapters) fn tool_to_ollama_tool(tool: Tool) -> Result<Value> {
		let Tool {
			name,
			description,
			schema,
			..
		} = tool;

		let name = match name {
			ToolName::WebSearch => "web_search".to_string(),
			ToolName::Custom(name) => name,
		};

		let mut tool_value = json!({
			"type": "function",
			"function": {
				"name": name,
			}
		});

		if let Some(description) = description {
			tool_value.x_insert("/function/description", description)?;
		}
		if let Some(parameters) = schema {
			tool_value.x_insert("/function/parameters", parameters)?;
		}

		Ok(tool_value)
	}
}

pub(in crate::adapter::adapters) struct OllamaRequestParts {
	pub messages: Vec<Value>,
	pub tools: Option<Vec<Value>>,
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_into_usage_with_cached_tokens() {
		// -- Setup & Fixtures
		let body = json!({
			"model": "qwen3",
			"done": true,
			"done_reason": "stop",
			"prompt_eval_count": 21,
			"prompt_eval_cached_count": 17,
			"eval_count": 40
		});

		// -- Exec
		let usage = OllamaAdapter::into_usage(&body);

		// -- Check
		assert_eq!(
			usage.prompt_tokens,
			Some(21),
			"prompt_eval_count is the full input count"
		);
		assert_eq!(usage.completion_tokens, Some(40));
		assert_eq!(usage.total_tokens, Some(61));
		assert!(usage.prompt_tokens_details.is_some(), "details should be set");
		let details = usage.prompt_tokens_details.unwrap_or_default();
		assert_eq!(details.cached_tokens, Some(17));
		assert_eq!(details.cache_creation_tokens, None);
		assert!(details.cache_creation_details.is_none());
		assert_eq!(details.audio_tokens, None);
	}

	#[test]
	fn test_into_usage_without_cached_field_has_no_details() {
		// -- Setup & Fixtures
		let body = json!({
			"model": "qwen3",
			"done": true,
			"prompt_eval_count": 21,
			"eval_count": 40
		});

		// -- Exec
		let usage = OllamaAdapter::into_usage(&body);

		// -- Check
		assert_eq!(usage.prompt_tokens, Some(21));
		assert!(
			usage.prompt_tokens_details.is_none(),
			"no cached field means no details"
		);
	}

	#[test]
	fn test_into_usage_zero_cached_tokens_yields_no_details() {
		// -- Setup & Fixtures
		// A cached count of 0 is normalized away (zero-as-none), like other adapters.
		let body = json!({
			"model": "qwen3",
			"done": true,
			"prompt_eval_count": 21,
			"prompt_eval_cached_count": 0,
			"eval_count": 40
		});

		// -- Exec
		let usage = OllamaAdapter::into_usage(&body);

		// -- Check
		assert_eq!(usage.prompt_tokens, Some(21));
		assert!(
			usage.prompt_tokens_details.is_none(),
			"cached count 0 must not produce details"
		);
	}

	#[test]
	fn test_into_ollama_request_parts_sends_each_tool_response() -> Result<()> {
		use crate::chat::{ChatMessage, ToolCall, ToolResponse};

		// -- Setup & Fixtures
		let tool_calls = vec![
			ToolCall {
				call_id: "call_1".to_string(),
				fn_name: "get_weather".to_string(),
				fn_arguments: json!({"city": "Paris"}),
				thought_signatures: None,
			},
			ToolCall {
				call_id: "call_2".to_string(),
				fn_name: "get_weather".to_string(),
				fn_arguments: json!({"city": "Tokyo"}),
				thought_signatures: None,
			},
		];
		let tool_responses = vec![
			ToolResponse::new("call_1", r#"{"temp": 18}"#),
			ToolResponse::new("call_2", r#"{"temp": 25}"#),
		];
		let chat_req = ChatRequest::new(vec![
			ChatMessage::user("Weather in Paris and Tokyo?"),
			ChatMessage::from(tool_calls),
			ChatMessage::from(tool_responses),
		]);

		// -- Exec
		let OllamaRequestParts { messages, .. } = OllamaAdapter::into_ollama_request_parts(chat_req)?;

		// -- Check
		assert_eq!(messages.len(), 4, "one message per tool response");
		assert_eq!(
			messages.get(2),
			Some(&json!({"role": "tool", "content": r#"{"temp": 18}"#}))
		);
		assert_eq!(
			messages.get(3),
			Some(&json!({"role": "tool", "content": r#"{"temp": 25}"#}))
		);

		Ok(())
	}

	#[test]
	fn test_response_format_to_format() {
		use crate::chat::JsonSpec;

		// -- Setup & Fixtures
		let schema = json!({"type": "object", "properties": {"city": {"type": "string"}}, "required": ["city"]});

		// -- Exec & Check
		assert_eq!(
			OllamaAdapter::response_format_to_format(&ChatResponseFormat::JsonMode),
			json!("json")
		);
		assert_eq!(
			OllamaAdapter::response_format_to_format(&ChatResponseFormat::JsonSpec(JsonSpec::new(
				"place",
				schema.clone()
			))),
			schema
		);
	}

	#[test]
	fn test_json_spec_is_sent_as_format_by_both_ollama_adapters() -> Result<()> {
		use crate::ModelIden;
		use crate::ServiceTarget;
		use crate::adapter::adapters::ollama_cloud::OllamaCloudAdapter;
		use crate::adapter::{Adapter, AdapterKind, ServiceType};
		use crate::chat::{ChatMessage, ChatOptions, ChatOptionsSet, JsonSpec};
		use crate::resolver::AuthData;

		// -- Setup & Fixtures
		let schema = json!({"type": "object", "properties": {"city": {"type": "string"}}, "required": ["city"]});
		let chat_options = ChatOptions::default().with_response_format(JsonSpec::new("place", schema.clone()));
		let req = || ChatRequest::new(vec![ChatMessage::user("Where is Cairo?")]);

		// -- Exec & Check
		let local = OllamaAdapter::to_web_request_data(
			ServiceTarget {
				endpoint: OllamaAdapter::default_endpoint(AdapterKind::Ollama),
				auth: AuthData::from_single("unused"),
				model: ModelIden::new(AdapterKind::Ollama, "fixture-model"),
			},
			ServiceType::Chat,
			req(),
			ChatOptionsSet::default().with_chat_options(Some(&chat_options)),
		)?;
		assert_eq!(local.payload["format"], schema);

		let cloud = OllamaCloudAdapter::to_web_request_data(
			ServiceTarget {
				endpoint: OllamaCloudAdapter::default_endpoint(AdapterKind::OllamaCloud),
				auth: AuthData::from_single("test-key"),
				model: ModelIden::new(AdapterKind::OllamaCloud, "fixture-model"),
			},
			ServiceType::Chat,
			req(),
			ChatOptionsSet::default().with_chat_options(Some(&chat_options)),
		)?;
		assert_eq!(cloud.payload["format"], schema);

		Ok(())
	}

	#[test]
	fn test_into_usage_prompt_total_at_i32_max_is_exact() {
		// -- Setup & Fixtures
		let body = json!({"prompt_eval_count": i32::MAX - 1, "prompt_eval_cached_count": 7, "eval_count": 1});

		// -- Exec
		let usage = OllamaAdapter::into_usage(&body);

		// -- Check
		assert_eq!(usage.prompt_tokens, Some(i32::MAX - 1));
		assert_eq!(usage.completion_tokens, Some(1));
		assert_eq!(usage.total_tokens, Some(i32::MAX));
		assert_eq!(usage.prompt_tokens_details.and_then(|d| d.cached_tokens), Some(7));
	}

	#[test]
	fn test_into_usage_out_of_range_clamps_to_i32_max() {
		// -- Setup & Fixtures
		let too_big = i64::from(i32::MAX) + 1;

		// -- Exec & Check
		// A single count above i32::MAX clamps instead of truncating or vanishing.
		let body = json!({"prompt_eval_count": too_big, "eval_count": 1});
		let usage = OllamaAdapter::into_usage(&body);
		assert_eq!(usage.prompt_tokens, Some(i32::MAX));
		assert_eq!(usage.completion_tokens, Some(1));

		// A total above i32::MAX clamps instead of overflowing.
		let body = json!({"prompt_eval_count": i32::MAX, "eval_count": 1});
		let usage = OllamaAdapter::into_usage(&body);
		assert_eq!(usage.total_tokens, Some(i32::MAX));
	}

	#[test]
	fn test_into_usage_malformed_count_is_reported() {
		let body = json!({"model": "qwen3", "done": true, "prompt_eval_count": 21, "eval_count": "forty"});
		let usage = OllamaAdapter::into_usage(&body);

		assert_eq!(usage.prompt_tokens, Some(21));
		assert_eq!(usage.completion_tokens, None);
		let error = usage.error.as_ref().expect("usage error expected");
		assert_eq!(
			error.error,
			crate::chat::UsageParseError::InvalidTokenCount {
				field: "eval_count".to_string()
			}
		);
		assert_eq!(error.raw_usage["eval_count"], "forty");
	}

	#[test]
	fn test_into_usage_valid_payload_has_no_error() {
		let body = json!({"prompt_eval_count": 21, "eval_count": 40});
		let usage = OllamaAdapter::into_usage(&body);
		assert_eq!(usage.total_tokens, Some(61));
		assert!(usage.error.is_none());
	}
}

// End of Tests
