use super::{OpenAIAdapter, OpenAIToWebRequestOptions};
use crate::adapter::AdapterKind;
use crate::chat::{
	CacheControl, ChatMessage, ChatOptions, ChatOptionsSet, ChatRequest, ContentPart, MessageContent, Tool, ToolCall,
	ToolChoice, ToolResponse,
};
use crate::resolver::{AuthData, Endpoint};
use crate::{ModelIden, ServiceTarget};
use serde_json::{Value, json};

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn test_kunavo_lists_only_chat_models_without_filtering_custom_endpoints() -> Result<()> {
	let body = json!({"data": [
		{"id": "claude-haiku-4-5", "kunavo": {"endpoint": "chat"}},
		{"id": "video-model", "kunavo": {"endpoint": "video"}},
		{"id": "unclassified"},
		{"id": "gpt-5-5", "kunavo": {"endpoint": "chat"}}
	]});

	let chat = OpenAIAdapter::parse_model_names(AdapterKind::Kunavo, body.clone())?;
	assert_eq!(chat, ["claude-haiku-4-5", "gpt-5-5"]);
	let all = OpenAIAdapter::parse_model_names(AdapterKind::Custom(1), body)?;
	assert_eq!(all, ["claude-haiku-4-5", "video-model", "unclassified", "gpt-5-5"]);
	Ok(())
}

#[test]
fn test_cache_control_without_eligible_content_does_not_fail_chat_completion() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let assistant_msg = ChatMessage::assistant(MessageContent::from_parts(vec![ContentPart::ToolCall(ToolCall {
		call_id: "call_1".to_string(),
		fn_name: "get_weather".to_string(),
		fn_arguments: json!({}),
		thought_signatures: None,
	})]))
	.with_options(CacheControl::Ephemeral);
	let chat_req = ChatRequest::new(vec![ChatMessage::user("hello"), assistant_msg]);

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		chat_req,
		ChatOptionsSet::default(),
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");

	Ok(())
}

#[test]
fn test_extra_body_merged_into_chat_completion_payload() -> Result<()> {
	// -- Setup & Fixtures
	let chat_options = ChatOptions::default()
		.with_temperature(0.2)
		.with_extra_body(json!({"temperature": 0.7, "enable_thinking": false}));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		model: test_model(),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["enable_thinking"], false);
	assert_eq!(web_req.payload["temperature"], 0.7);

	Ok(())
}

#[test]
fn test_tool_choice_specific_tool_serialized_on_chat_completion_payload() -> Result<()> {
	// -- Setup & Fixtures
	let chat_options = ChatOptions::default().with_tool_choice(ToolChoice::tool("get_weather"));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		model: test_model(),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let chat_req = ChatRequest::from_user("weather").with_tools(vec![Tool::new("get_weather")]);

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		chat_req,
		options_set,
		None,
	)?;

	// -- Check
	assert_eq!(
		web_req.payload["tool_choice"],
		json!({
			"type": "function",
			"function": { "name": "get_weather" }
		})
	);

	Ok(())
}

#[test]
fn test_null_usage_is_treated_as_absent_usage() -> Result<()> {
	// -- Setup & Fixtures
	let usage = OpenAIAdapter::into_usage(AdapterKind::OpenAI, Value::Null);

	// -- Exec & Check
	assert!(usage.prompt_tokens.is_none());
	assert!(usage.completion_tokens.is_none());
	assert!(usage.total_tokens.is_none());

	Ok(())
}

#[test]
fn test_openai_usage_malformed_count_keeps_valid_counts() -> Result<()> {
	let usage = OpenAIAdapter::into_usage(
		AdapterKind::OpenAI,
		json!({"prompt_tokens": 10, "completion_tokens": "lots", "total_tokens": 12}),
	);

	assert_eq!(usage.prompt_tokens, Some(10));
	assert_eq!(usage.completion_tokens, None);
	assert_eq!(usage.total_tokens, Some(12));
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert_eq!(
		error.error,
		crate::chat::UsageParseError::InvalidTokenCount {
			field: "completion_tokens".to_string()
		}
	);
	assert_eq!(error.raw_usage["completion_tokens"], "lots");
	// The diagnostic carries only the usage payload, not the rest of the response.
	assert!(error.raw_usage.get("choices").is_none());
	Ok(())
}

#[test]
fn test_openai_usage_valid_payload_has_no_error() -> Result<()> {
	let usage = OpenAIAdapter::into_usage(
		AdapterKind::OpenAI,
		json!({
			"prompt_tokens": 11,
			"completion_tokens": 3,
			"total_tokens": 14,
			"prompt_tokens_details": {"cached_tokens": 0}
		}),
	);

	assert_eq!(usage.prompt_tokens, Some(11));
	assert_eq!(usage.completion_tokens, Some(3));
	assert_eq!(usage.total_tokens, Some(14));
	assert!(
		usage.prompt_tokens_details.is_none(),
		"zero details are still compacted away"
	);
	assert!(usage.error.is_none());
	Ok(())
}

#[test]
fn test_openai_usage_clipped_count_is_reported() -> Result<()> {
	let too_big = i64::from(i32::MAX) + 1;
	let usage = OpenAIAdapter::into_usage(
		AdapterKind::OpenAI,
		json!({"prompt_tokens": too_big, "completion_tokens": 2}),
	);

	assert_eq!(usage.prompt_tokens, Some(i32::MAX));
	assert_eq!(usage.completion_tokens, Some(2));
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert_eq!(
		error.error,
		crate::chat::UsageParseError::ClippedTokenCount {
			field: "prompt_tokens".to_string()
		}
	);
	Ok(())
}

#[test]
fn test_openai_usage_non_object_payload_is_reported() -> Result<()> {
	let usage = OpenAIAdapter::into_usage(AdapterKind::OpenAI, json!([1, 2, 3]));

	assert!(usage.prompt_tokens.is_none());
	let error = usage.error.as_ref().ok_or("usage error expected")?;
	assert!(matches!(
		error.error,
		crate::chat::UsageParseError::InvalidUsagePayload { .. }
	));
	assert_eq!(error.raw_usage.as_ref(), &json!([1, 2, 3]));
	Ok(())
}

#[test]
fn test_xai_usage_saturates_completion_tokens() -> Result<()> {
	// -- Setup & Fixtures
	let max = i32::MAX;
	let cases = [
		(AdapterKind::Xai, json!(35), 192, 227),
		(AdapterKind::Xai, json!(max - 10), 10, max),
		(AdapterKind::Xai, json!(max), 1, max),
		(AdapterKind::Xai, Value::Null, 192, 192),
		(AdapterKind::OpenAI, json!(35), 192, 35),
	];

	for (adapter, completion, reasoning, expected) in cases {
		// -- Exec
		let usage = OpenAIAdapter::into_usage(
			adapter,
			json!({
				"completion_tokens": completion,
				"total_tokens": 1000,
				"completion_tokens_details": {"reasoning_tokens": reasoning}
			}),
		);

		// -- Check
		assert_eq!(usage.completion_tokens, Some(expected));
		assert_eq!(usage.total_tokens, Some(1000));
	}

	Ok(())
}

/// When an assistant message carries reasoning_content, it must appear
/// in the serialized JSON so providers that require it (Kimi, DeepSeek)
/// don't reject the request.
#[test]
fn test_reasoning_content_serialized_on_assistant_message() -> Result<()> {
	// -- Setup & Fixtures
	let tool_call = ToolCall {
		call_id: "call_1".to_string(),
		fn_name: "get_weather".to_string(),
		fn_arguments: serde_json::json!({"city": "Paris"}),
		thought_signatures: None,
	};

	let assistant_msg = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::Text("Let me check.".to_string()),
		ContentPart::ToolCall(tool_call),
	]))
	.with_reasoning_content(Some("I should look up the weather.".to_string()));

	let chat_req = ChatRequest::new(vec![ChatMessage::user("What's the weather in Paris?"), assistant_msg]);

	// -- Exec
	let parts = OpenAIAdapter::into_openai_request_parts(&test_model(), chat_req, None)?;

	// -- Check
	// The assistant message is the second message (after user)
	let assistant_json = parts
		.messages
		.get(1)
		.ok_or_else(|| std::io::Error::other("assistant message should be present"))?;
	assert_eq!(assistant_json["role"], "assistant");
	assert_eq!(
		assistant_json["reasoning_content"], "I should look up the weather.",
		"reasoning_content should be present in serialized assistant message"
	);

	Ok(())
}

/// When reasoning_content is None, the field should not appear in the JSON.
#[test]
fn test_no_reasoning_content_when_absent() -> Result<()> {
	// -- Setup & Fixtures
	let chat_req = ChatRequest::new(vec![ChatMessage::user("Hello"), ChatMessage::assistant("Hi there!")]);

	// -- Exec
	let parts = OpenAIAdapter::into_openai_request_parts(&test_model(), chat_req, None)?;

	// -- Check
	let assistant_json = parts
		.messages
		.get(1)
		.ok_or_else(|| std::io::Error::other("assistant message should be present"))?;
	assert_eq!(assistant_json["role"], "assistant");
	assert!(
		assistant_json.get("reasoning_content").is_none(),
		"reasoning_content should be absent when not set"
	);

	Ok(())
}

/// OpenRouter needs `reasoning_details` back verbatim and in order for a
/// multi-turn tool round trip to keep the model's continuity token: a signed
/// or encrypted block cannot be rebuilt from the plaintext. The entries the
/// response path captured as `Custom` parts go out again as the same array,
/// beside the plaintext `reasoning_content` echo.
#[test]
fn test_reasoning_details_echoed_verbatim_on_assistant_message() -> Result<()> {
	// -- Setup & Fixtures
	let signed = json!({
		"type": "reasoning.text",
		"text": "Read the file first.",
		"signature": "sig-1",
		"format": "anthropic-claude-v1",
		"index": 0
	});
	let encrypted = json!({
		"type": "reasoning.encrypted",
		"data": "opaque-bytes",
		"format": "openai-responses-v1",
		"index": 1
	});
	let tool_call = ToolCall {
		call_id: "call_1".to_string(),
		fn_name: "read_file".to_string(),
		fn_arguments: json!({"path": "/runbook"}),
		thought_signatures: None,
	};
	let assistant_msg = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::from_custom(signed.clone(), None),
		ContentPart::from_custom(encrypted.clone(), None),
		ContentPart::ReasoningContent("Read the file first.".to_string()),
		ContentPart::ToolCall(tool_call),
	]));
	let chat_req = ChatRequest::new(vec![ChatMessage::user("Read /runbook."), assistant_msg]);

	// -- Exec
	let parts = OpenAIAdapter::into_openai_request_parts(&test_model(), chat_req, None)?;

	// -- Check
	let assistant_json = parts
		.messages
		.get(1)
		.ok_or_else(|| std::io::Error::other("assistant message should be present"))?;
	assert_eq!(
		assistant_json["reasoning_details"],
		json!([signed, encrypted]),
		"every entry, verbatim, in order"
	);
	assert_eq!(
		assistant_json["reasoning_content"], "Read the file first.",
		"the plaintext echo stays beside it"
	);
	assert_eq!(assistant_json["tool_calls"][0]["id"], "call_1");

	Ok(())
}

/// Strict OpenAI-compatible providers refuse an unknown `reasoning_details` field (Groq with a
/// 400, Mistral with a 422), so a conversation moving away from the gateway that made the blocks
/// drops them. Blocks captured on this adapter, or with no origin on them, still go back.
#[test]
fn test_reasoning_details_from_another_adapter_are_not_echoed() -> Result<()> {
	// -- Setup & Fixtures
	let block = |text: &str| json!({"type": "reasoning.text", "text": text, "index": 0});
	let open_router = ModelIden::new(AdapterKind::OpenRouter, "anthropic/claude-sonnet-4");
	let chat_req = || {
		ChatRequest::new(vec![
			ChatMessage::user("Hi"),
			ChatMessage::assistant(MessageContent::from_parts(vec![
				ContentPart::from_custom(block("stamped"), Some(open_router.clone())),
				ContentPart::from_custom(block("no origin"), None),
				ContentPart::Text("Done.".to_string()),
			])),
		])
	};

	// -- Exec
	let to_groq = OpenAIAdapter::into_openai_request_parts(&ModelIden::new(AdapterKind::Groq, "m"), chat_req(), None)?;
	let to_gateway = OpenAIAdapter::into_openai_request_parts(&open_router, chat_req(), None)?;

	// -- Check
	assert_eq!(to_groq.messages[1]["reasoning_details"], json!([block("no origin")]));
	assert_eq!(
		to_gateway.messages[1]["reasoning_details"],
		json!([block("stamped"), block("no origin")])
	);

	Ok(())
}

/// A `Custom` part that is not a reasoning block stays ignored on this wire,
/// as before: only entries whose `type` starts with `reasoning.` are echoed.
#[test]
fn test_custom_parts_that_are_not_reasoning_blocks_are_not_echoed() -> Result<()> {
	// -- Setup & Fixtures
	let assistant_msg = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::from_custom(json!({"type": "server_tool_use", "id": "srv_1"}), None),
		ContentPart::Text("Done.".to_string()),
	]));
	let chat_req = ChatRequest::new(vec![ChatMessage::user("Hi"), assistant_msg]);

	// -- Exec
	let parts = OpenAIAdapter::into_openai_request_parts(&test_model(), chat_req, None)?;

	// -- Check
	let assistant_json = parts
		.messages
		.get(1)
		.ok_or_else(|| std::io::Error::other("assistant message should be present"))?;
	assert!(assistant_json.get("reasoning_details").is_none());
	assert_eq!(assistant_json["content"], "Done.");

	Ok(())
}

#[test]
fn test_gpt_5_6_chat_completion_defaults_to_explicit_cache_mode() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	assert!(web_req.payload["prompt_cache_options"].get("ttl").is_none());
	assert!(web_req.payload["messages"][0]["content"]["prompt_cache_breakpoint"].is_null());

	Ok(())
}

#[test]
fn test_gpt_6_chat_completion_defaults_to_explicit_cache_mode() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-6-astra"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	assert!(web_req.payload["prompt_cache_options"].get("ttl").is_none());
	assert!(web_req.payload["messages"][0]["content"]["prompt_cache_breakpoint"].is_null());

	Ok(())
}

#[test]
fn test_gpt_5_6_chat_completion_cache_key_uses_api_default_mode() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.6-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let options = ChatOptions::default().with_prompt_cache_key("stable-key");
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
		None,
	)?;

	// -- Check
	assert!(web_req.payload.get("prompt_cache_options").is_none());
	assert!(web_req.payload["messages"][0]["content"]["prompt_cache_breakpoint"].is_null());

	Ok(())
}

#[test]
fn test_gpt_5_6_chat_completion_places_breakpoint_on_last_eligible_block() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let chat_req = ChatRequest::new(vec![
		ChatMessage::user(vec![
			ContentPart::from_text("stable text"),
			ContentPart::from_binary_url("image/png", "https://example.com/image.png", None),
			ContentPart::from_text("last text"),
		])
		.with_options(CacheControl::Ephemeral),
	]);

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		chat_req,
		ChatOptionsSet::default(),
		None,
	)?;

	// -- Check
	let blocks = web_req.payload["messages"][0]["content"]
		.as_array()
		.ok_or_else(|| std::io::Error::other("message content should be an array"))?;
	let first = blocks.first().ok_or_else(|| std::io::Error::other("missing first block"))?;
	assert!(first["prompt_cache_breakpoint"].is_null());

	let image = blocks.get(1).ok_or_else(|| std::io::Error::other("missing image block"))?;
	assert!(image["prompt_cache_breakpoint"].is_null());

	let last = blocks.get(2).ok_or_else(|| std::io::Error::other("missing last block"))?;
	assert_eq!(last["prompt_cache_breakpoint"]["mode"], "explicit");

	Ok(())
}

#[test]
fn test_gpt_5_6_chat_completion_places_breakpoint_on_a_tool_result() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let calls = ChatMessage::assistant(vec![
		ToolCall {
			call_id: "call_1".to_string(),
			fn_name: "get_weather".to_string(),
			fn_arguments: json!({}),
			thought_signatures: None,
		},
		ToolCall {
			call_id: "call_2".to_string(),
			fn_name: "get_weather".to_string(),
			fn_arguments: json!({}),
			thought_signatures: None,
		},
	]);
	let results = ChatMessage::from(vec![
		ToolResponse::new("call_1", "sunny"),
		ToolResponse::new("call_2", "rainy"),
	])
	.with_options(CacheControl::Ephemeral);
	let chat_req = ChatRequest::new(vec![ChatMessage::user("hello"), calls, results]);

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		chat_req,
		ChatOptionsSet::default(),
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	let messages = web_req.payload["messages"]
		.as_array()
		.ok_or_else(|| std::io::Error::other("messages should be an array"))?;
	let tools: Vec<&Value> = messages.iter().filter(|message| message["role"] == "tool").collect();
	assert_eq!(tools.len(), 2);
	// The message's last result carries the breakpoint, as a `text` block.
	assert_eq!(tools[0]["content"], "sunny");
	assert_eq!(
		tools[1]["content"],
		json!([{ "type": "text", "text": "rainy", "prompt_cache_breakpoint": { "mode": "explicit" } }])
	);

	Ok(())
}

#[test]
fn test_gpt_5_5_chat_completion_keeps_legacy_cache_retention() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.5"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let options = ChatOptions::default().with_cache_control(CacheControl::Ephemeral24h);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["prompt_cache_retention"], "24h");
	assert!(web_req.payload.get("prompt_cache_options").is_none());

	Ok(())
}

#[test]
fn test_gpt_5_6_chat_completion_ignores_tool_cache_control() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let chat_req = ChatRequest::from_user("hello")
		.append_tool(Tool::new("get_weather").with_cache_control(CacheControl::Ephemeral));

	// -- Exec
	let web_req = OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		chat_req,
		ChatOptionsSet::default(),
		None,
	)?;

	// -- Check
	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	assert!(web_req.payload["tools"][0].get("prompt_cache_breakpoint").is_none());

	Ok(())
}

// region:    --- Managed Thinking

#[test]
fn test_managed_body_thinking_disables_zero_effort() -> Result<()> {
	// -- Setup & Fixtures
	let options = ChatOptions::default().with_reasoning_effort(crate::chat::ReasoningEffort::Zero);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let payload = payload("test-model", options_set, Some(managed_options()))?;

	// -- Check
	assert_eq!(payload["thinking"]["type"], "disabled");
	assert!(payload.get("reasoning_effort").is_none());

	Ok(())
}

#[test]
fn test_managed_body_thinking_enables_max_effort() -> Result<()> {
	// -- Setup & Fixtures
	let options = ChatOptions::default().with_reasoning_effort(crate::chat::ReasoningEffort::Max);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let payload = payload("test-model", options_set, Some(managed_options()))?;

	// -- Check
	assert_eq!(payload["thinking"]["type"], "enabled");
	assert_eq!(payload["reasoning_effort"], "max");

	Ok(())
}

#[test]
fn test_managed_body_thinking_enables_keyword_effort() -> Result<()> {
	// -- Setup & Fixtures
	let options = ChatOptions::default().with_reasoning_effort(crate::chat::ReasoningEffort::Low);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let payload = payload("test-model", options_set, Some(managed_options()))?;

	// -- Check
	assert_eq!(payload["thinking"]["type"], "enabled");
	assert_eq!(payload["reasoning_effort"], "low");

	Ok(())
}

#[test]
fn test_managed_body_thinking_preserves_budget_behavior() -> Result<()> {
	// -- Setup & Fixtures
	let options = ChatOptions::default().with_reasoning_effort(crate::chat::ReasoningEffort::Budget(1024));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let payload = payload("test-model", options_set, Some(managed_options()))?;

	// -- Check
	assert_eq!(payload["thinking"]["type"], "enabled");
	assert!(payload.get("reasoning_effort").is_none());

	Ok(())
}

#[test]
fn test_managed_body_thinking_omits_fields_without_effort() -> Result<()> {
	// -- Setup & Fixtures
	let options_set = ChatOptionsSet::default();

	// -- Exec
	let payload = payload("test-model", options_set, Some(managed_options()))?;

	// -- Check
	assert!(payload.get("thinking").is_none());
	assert!(payload.get("reasoning_effort").is_none());

	Ok(())
}

#[test]
fn test_managed_body_disabled_thinking_preserves_reasoning_effort_payload() -> Result<()> {
	// -- Setup & Fixtures
	let options = ChatOptions::default().with_reasoning_effort(crate::chat::ReasoningEffort::Max);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));

	// -- Exec
	let payload = payload("test-model", options_set, None)?;

	// -- Check
	assert!(payload.get("thinking").is_none());
	assert_eq!(payload["reasoning_effort"], "max");

	Ok(())
}

#[test]
fn test_managed_body_thinking_uses_model_name_derived_effort() -> Result<()> {
	// -- Setup & Fixtures
	let candidates = ["test-model-high", "test-model:high", "test-model@high"];

	// -- Exec
	let (model_name, derived_effort) = candidates
		.into_iter()
		.find_map(|model_name| {
			let (effort, _) = crate::chat::ReasoningEffort::from_model_name(model_name);
			effort.map(|effort| (model_name, effort))
		})
		.ok_or_else(|| std::io::Error::other("a supported model-name reasoning suffix should be available"))?;
	let payload = payload(model_name, ChatOptionsSet::default(), Some(managed_options()))?;

	// -- Check
	assert!(matches!(derived_effort, crate::chat::ReasoningEffort::High));
	assert_eq!(payload["thinking"]["type"], "enabled");
	assert_eq!(payload["reasoning_effort"], "high");

	Ok(())
}

// endregion: --- Managed Thinking

// region:    --- Max Tokens Key

#[test]
fn test_max_tokens_key_by_model() -> Result<()> {
	// -- Setup & Fixtures
	let options = ChatOptions::default().with_max_tokens(256);
	// (model name, expects "max_completion_tokens")
	let cases = [
		("gpt-4o", false),
		("gpt-5.6", true),
		("gpt-6", true),
		("gpt-6-luna", true),
		("o3-mini", true),
	];

	for (model_name, expects_completion_key) in cases {
		// -- Exec
		let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));
		let payload = payload(model_name, options_set, None)?;

		// -- Check
		if expects_completion_key {
			assert_eq!(payload["max_completion_tokens"], 256, "model: {model_name}");
			assert!(payload.get("max_tokens").is_none(), "model: {model_name}");
		} else {
			assert_eq!(payload["max_tokens"], 256, "model: {model_name}");
			assert!(payload.get("max_completion_tokens").is_none(), "model: {model_name}");
		}
	}

	Ok(())
}

// endregion: --- Max Tokens Key

// region:    --- Support

fn test_model() -> ModelIden {
	ModelIden::new(AdapterKind::OpenAI, "test-model")
}

fn target(model_name: &str) -> ServiceTarget {
	ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, model_name),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	}
}

fn managed_options() -> OpenAIToWebRequestOptions {
	OpenAIToWebRequestOptions {
		managed_body_thinking: true,
		..Default::default()
	}
}

fn payload(
	model_name: &str,
	options_set: ChatOptionsSet<'_, '_>,
	custom: Option<OpenAIToWebRequestOptions>,
) -> Result<Value> {
	Ok(OpenAIAdapter::util_to_web_request_data(
		target(model_name),
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
		custom,
	)?
	.payload)
}

// endregion: --- Support

fn chat_payload(model: &str, options: ChatOptions) -> Value {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAI, model),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://api.openai.com/v1/"),
	};
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));
	OpenAIAdapter::util_to_web_request_data(
		target,
		crate::adapter::ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
		None,
	)
	.expect("payload should build")
	.payload
}

/// Reasoning models answer `temperature`, `top_p` and `stop` with an HTTP 400.
#[test]
fn test_openai_reasoning_models_omit_sampling_params_and_stop() {
	for model in ["o1", "o3", "o3-mini", "o4-mini", "gpt-5", "gpt-5-mini", "gpt-5-nano"] {
		let options = ChatOptions::default()
			.with_temperature(0.5)
			.with_top_p(0.9)
			.with_stop_sequences(vec!["END".to_string()]);
		let payload = chat_payload(model, options);
		assert!(payload.get("temperature").is_none(), "temperature sent to {model}");
		assert!(payload.get("top_p").is_none(), "top_p sent to {model}");
		assert!(payload.get("stop").is_none(), "stop sent to {model}");
	}
}

#[test]
fn test_openai_non_reasoning_models_keep_sampling_params_and_stop() {
	for model in ["gpt-4o", "gpt-4.1", "gpt-5-chat-latest", "gpt-5.6", "gpt-6-luna", "gpt-6-astra"] {
		let options = ChatOptions::default()
			.with_temperature(0.5)
			.with_top_p(0.9)
			.with_stop_sequences(vec!["END".to_string()]);
		let payload = chat_payload(model, options);
		assert_eq!(payload["temperature"], 0.5, "temperature for {model}");
		assert_eq!(payload["top_p"], 0.9, "top_p for {model}");
		assert_eq!(payload["stop"], json!(["END"]), "stop for {model}");
	}
}

#[test]
fn test_openai_stream_include_usage_opt_in() {
	let build = |options: ChatOptions| {
		let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));
		OpenAIAdapter::util_to_web_request_data(
			target("gpt-4o-mini"),
			crate::adapter::ServiceType::ChatStream,
			ChatRequest::from_user("hello"),
			options_set,
			None,
		)
		.expect("payload should build")
		.payload
	};

	let default_payload = build(ChatOptions::default());
	assert!(default_payload.get("stream_options").is_none());

	let accum_only = build(ChatOptions::default().with_stream_accumulation(true));
	assert!(accum_only.get("stream_options").is_none());

	let with_usage = build(ChatOptions::default().with_include_usage(true));
	assert_eq!(with_usage["stream_options"], json!({"include_usage": true}));
}

// region:    --- Anonymous Auth

fn openai_chat_web_req(auth: AuthData) -> crate::Result<crate::adapter::WebRequestData> {
	openai_chat_web_req_for_kind(AdapterKind::OpenAI, auth)
}

fn openai_chat_web_req_for_kind(kind: AdapterKind, auth: AuthData) -> crate::Result<crate::adapter::WebRequestData> {
	use crate::adapter::{Adapter, ServiceType};

	let target = ServiceTarget {
		model: ModelIden::new(kind, "some-model"),
		auth,
		endpoint: Endpoint::from_static("https://keyless.example.com/v1/"),
	};
	OpenAIAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)
}

#[test]
fn test_openai_chat_auth_none_omits_authorization_header() -> Result<()> {
	let web_req = openai_chat_web_req(AuthData::None)?;

	assert!(web_req.headers.get("Authorization").is_none());

	Ok(())
}

#[test]
fn test_openai_chat_auth_key_sets_authorization_header() -> Result<()> {
	let web_req = openai_chat_web_req(AuthData::from_single("test-key"))?;

	assert_eq!(web_req.headers.get("Authorization"), Some("Bearer test-key"));

	Ok(())
}

#[test]
fn test_openai_chat_auth_missing_env_still_fails() {
	let res = openai_chat_web_req(AuthData::from_env("GENAI_TEST_ENV_NAME_THAT_IS_NOT_SET"));

	assert!(matches!(
		res,
		Err(crate::Error::Resolver {
			resolver_error: crate::resolver::Error::ApiKeyEnvNotFound { .. },
			..
		})
	));
}

#[test]
fn test_openai_chat_auth_none_still_fails_for_delegating_adapter() {
	for kind in [AdapterKind::Groq, AdapterKind::Custom(0)] {
		let res = openai_chat_web_req_for_kind(kind, AuthData::None);

		assert!(
			matches!(
				res,
				Err(crate::Error::Resolver {
					resolver_error: crate::resolver::Error::ResolverAuthDataNotSingleValue,
					..
				})
			),
			"{kind:?} must still require a key"
		);
	}
}

// endregion: --- Anonymous Auth

#[test]
fn test_input_audio_format_normalizes_content_type() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [
		("audio/wav", "wav"),
		("audio/mpeg", "mp3"),
		("audio/mp3", "mp3"),
		("audio/x-wav", "wav"),
		("audio/vnd.wave", "wav"),
		("Audio/MPEG", "mp3"),
		(" audio/wav ", "wav"),
		("audio/wav; codecs=1", "wav"),
	];

	for (content_type, expected) in cases {
		let msg = ChatMessage::user(MessageContent::from_parts(vec![ContentPart::from_binary_base64(
			content_type,
			"AAAA",
			None,
		)]));

		// -- Exec
		let parts = OpenAIAdapter::into_openai_request_parts(&test_model(), ChatRequest::new(vec![msg]), None)?;

		// -- Check
		assert_eq!(
			parts.messages[0]["content"][0]["input_audio"]["format"], expected,
			"for {content_type:?}"
		);
	}

	Ok(())
}
