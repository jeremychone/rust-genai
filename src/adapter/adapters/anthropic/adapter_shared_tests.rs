type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

use super::*;
use crate::ServiceTarget;
use crate::adapter::adapters::anthropic::ant_reasoning::REASONING_HIGH;
use crate::adapter::{Adapter, ServiceType};
use crate::chat::{
	ChatMessage, ChatOptions, ChatRequest, ContentPart, JsonSpec, MessageContent, Tool, ToolCall, ToolChoice,
	ToolResponse,
};
use crate::resolver::AuthData;
use crate::webc::WebResponse;
use reqwest::StatusCode;

fn anthropic_payload(model: &str, chat_options: ChatOptions) -> Value {
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, model),
	};
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
		.expect("to_web_request_data should succeed")
		.payload
}

/// Claude Opus 4.7+, Sonnet 5.x, Fable and Mythos only accept the default sampling values,
/// and answer any `temperature` or `top_p` with an HTTP 400.
#[test]
fn test_anthropic_sampling_params_are_omitted_for_models_that_reject_them() {
	for model in [
		"claude-opus-4-7",
		"claude-opus-5-5",
		"claude-sonnet-5-5",
		"claude-fable-5-1",
		"claude-mythos-5-1",
	] {
		let payload = anthropic_payload(model, ChatOptions::default().with_temperature(0.5).with_top_p(0.9));
		assert!(payload.get("temperature").is_none(), "temperature sent to {model}");
		assert!(payload.get("top_p").is_none(), "top_p sent to {model}");
	}
}

#[test]
fn test_anthropic_sampling_params_are_kept_for_models_that_accept_them() {
	for model in [
		"claude-opus-4-6",
		"claude-sonnet-4-6",
		"claude-haiku-4-5",
		"claude-3-5-sonnet-latest",
	] {
		let payload = anthropic_payload(model, ChatOptions::default().with_temperature(0.5).with_top_p(0.9));
		assert_eq!(payload["temperature"], 0.5, "temperature for {model}");
		assert_eq!(payload["top_p"], 0.9, "top_p for {model}");
	}
}

#[test]
fn test_anthropic_extra_body_can_still_set_sampling_params() {
	let payload = anthropic_payload(
		"claude-opus-5-5",
		ChatOptions::default().with_extra_body(json!({"temperature": 1.0})),
	);
	assert_eq!(payload["temperature"], 1.0);
}

/// Regression guard: when both `reasoning_effort` and `JsonSpec` response format are set
/// on a model that uses the `output_config` effort API (e.g. `claude-sonnet-4-6`), both
/// `effort` and `format` must appear inside the same `output_config` JSON object.
#[test]
fn test_anthropic_output_config_merges_effort_and_format() {
	let chat_options = ChatOptions {
		reasoning_effort: Some(ReasoningEffort::High),
		response_format: Some(ChatResponseFormat::JsonSpec(JsonSpec::new(
			"anthropic_ignores_name", // NOTE: Anthropic doesn't recognize a "name" field
			json!({"type": "object", "properties": {}}),
		))),
		..Default::default()
	};

	let model_iden = ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-6");
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: model_iden,
	};
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));

	let result =
		AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set);

	let web_req = result.expect("to_web_request_data should succeed");
	let output_config = web_req.payload.get("output_config").expect("output_config must be present");

	assert_eq!(
		output_config.get("effort").and_then(|v| v.as_str()),
		Some("high"),
		"effort must be present in output_config"
	);
	assert_eq!(
		output_config.get("format").and_then(|f| f.get("type")).and_then(|v| v.as_str()),
		Some("json_schema"),
		"format.type must be present in output_config"
	);
	assert_eq!(output_config["format"]["schema"]["additionalProperties"], json!(false));
}

#[test]
fn test_anthropic_dynamic_map_response_schema_is_sent_for_backend_validation() {
	let chat_options = ChatOptions::default().with_response_format(JsonSpec::new(
		"mapping",
		json!({
			"type": "object",
			"properties": {
				"lookup": {"type": "object", "additionalProperties": {"type": "integer"}}
			}
		}),
	));
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-6"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("return a mapping"),
		ChatOptionsSet::default().with_chat_options(Some(&chat_options)),
	)
	.unwrap();

	assert_eq!(
		web_req.payload["output_config"]["format"]["schema"]["properties"]["lookup"]["additionalProperties"],
		json!({"type": "integer"})
	);
}

#[test]
fn test_anthropic_anthropic_tool_eager_input_streaming_serializes() {
	// with_eager_input_streaming(true) → the tool carries `eager_input_streaming: true`
	// (Anthropic fine-grained tool streaming, GA — opt-in per tool).
	let tool = Tool::new("manage_calendar")
		.with_schema(json!({"type": "object", "properties": {}}))
		.with_eager_input_streaming(true);
	let req = ChatRequest::from_user("hi").with_tools(vec![tool]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-6"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		req,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("to_web_request_data should succeed");

	let tools = web_req.payload.get("tools").and_then(|t| t.as_array()).expect("tools array");
	assert_eq!(
		tools[0].get("eager_input_streaming").and_then(|v| v.as_bool()),
		Some(true),
		"eager_input_streaming must serialize onto the tool"
	);
}

#[test]
fn test_anthropic_non_strict_tool_schema_is_untouched() {
	let schema = json!({
		"type": "object",
		"properties": {"optional_limit": {"type": "integer", "default": 10}}
	});
	let req = ChatRequest::from_user("hi").with_tools(vec![Tool::new("search").with_schema(schema.clone())]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-6"),
	};

	let web_req =
		AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, req, ChatOptionsSet::default()).unwrap();

	assert_eq!(web_req.payload["tools"][0]["input_schema"], schema);
	assert!(web_req.payload["tools"][0].get("strict").is_none());
}

#[test]
fn test_anthropic_strict_tool_uses_anthropic_schema_dialect() {
	let req = ChatRequest::from_user("hi").with_tools(vec![
		Tool::new("search")
			.with_schema(json!({
				"type": "object",
				"properties": {
					"query": {"type": "string"},
					"optional_limit": {"type": "integer", "default": 10}
				},
				"required": ["query"]
			}))
			.with_strict(true),
	]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-6"),
	};

	let web_req =
		AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, req, ChatOptionsSet::default()).unwrap();
	let tool = &web_req.payload["tools"][0];

	assert_eq!(tool["strict"], json!(true));
	assert_eq!(tool["input_schema"]["required"], json!(["query"]));
	assert_eq!(
		tool["input_schema"]["properties"]["optional_limit"]["default"],
		json!(10)
	);
	assert_eq!(tool["input_schema"]["additionalProperties"], json!(false));
}

#[test]
fn test_anthropic_tool_choice_required_serialized_on_anthropic_payload() {
	let chat_options = ChatOptions::default().with_tool_choice(ToolChoice::Required);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-6"),
	};
	let chat_req = ChatRequest::from_user("weather").with_tools(vec![Tool::new("get_weather")]);

	let web_req = AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["tool_choice"], json!({"type": "any"}));
}

#[test]
fn test_assistant_thinking_signature_serializes_before_tool_use() {
	let tool_call = ToolCall {
		call_id: "call-1".to_string(),
		fn_name: "get_weather".to_string(),
		fn_arguments: json!({"city": "Cairo", "unit": "C"}),
		thought_signatures: Some(vec!["opaque-signature".to_string()]),
	};
	let assistant =
		ChatMessage::assistant_tool_calls_with_thoughts(vec![tool_call.clone()], vec!["opaque-signature".to_string()])
			.with_reasoning_content(Some("Cairo is in Africa.".to_string()));
	let req = ChatRequest::new(vec![
		assistant,
		ChatMessage::from(ToolResponse::from_tool_call(&tool_call, "25 C and clear")),
	]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		req,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("to_web_request_data should succeed");

	let assistant_content = web_req.payload["messages"][0]["content"]
		.as_array()
		.expect("assistant content array");
	assert_eq!(assistant_content.len(), 2);
	assert_eq!(
		assistant_content[0],
		json!({
			"type": "thinking",
			"thinking": "Cairo is in Africa.",
			"signature": "opaque-signature",
		})
	);
	assert_eq!(assistant_content[1]["type"], "tool_use");
	assert_eq!(web_req.payload["messages"][1]["content"][0]["type"], "tool_result");
}

#[test]
fn test_non_stream_multiple_thinking_blocks_round_trip_without_flattening() {
	let response = AnthropicAdapter::build_chat_response(
		ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		WebResponse {
			status: StatusCode::OK,
			body: json!({
				"model": "fixture-model",
				"content": [
					{"type": "thinking", "thinking": "First block.", "signature": "signature-one"},
					{"type": "thinking", "thinking": "Second block.", "signature": "signature-two"},
					{"type": "tool_use", "id": "call-1", "name": "lookup", "input": {"query": "status"}}
				],
				"stop_reason": "tool_use",
				"usage": {"input_tokens": 3, "output_tokens": 4}
			}),
		},
	)
	.expect("Anthropic response should parse");

	assert_eq!(
		response.reasoning_content.as_deref(),
		Some("First block.\nSecond block.")
	);
	assert_eq!(
		response.content.thought_signatures(),
		vec!["signature-one", "signature-two"]
	);
	assert_eq!(
		response.content.reasoning_contents(),
		vec!["First block.", "Second block."]
	);
	let tool_call = response.tool_calls()[0].clone();
	assert_eq!(
		tool_call.thought_signatures.as_deref(),
		Some(["signature-one".to_string(), "signature-two".to_string()].as_slice())
	);

	let assistant = response
		.into_assistant_message_for_tool_use()
		.expect("assistant tool-use message");
	assert_eq!(assistant.content.reasoning_contents().len(), 2);

	let request = ChatRequest::new(vec![
		assistant,
		ChatMessage::from(ToolResponse::new("call-1", "available")),
	]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
	};
	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		request,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("continuation request should serialize");
	let content = web_req.payload["messages"][0]["content"]
		.as_array()
		.expect("assistant content array");
	assert_eq!(content.len(), 3);
	assert_eq!(
		content[0],
		json!({"type": "thinking", "thinking": "First block.", "signature": "signature-one"})
	);
	assert_eq!(
		content[1],
		json!({"type": "thinking", "thinking": "Second block.", "signature": "signature-two"})
	);
	assert_eq!(content[2]["type"], "tool_use");
}

/// A `redacted_thinking` block is kept as a custom part, and goes back in its place among
/// the signed thinking blocks, ahead of the tool use.
#[test]
fn test_non_stream_redacted_thinking_round_trips_in_place() {
	let response = AnthropicAdapter::build_chat_response(
		ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		WebResponse {
			status: StatusCode::OK,
			body: json!({
				"model": "fixture-model",
				"content": [
					{"type": "redacted_thinking", "data": "redacted-one"},
					{"type": "thinking", "thinking": "First block.", "signature": "signature-one"},
					{"type": "redacted_thinking", "data": "redacted-two"},
					{"type": "thinking", "thinking": "Second block.", "signature": "signature-two"},
					{"type": "tool_use", "id": "call-1", "name": "lookup", "input": {"query": "status"}}
				],
				"stop_reason": "tool_use",
				"usage": {"input_tokens": 3, "output_tokens": 4}
			}),
		},
	)
	.expect("Anthropic response should parse");

	let assistant = response
		.into_assistant_message_for_tool_use()
		.expect("assistant tool-use message");
	let request = ChatRequest::new(vec![
		assistant,
		ChatMessage::from(ToolResponse::new("call-1", "available")),
	]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
	};
	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		request,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("continuation request should serialize");

	assert_eq!(
		web_req.payload["messages"][0]["content"],
		json!([
			{"type": "redacted_thinking", "data": "redacted-one"},
			{"type": "thinking", "thinking": "First block.", "signature": "signature-one"},
			{"type": "redacted_thinking", "data": "redacted-two"},
			{"type": "thinking", "thinking": "Second block.", "signature": "signature-two"},
			{"type": "tool_use", "id": "call-1", "name": "lookup", "input": {"query": "status"}}
		])
	);
}

/// Thinking blocks passed through as custom parts, signed or redacted, go back in their
/// order, ahead of the tool use.
#[test]
fn test_assistant_custom_thinking_blocks_keep_their_order() {
	let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::from_custom(
			json!({"type": "thinking", "thinking": "First block.", "signature": "signature-one"}),
			None,
		),
		ContentPart::from_custom(json!({"type": "redacted_thinking", "data": "redacted-one"}), None),
		ContentPart::from_custom(
			json!({"type": "thinking", "thinking": "Second block.", "signature": "signature-two"}),
			None,
		),
		ContentPart::ToolCall(ToolCall {
			call_id: "call-1".to_string(),
			fn_name: "lookup".to_string(),
			fn_arguments: json!({}),
			thought_signatures: None,
		}),
	]));
	let request = ChatRequest::new(vec![
		assistant,
		ChatMessage::from(ToolResponse::new("call-1", "available")),
	]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
	};
	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		request,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("continuation request should serialize");

	assert_eq!(
		web_req.payload["messages"][0]["content"],
		json!([
			{"type": "thinking", "thinking": "First block.", "signature": "signature-one"},
			{"type": "redacted_thinking", "data": "redacted-one"},
			{"type": "thinking", "thinking": "Second block.", "signature": "signature-two"},
			{"type": "tool_use", "id": "call-1", "name": "lookup", "input": {}}
		])
	);
}

/// OpenRouter's `reasoning.*` blocks aren't Anthropic content (a 400 on the `type` tag), so a
/// conversation moving to Anthropic from the gateway drops them. Other custom parts still go.
#[test]
fn test_assistant_drops_openrouter_reasoning_details() {
	let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::from_custom(
			json!({"type": "reasoning.text", "text": "Read first.", "signature": "sig-1", "index": 0}),
			Some(ModelIden::new(AdapterKind::OpenRouter, "anthropic/claude-sonnet-4")),
		),
		ContentPart::from_custom(json!({"type": "reasoning.encrypted", "data": "opaque"}), None),
		ContentPart::from_custom(json!({"type": "server_tool_use", "id": "srv_1"}), None),
		ContentPart::ToolCall(ToolCall {
			call_id: "call-1".to_string(),
			fn_name: "lookup".to_string(),
			fn_arguments: json!({}),
			thought_signatures: None,
		}),
	]));
	let request = ChatRequest::new(vec![assistant, ChatMessage::from(ToolResponse::new("call-1", "ok"))]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
	};
	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		request,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("continuation request should serialize");

	assert_eq!(
		web_req.payload["messages"][0]["content"],
		json!([
			{"type": "server_tool_use", "id": "srv_1"},
			{"type": "tool_use", "id": "call-1", "name": "lookup", "input": {}}
		])
	);
}

/// Unpaired reasoning/signature metadata must not fail the request. Pairing by position
/// would sign the wrong text, so the thinking blocks are dropped and the rest of the
/// message is still sent.
#[test]
fn test_assistant_unpaired_thinking_metadata_is_dropped() {
	fn serialize(parts: Vec<ContentPart>) -> Value {
		let assistant = ChatMessage::assistant(MessageContent::from_parts(parts));
		let req = ChatRequest::new(vec![assistant, ChatMessage::from(ToolResponse::new("call-1", "clear"))]);
		let target = ServiceTarget {
			endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
			auth: AuthData::from_single("test-key"),
			model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		};
		AnthropicAdapter::to_web_request_data(
			target,
			ServiceType::Chat,
			req,
			ChatOptionsSet::default().with_chat_options(None),
		)
		.expect("unpaired thinking metadata should still serialize")
		.payload
	}

	fn tool_call() -> ContentPart {
		ContentPart::ToolCall(ToolCall {
			call_id: "call-1".to_string(),
			fn_name: "get_weather".to_string(),
			fn_arguments: json!({}),
			thought_signatures: None,
		})
	}

	// -- A signature with no reasoning text to sign.
	let payload = serialize(vec![
		ContentPart::ThoughtSignature("unpaired-signature".to_string()),
		tool_call(),
	]);
	let content = payload["messages"][0]["content"].as_array().expect("assistant content array");
	assert_eq!(content.len(), 1);
	assert_eq!(content[0]["type"], "tool_use");

	// -- Reasoning carried over from a provider that does not sign it (OpenAI, DeepSeek, ...).
	let payload = serialize(vec![
		ContentPart::ReasoningContent("unsigned reasoning".to_string()),
		tool_call(),
	]);
	let content = payload["messages"][0]["content"].as_array().expect("assistant content array");
	assert_eq!(content.len(), 1);
	assert_eq!(content[0]["type"], "tool_use");

	// -- Counts differ, so position pairing would sign the wrong text.
	let payload = serialize(vec![
		ContentPart::ReasoningContent("First block.".to_string()),
		ContentPart::ReasoningContent("Second block.".to_string()),
		ContentPart::ThoughtSignature("signature-two".to_string()),
		tool_call(),
	]);
	let content = payload["messages"][0]["content"].as_array().expect("assistant content array");
	assert_eq!(content.len(), 1);
	assert_eq!(content[0]["type"], "tool_use");
}

/// A `cache_control` set on a `Tool` must be serialized onto that tool in the
/// Anthropic `tools` payload, so the tool-definition prefix can be prompt-cached.
#[test]
fn test_anthropic_tool_cache_control_serialized_on_anthropic_payload() {
	// -- Setup & Fixtures
	let ephemeral_tool = Tool::new("get_weather")
		.with_description("Get the current weather for a location")
		.with_schema(json!({"type": "object", "properties": {}}))
		.with_cache_control(CacheControl::Ephemeral);
	let one_hour_tool = Tool::new("get_time")
		.with_description("Get the current time for a location")
		.with_schema(json!({"type": "object", "properties": {}}))
		.with_cache_control(CacheControl::Ephemeral1h);
	let plain_tool = Tool::new("get_news")
		.with_description("Get the latest news")
		.with_schema(json!({"type": "object", "properties": {}}));

	let chat_req = ChatRequest::from_user("hello").with_tools([ephemeral_tool, one_hour_tool, plain_tool]);

	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-haiku-4-5"),
	};
	let options_set = ChatOptionsSet::default();

	// -- Exec
	let web_req = AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	// -- Check
	let tools = web_req
		.payload
		.get("tools")
		.and_then(|t| t.as_array())
		.expect("tools array must be present");
	assert_eq!(tools.len(), 3, "all three tools must be present");
	assert_eq!(
		tools[0].get("cache_control"),
		Some(&json!({"type": "ephemeral"})),
		"Ephemeral must serialize without a ttl"
	);
	assert_eq!(
		tools[1].get("cache_control"),
		Some(&json!({"type": "ephemeral", "ttl": "1h"})),
		"Ephemeral1h must serialize with ttl '1h'"
	);
	assert_eq!(
		tools[2].get("cache_control"),
		None,
		"a tool without cache_control must not emit the field"
	);
}

/// Request-level cache_control with no explicit breakpoint must auto-mark the last
/// system block (caching the tools+system prefix) on Anthropic.
#[test]
fn test_anthropic_request_level_cache_control_auto_breakpoint_on_system() {
	let chat_req = ChatRequest::from_user("hello").with_system("a long, stable system prompt");
	let chat_options = ChatOptions::default().with_cache_control(CacheControl::Ephemeral);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-haiku-4-5"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	let system = web_req.payload.get("system").expect("system must be present");
	let parts = system
		.as_array()
		.expect("system must be a multi-part array when cache_control is applied");
	let last = parts.last().expect("system must have at least one part");
	assert_eq!(
		last.get("cache_control"),
		Some(&json!({"type": "ephemeral"})),
		"request-level cache_control must auto-apply to the last system block"
	);
}

/// With no system but tools present, request-level cache_control falls back to the last tool.
#[test]
fn test_anthropic_request_level_cache_control_falls_back_to_last_tool_when_no_system() {
	let tool_a = Tool::new("a").with_schema(json!({"type": "object", "properties": {}}));
	let tool_b = Tool::new("b").with_schema(json!({"type": "object", "properties": {}}));
	let chat_req = ChatRequest::from_user("hello").with_tools([tool_a, tool_b]);
	let chat_options = ChatOptions::default().with_cache_control(CacheControl::Ephemeral);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-haiku-4-5"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	let tools = web_req.payload.get("tools").and_then(|t| t.as_array()).expect("tools array");
	assert_eq!(tools.len(), 2);
	assert_eq!(tools[0].get("cache_control"), None, "non-last tool must not be marked");
	assert_eq!(
		tools[1].get("cache_control"),
		Some(&json!({"type": "ephemeral"})),
		"request-level cache_control must fall back to the last tool"
	);
	assert!(web_req.payload.get("system").is_none(), "no system should be present");
}

/// With neither system nor tools, request-level cache_control is a no-op.
#[test]
fn test_anthropic_request_level_cache_control_noop_without_static_prefix() {
	let chat_req = ChatRequest::from_user("hello");
	let chat_options = ChatOptions::default().with_cache_control(CacheControl::Ephemeral);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-haiku-4-5"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	assert!(web_req.payload.get("system").is_none(), "no system");
	assert!(web_req.payload.get("tools").is_none(), "no tools");
	let messages = web_req.payload.get("messages").and_then(|m| m.as_array()).expect("messages");
	assert!(
		messages[0]["content"].is_string(),
		"user content must be a plain string with no cache_control breakpoint"
	);
}

/// When an explicit message-level breakpoint exists, request-level cache_control must
/// NOT auto-apply to the system prefix (defer to the explicit breakpoint).
#[test]
fn test_anthropic_request_level_cache_control_deferred_when_explicit_present() {
	let user_msg = ChatMessage::user("hello").with_options(CacheControl::Ephemeral);
	let chat_req = ChatRequest::new(vec![user_msg]).with_system("a long, stable system prompt");
	let chat_options = ChatOptions::default().with_cache_control(CacheControl::Ephemeral1h);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "claude-haiku-4-5"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	let system = web_req.payload.get("system").expect("system present");
	assert!(
		system.is_string(),
		"system must remain a plain string (request-level deferred to the explicit message breakpoint)"
	);
}

#[test]
fn test_anthropic_control_to_json_ephemeral() {
	let result = cache_control_to_json(&CacheControl::Ephemeral);
	assert_eq!(result, json!({"type": "ephemeral"}));
}

#[test]
fn test_anthropic_control_to_json_ephemeral_5m() {
	let result = cache_control_to_json(&CacheControl::Ephemeral5m);
	assert_eq!(result, json!({"type": "ephemeral", "ttl": "5m"}));
}

#[test]
fn test_anthropic_control_to_json_memory() {
	let result = cache_control_to_json(&CacheControl::Memory);
	assert_eq!(result, json!({"type": "ephemeral"}));
}

#[test]
fn test_anthropic_control_to_json_ephemeral_1h() {
	let result = cache_control_to_json(&CacheControl::Ephemeral1h);
	assert_eq!(result, json!({"type": "ephemeral", "ttl": "1h"}));
}

#[test]
fn test_anthropic_control_to_json_ephemeral_24h() {
	let result = cache_control_to_json(&CacheControl::Ephemeral24h);
	assert_eq!(result, json!({"type": "ephemeral", "ttl": "1h"}));
}

#[test]
fn test_anthropic_parse_cache_creation_details_with_both_ttls() {
	let cache_creation = json!({
		"ephemeral_5m_input_tokens": 456,
		"ephemeral_1h_input_tokens": 100
	});
	let result = parse_cache_creation_details(&cache_creation, &mut None);
	assert!(result.is_some());
	let details = result.unwrap();
	assert_eq!(details.ephemeral_5m_tokens, Some(456));
	assert_eq!(details.ephemeral_1h_tokens, Some(100));
}

#[test]
fn test_anthropic_parse_cache_creation_details_with_5m_only() {
	let cache_creation = json!({
		"ephemeral_5m_input_tokens": 456
	});
	let result = parse_cache_creation_details(&cache_creation, &mut None);
	assert!(result.is_some());
	let details = result.unwrap();
	assert_eq!(details.ephemeral_5m_tokens, Some(456));
	assert_eq!(details.ephemeral_1h_tokens, None);
}

#[test]
fn test_anthropic_parse_cache_creation_details_with_1h_only() {
	let cache_creation = json!({
		"ephemeral_1h_input_tokens": 100
	});
	let result = parse_cache_creation_details(&cache_creation, &mut None);
	assert!(result.is_some());
	let details = result.unwrap();
	assert_eq!(details.ephemeral_5m_tokens, None);
	assert_eq!(details.ephemeral_1h_tokens, Some(100));
}

#[test]
fn test_anthropic_parse_cache_creation_details_empty() {
	let cache_creation = json!({});
	let result = parse_cache_creation_details(&cache_creation, &mut None);
	assert!(result.is_none());
}

#[test]
fn test_anthropic_adapter_resolve_max_tokens_existing_branches() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [
		("claude-fable-5", MAX_TOKENS_128K),
		("claude-mythos-5", MAX_TOKENS_128K),
		("claude-sonnet-4-6", MAX_TOKENS_64K),
		("claude-haiku-4-5", MAX_TOKENS_64K),
		("claude-haiku-5-5", MAX_TOKENS_128K),
		("claude-3-7-sonnet-latest", MAX_TOKENS_64K),
		("claude-opus-4-8", MAX_TOKENS_128K),
		("claude-opus-4-7", MAX_TOKENS_64K),
		("claude-opus-4-6", MAX_TOKENS_64K),
		("claude-opus-4-5", MAX_TOKENS_64K),
		("claude-opus-4-0", MAX_TOKENS_32K),
		("claude-3-5-sonnet", MAX_TOKENS_8K),
		("claude-3-opus-20240229", MAX_TOKENS_4K),
		("claude-3-haiku-20240307", MAX_TOKENS_4K),
		("unrecognized-model", MAX_TOKENS_64K),
	];
	let options_set = ChatOptionsSet::default();

	// -- Exec & Check
	for (model_name, expected) in cases {
		let capabilities = AnthropicModel::parse(model_name).capabilities();
		assert_eq!(
			AnthropicAdapter::resolve_max_tokens_for_capabilities(&capabilities, &options_set),
			expected,
			"unexpected default max_tokens for {model_name}"
		);
	}

	let chat_options = ChatOptions::default().with_max_tokens(777);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let capabilities = AnthropicModel::parse("claude-fable-5").capabilities();
	assert_eq!(
		AnthropicAdapter::resolve_max_tokens_for_capabilities(&capabilities, &options_set),
		777,
		"an explicit max_tokens value must take precedence"
	);

	Ok(())
}

#[test]
fn test_anthropic_adapter_resolve_max_tokens_preserves_broad_matching() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [
		("custom-fable-alias", MAX_TOKENS_128K),
		("vendor-claude-sonnet-custom", MAX_TOKENS_64K),
		("vendor-claude-opus-4-custom", MAX_TOKENS_32K),
		("vendor-claude-3-5-custom", MAX_TOKENS_8K),
	];
	let options_set = ChatOptionsSet::default();

	// -- Exec & Check
	for (model_name, expected) in cases {
		let capabilities = AnthropicModel::parse(model_name).capabilities();
		assert_eq!(
			AnthropicAdapter::resolve_max_tokens_for_capabilities(&capabilities, &options_set),
			expected,
			"broad matching compatibility changed for {model_name}"
		);
	}

	Ok(())
}

#[test]
fn test_anthropic_adapter_reasoning_suffixes_are_removed() -> Result<()> {
	// -- Setup & Fixtures
	let suffixes = ["zero", "none", "minimal", "low", "medium", "high", "xhigh", "max"];

	// -- Exec & Check
	for suffix in suffixes {
		let payload = build_characterization_payload(&format!("claude-sonnet-4-6-{suffix}"), None)?;
		assert_eq!(
			payload.get("model"),
			Some(&json!("claude-sonnet-4-6")),
			"recognized suffix -{suffix} must be removed"
		);
	}

	Ok(())
}

#[test]
fn test_anthropic_adapter_namespaced_reasoning_suffix_is_removed() -> Result<()> {
	// -- Setup & Fixtures
	let model_name = "anthropic::claude-sonnet-4-6-high";

	// -- Exec
	let payload = build_characterization_payload(model_name, None)?;

	// -- Check
	assert_eq!(payload.get("model"), Some(&json!("claude-sonnet-4-6")));
	assert_eq!(payload["output_config"]["effort"], json!("high"));

	Ok(())
}

#[test]
fn test_anthropic_adapter_explicit_reasoning_precedes_suffix() -> Result<()> {
	// -- Setup & Fixtures
	let model_name = "claude-sonnet-4-6-low";

	// -- Exec
	let payload = build_characterization_payload(model_name, Some(ReasoningEffort::High))?;

	// -- Check
	assert_eq!(
		payload.get("model"),
		Some(&json!("claude-sonnet-4-6-low")),
		"the existing explicit-option path retains the model suffix"
	);
	assert_eq!(payload["output_config"]["effort"], json!("high"));

	Ok(())
}

#[test]
fn test_anthropic_adapter_alias_custom_and_unknown_reasoning_behavior() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [
		("claude-opus-4-6-latest", Some("high"), json!({"type": "adaptive"})),
		(
			"claude-opus-4-20250514",
			None,
			json!({"type": "enabled", "budget_tokens": REASONING_HIGH}),
		),
		(
			"custom-claude-opus-4-7-preview",
			Some("high"),
			json!({"type": "adaptive"}),
		),
		(
			"claude-opus-malformed",
			None,
			json!({"type": "enabled", "budget_tokens": REASONING_HIGH}),
		),
		(
			"unrecognized-model",
			None,
			json!({"type": "enabled", "budget_tokens": REASONING_HIGH}),
		),
	];

	// -- Exec & Check
	for (model_name, expected_effort, expected_thinking) in cases {
		let payload = build_characterization_payload(model_name, Some(ReasoningEffort::High))?;
		assert_eq!(
			payload
				.get("output_config")
				.and_then(|config| config.get("effort"))
				.and_then(Value::as_str),
			expected_effort,
			"unexpected effort behavior for {model_name}"
		);
		assert_eq!(
			payload.get("thinking"),
			Some(&expected_thinking),
			"unexpected thinking behavior for {model_name}"
		);
	}

	Ok(())
}

#[test]
fn test_anthropic_adapter_unknown_reasoning_zero_omits_fields() -> Result<()> {
	// -- Setup & Fixtures
	let model_name = "unrecognized-model";

	// -- Exec
	let payload = build_characterization_payload(model_name, Some(ReasoningEffort::Zero))?;

	// -- Check
	assert!(payload.get("thinking").is_none());
	assert!(payload.get("output_config").is_none());

	Ok(())
}

#[test]
fn test_anthropic_adapter_advanced_effort_selection() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [
		("claude-sonnet-4-6", ReasoningEffort::Max, "max"),
		("claude-sonnet-4-6", ReasoningEffort::XHigh, "high"),
		("claude-opus-4-5", ReasoningEffort::Max, "high"),
		("claude-opus-4-5", ReasoningEffort::XHigh, "high"),
		("claude-opus-4-6", ReasoningEffort::Max, "max"),
		("claude-opus-4-6", ReasoningEffort::XHigh, "high"),
		("claude-opus-4-7", ReasoningEffort::Max, "max"),
		("claude-opus-4-7", ReasoningEffort::XHigh, "xhigh"),
		("claude-opus-4-8", ReasoningEffort::Max, "max"),
		("claude-opus-4-8", ReasoningEffort::XHigh, "xhigh"),
		("claude-opus-5", ReasoningEffort::Max, "max"),
		("claude-opus-5", ReasoningEffort::XHigh, "xhigh"),
		("claude-sonnet-5", ReasoningEffort::Max, "max"),
		("claude-sonnet-5", ReasoningEffort::XHigh, "xhigh"),
		("claude-fable-5", ReasoningEffort::Max, "max"),
		("claude-fable-5", ReasoningEffort::XHigh, "xhigh"),
		("claude-mythos-5", ReasoningEffort::Max, "max"),
		("claude-mythos-5", ReasoningEffort::XHigh, "xhigh"),
	];

	// -- Exec & Check
	for (model_name, effort, expected) in cases {
		let payload = build_characterization_payload(model_name, Some(effort))?;
		assert_eq!(
			payload["output_config"]["effort"],
			json!(expected),
			"unexpected advanced effort for {model_name}"
		);
	}

	Ok(())
}

#[test]
fn test_anthropic_adapter_opus_4_5_budget_uses_legacy_thinking() -> Result<()> {
	// -- Setup & Fixtures
	let model_name = "claude-opus-4-5";

	// -- Exec
	let payload = build_characterization_payload(model_name, Some(ReasoningEffort::Budget(1234)))?;

	// -- Check
	assert_eq!(payload["thinking"], json!({"type": "enabled", "budget_tokens": 1234}));
	assert!(payload.get("output_config").is_none());

	Ok(())
}

#[test]
fn test_anthropic_adapter_protected_reasoning_suffix_is_retained() -> Result<()> {
	// -- Setup & Fixtures
	let model_name = "deepseek-r1-zero";

	// -- Exec
	let payload = build_characterization_payload(model_name, None)?;

	// -- Check
	assert_eq!(payload.get("model"), Some(&json!(model_name)));
	assert!(payload.get("thinking").is_none());
	assert!(payload.get("output_config").is_none());

	Ok(())
}

// region:    --- Support

#[test]
fn test_anthropic_cache_control_parts_empty_is_noop() -> Result<()> {
	let parts = apply_cache_control_to_parts(Some(&CacheControl::Ephemeral), Vec::new());
	assert!(parts.is_empty());

	Ok(())
}

#[test]
fn test_anthropic_cache_control_parts_marks_only_last_part() -> Result<()> {
	let first = json!({"type": "text", "text": "first"});
	let last = json!({"type": "text", "text": "last"});
	let parts = apply_cache_control_to_parts(Some(&CacheControl::Ephemeral), vec![first.clone(), last]);

	assert_eq!(parts.len(), 2);
	assert_eq!(parts.first(), Some(&first));
	assert_eq!(
		parts.last().and_then(|part| part.get("cache_control")),
		Some(&json!({"type": "ephemeral"}))
	);

	Ok(())
}

#[test]
fn test_anthropic_cache_control_parts_non_object_last_is_unchanged() -> Result<()> {
	let parts = vec![json!({"type": "text", "text": "first"}), Value::Null];
	let result = apply_cache_control_to_parts(Some(&CacheControl::Ephemeral), parts.clone());

	assert_eq!(result, parts);

	Ok(())
}

fn build_characterization_payload(model_name: &str, reasoning_effort: Option<ReasoningEffort>) -> Result<Value> {
	let chat_options = reasoning_effort.map(|effort| ChatOptions::default().with_reasoning_effort(effort));
	let options_set = ChatOptionsSet::default().with_chat_options(chat_options.as_ref());
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, model_name),
	};

	let web_req =
		AnthropicAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)?;

	Ok(web_req.payload)
}

// endregion: --- Support

/// Anthropic reports the thinking share of `output_tokens` as
/// `usage.output_tokens_details.thinking_tokens`. It must land in
/// `completion_tokens_details.reasoning_tokens` — the field the OpenAI and Gemini
/// adapters already fill — with `completion_tokens` untouched, since Anthropic's
/// `output_tokens` already includes the thinking share.
#[test]
fn test_non_stream_usage_maps_thinking_tokens_to_reasoning_tokens() {
	let response = AnthropicAdapter::build_chat_response(
		ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		WebResponse {
			status: StatusCode::OK,
			body: json!({
				"model": "fixture-model",
				"content": [{"type": "text", "text": "301"}],
				"stop_reason": "end_turn",
				"usage": {
					"input_tokens": 485,
					"output_tokens": 189,
					"output_tokens_details": {"thinking_tokens": 182}
				}
			}),
		},
	)
	.expect("Anthropic response should parse");

	let details = response
		.usage
		.completion_tokens_details
		.expect("the thinking share is reported");
	assert_eq!(details.reasoning_tokens, Some(182));
	assert_eq!(response.usage.completion_tokens, Some(189));
	assert_eq!(response.usage.prompt_tokens, Some(485));
}

/// Without `output_tokens_details`, nothing is invented: the details stay `None`
/// rather than becoming a zero.
#[test]
fn test_non_stream_usage_without_thinking_share_has_no_completion_details() {
	let response = AnthropicAdapter::build_chat_response(
		ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		WebResponse {
			status: StatusCode::OK,
			body: json!({
				"model": "fixture-model",
				"content": [{"type": "text", "text": "ok"}],
				"stop_reason": "end_turn",
				"usage": {"input_tokens": 3, "output_tokens": 4}
			}),
		},
	)
	.expect("Anthropic response should parse");

	assert!(response.usage.completion_tokens_details.is_none());
	assert_eq!(response.usage.completion_tokens, Some(4));
}

#[test]
fn test_non_stream_usage_zero_thinking_tokens_is_none() -> Result<()> {
	// -- Setup & Fixtures
	let response = AnthropicAdapter::build_chat_response(
		ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		WebResponse {
			status: StatusCode::OK,
			body: json!({
				"model": "fixture-model",
				"content": [{"type": "text", "text": "ok"}],
				"stop_reason": "end_turn",
				"usage": {
					"input_tokens": 10,
					"output_tokens": 5,
					"output_tokens_details": {"thinking_tokens": 0}
				}
			}),
		},
	)?;

	// -- Exec & Check
	assert!(response.usage.completion_tokens_details.is_none());
	assert_eq!(response.usage.completion_tokens, Some(5));

	Ok(())
}

/// A text part on a tool message goes out as a text block after the tool_result blocks, in the
/// same user message, instead of being dropped.
#[test]
fn test_tool_message_text_part_serializes_after_tool_result() {
	let tool_message = ChatMessage::tool(MessageContent::from_parts(vec![
		ContentPart::Text("Use the result above.".to_string()),
		ContentPart::ToolResponse(ToolResponse::new("call-1", "25 C and clear")),
	]));
	let req = ChatRequest::new(vec![ChatMessage::user("Weather in Cairo?"), tool_message]);
	let target = ServiceTarget {
		endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
		auth: AuthData::from_single("test-key"),
		model: ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
	};

	let web_req = AnthropicAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		req,
		ChatOptionsSet::default().with_chat_options(None),
	)
	.expect("to_web_request_data should succeed");

	let message = &web_req.payload["messages"][1];
	assert_eq!(message["role"], "user");
	assert_eq!(
		message["content"],
		json!([
			{"type": "tool_result", "content": "25 C and clear", "tool_use_id": "call-1"},
			{"type": "text", "text": "Use the result above."},
		])
	);
}

#[test]
fn test_adaptive_thinking_display_summarized_requires_include_reasoning() {
	let build = |options: ChatOptions| {
		let target = ServiceTarget {
			endpoint: AnthropicAdapter::default_endpoint(AdapterKind::Anthropic),
			auth: AuthData::from_single("test-key"),
			model: ModelIden::new(AdapterKind::Anthropic, "claude-opus-5"),
		};
		AnthropicAdapter::to_web_request_data(
			target,
			ServiceType::Chat,
			ChatRequest::from_user("hi"),
			ChatOptionsSet::default().with_chat_options(Some(&options)),
		)
		.expect("to_web_request_data should succeed")
		.payload
	};

	let without_include = build(
		ChatOptions::default()
			.with_reasoning_effort(ReasoningEffort::Medium)
			.with_stream_accumulation(true),
	);
	assert_eq!(without_include["thinking"], json!({"type": "adaptive"}));

	let with_include = build(
		ChatOptions::default()
			.with_reasoning_effort(ReasoningEffort::Medium)
			.with_include_reasoning(true),
	);
	assert_eq!(
		with_include["thinking"],
		json!({"type": "adaptive", "display": "summarized"})
	);
}

// region:    --- Usage Range

fn usage_response(usage: Value) -> crate::Result<ChatResponse> {
	AnthropicAdapter::build_chat_response(
		ModelIden::new(AdapterKind::Anthropic, "fixture-model"),
		WebResponse {
			status: StatusCode::OK,
			body: json!({
				"model": "fixture-model",
				"content": [{"type": "text", "text": "ok"}],
				"stop_reason": "end_turn",
				"usage": usage
			}),
		},
	)
}

#[test]
fn test_non_stream_usage_totals_at_i32_max_are_exact() -> Result<()> {
	let usage = usage_response(json!({
		"input_tokens": i32::MAX - 10,
		"cache_creation_input_tokens": 3,
		"cache_read_input_tokens": 4,
		"output_tokens": 3
	}))?
	.usage;

	assert_eq!(usage.prompt_tokens, Some(i32::MAX - 3));
	assert_eq!(usage.completion_tokens, Some(3));
	assert_eq!(usage.total_tokens, Some(i32::MAX));
	let details = usage.prompt_tokens_details.ok_or("cache details expected")?;
	assert_eq!(details.cache_creation_tokens, Some(3));
	assert_eq!(details.cached_tokens, Some(4));
	Ok(())
}

#[test]
fn test_non_stream_usage_out_of_range_clamps_to_i32_max() -> Result<()> {
	let too_big = i64::from(i32::MAX) + 1;

	// -- A single count above i32::MAX clamps instead of vanishing or truncating.
	let usage = usage_response(json!({"input_tokens": too_big, "output_tokens": 1}))?.usage;
	assert_eq!(usage.prompt_tokens, Some(i32::MAX));
	assert_eq!(usage.completion_tokens, Some(1));
	assert_eq!(usage.total_tokens, Some(i32::MAX));

	// -- A prompt sum above i32::MAX clamps instead of overflowing.
	let usage = usage_response(json!({
		"input_tokens": i32::MAX - 2,
		"cache_creation_input_tokens": 1,
		"cache_read_input_tokens": 2
	}))?
	.usage;
	assert_eq!(usage.prompt_tokens, Some(i32::MAX));

	// -- The thinking share above i32::MAX clamps too.
	let usage = usage_response(json!({
		"input_tokens": 1,
		"output_tokens": 2,
		"output_tokens_details": {"thinking_tokens": too_big}
	}))?
	.usage;
	assert_eq!(
		usage.completion_tokens_details.and_then(|details| details.reasoning_tokens),
		Some(i32::MAX)
	);
	Ok(())
}

#[test]
fn test_non_stream_usage_non_integer_counts_read_as_absent() -> Result<()> {
	let usage = usage_response(json!({
		"input_tokens": "10",
		"cache_read_input_tokens": null,
		"output_tokens": 2.5
	}))?
	.usage;

	assert_eq!(usage.prompt_tokens, Some(0));
	assert_eq!(usage.completion_tokens, Some(0));
	assert_eq!(usage.total_tokens, Some(0));
	assert!(usage.prompt_tokens_details.is_none());
	Ok(())
}

#[test]
fn test_non_stream_usage_malformed_counts_are_reported_not_fatal() -> Result<()> {
	// A malformed count is dropped and reported; the valid counts and the answer survive.
	let usage = usage_response(json!({
		"input_tokens": 12,
		"output_tokens": "many",
		"cache_creation_input_tokens": "nope"
	}))?
	.usage;
	assert_eq!(
		usage.completion_tokens,
		Some(0),
		"the malformed output count reads as absent"
	);
	assert_eq!(usage.prompt_tokens, Some(12));
	// Fields are read in a fixed order; the first problem is the one reported.
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert_eq!(
		error.error,
		crate::chat::UsageParseError::InvalidTokenCount {
			field: "cache_creation_input_tokens".to_string()
		}
	);
	assert_eq!(error.raw_usage["output_tokens"], "many");
	Ok(())
}

#[test]
fn test_non_stream_usage_clipped_counts_are_reported() -> Result<()> {
	let too_big = i64::from(i32::MAX) + 1;
	let usage = usage_response(json!({"input_tokens": too_big, "output_tokens": 1}))?.usage;
	assert_eq!(usage.prompt_tokens, Some(i32::MAX));
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert_eq!(
		error.error,
		crate::chat::UsageParseError::ClippedTokenCount {
			field: "input_tokens".to_string()
		}
	);
	Ok(())
}

#[test]
fn test_non_stream_usage_clipped_total_is_reported() -> Result<()> {
	let usage = usage_response(json!({
		"input_tokens": i32::MAX - 2,
		"cache_read_input_tokens": 4
	}))?
	.usage;
	assert_eq!(usage.prompt_tokens, Some(i32::MAX));
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert_eq!(
		error.error,
		crate::chat::UsageParseError::ClippedTokenTotal {
			field: "prompt_tokens".to_string()
		}
	);
	Ok(())
}

#[test]
fn test_non_stream_usage_valid_payload_has_no_error() -> Result<()> {
	let usage = usage_response(json!({"input_tokens": 10, "output_tokens": 3}))?.usage;
	assert_eq!(usage.prompt_tokens, Some(10));
	assert_eq!(usage.total_tokens, Some(13));
	assert!(usage.error.is_none());
	Ok(())
}

#[test]
fn test_non_stream_usage_non_object_payload_is_reported() -> Result<()> {
	let usage = usage_response(json!("oops"))?.usage;
	assert!(usage.prompt_tokens.is_none());
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert!(matches!(
		error.error,
		crate::chat::UsageParseError::InvalidUsagePayload { .. }
	));
	assert_eq!(error.raw_usage.as_ref(), &json!("oops"));
	Ok(())
}

// endregion: --- Usage Range
