use super::*;
use crate::adapter::AdapterKind;
use crate::chat::{ChatMessage, ChatOptions, JsonSpec, Tool, ToolCall, ToolChoice, ToolResponse};

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn test_openai_resp_cache_control_without_eligible_content_does_not_fail_response_request() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let assistant_msg = ChatMessage::assistant(MessageContent::from_parts(vec![ContentPart::ToolCall(ToolCall {
		call_id: "call_1".to_string(),
		fn_name: "get_weather".to_string(),
		fn_arguments: json!({}),
		thought_signatures: None,
	})]))
	.with_options(CacheControl::Ephemeral);
	let chat_req = ChatRequest::new(vec![ChatMessage::user("hello"), assistant_msg]);

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, ChatOptionsSet::default())
			.expect("unsupported breakpoint placement should be ignored");

	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
}

#[test]
fn custom_grammar_tool_and_roundtrip_use_responses_native_items() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let patch = "*** Begin Patch\n*** Update File: source.c\n@@\n-old\n+new\n*** End Patch\n";
	let assistant = ChatMessage::assistant(vec![ToolCall {
		call_id: "call_patch".to_string(),
		fn_name: "apply_patch".to_string(),
		fn_arguments: Value::String(patch.to_string()),
		thought_signatures: None,
	}]);
	let response = ChatMessage::from(ToolResponse::new("call_patch", "Done!"));
	let format = json!({
		"type": "grammar",
		"syntax": "lark",
		"definition": "start: PATCH",
	});
	let request = ChatRequest::new(vec![ChatMessage::user("patch it"), assistant, response]).with_tools(vec![
		Tool::new("apply_patch")
			.with_description("Apply a patch")
			.with_custom_format(format.clone()),
	]);

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, request, ChatOptionsSet::default()).unwrap();
	assert_eq!(
		web_req.payload["tools"][0],
		json!({
			"type": "custom",
			"name": "apply_patch",
			"description": "Apply a patch",
			"format": format,
		})
	);
	let input = web_req.payload["input"].as_array().unwrap();
	assert!(input.iter().any(|item| {
		item["type"] == "custom_tool_call" && item["call_id"] == "call_patch" && item["input"] == patch
	}));
	assert!(input.iter().any(|item| {
		item["type"] == "custom_tool_call_output" && item["call_id"] == "call_patch" && item["output"] == "Done!"
	}));
}

#[test]
fn function_tool_strict_is_sent_only_when_set() -> Result<()> {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let schema = json!({
		"type": "object",
		"properties": {"city": {"type": "string"}}
	});
	let request = ChatRequest::from_user("weather").with_tools(vec![
		Tool::new("unset").with_schema(schema.clone()),
		Tool::new("not_strict").with_schema(schema.clone()).with_strict(false),
		Tool::new("strict").with_schema(schema.clone()).with_strict(true),
	]);

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, request, ChatOptionsSet::default())?;
	let tools = &web_req.payload["tools"];

	assert!(tools[0].get("strict").is_none());
	assert_eq!(tools[0]["parameters"], schema);
	assert_eq!(tools[1]["strict"], false);
	assert_eq!(tools[1]["parameters"], schema);
	assert_eq!(tools[2]["strict"], true);
	assert_eq!(tools[2]["parameters"]["additionalProperties"], false);

	Ok(())
}

#[test]
fn test_openai_resp_omits_stop_and_seed_the_responses_api_rejects() {
	let chat_options = ChatOptions::default()
		.with_stop_sequences(vec!["END".to_string()])
		.with_seed(42)
		.with_top_p(0.3);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-4.1"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
			.expect("to_web_request_data should succeed");

	// The Responses API has no `stop` or `seed`; sending either is an HTTP 400.
	assert!(web_req.payload.get("stop").is_none());
	assert!(web_req.payload.get("seed").is_none());
	assert_eq!(web_req.payload["top_p"], 0.3);
}

#[test]
fn test_openai_resp_extra_body_can_still_set_stop() {
	let chat_options = ChatOptions::default().with_extra_body(json!({"stop": ["END"]}));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
			.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["stop"][0], "END");
}

#[test]
fn test_openai_resp_extra_body_merged_into_response_payload() {
	let chat_options = ChatOptions::default()
		.with_top_p(0.3)
		.with_extra_body(json!({"top_p": 0.9, "metadata": {"source": "test"}}));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
			.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["top_p"], 0.9);
	assert_eq!(web_req.payload["metadata"]["source"], "test");
}

#[test]
fn pydantic_union_schema_is_sanitized_for_responses() {
	let schema = json!({
		"type": "object",
		"properties": {
			"animal": {
				"discriminator": {"propertyName": "kind"},
				"oneOf": [{"$ref": "#/$defs/Cat"}, {"$ref": "#/$defs/Dog"}]
			}
		},
		"$defs": {
			"Cat": {
				"type": "object",
				"properties": {"kind": {"const": "cat"}},
				"required": ["kind"]
			},
			"Dog": {
				"type": "object",
				"properties": {"kind": {"const": "dog"}},
				"required": ["kind"]
			}
		}
	});
	let options = ChatOptions::default().with_response_format(JsonSpec::new("union", schema));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req = OpenAIRespAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("return an animal"),
		options_set,
	)
	.unwrap();

	let animal = &web_req.payload["text"]["format"]["schema"]["properties"]["animal"];
	assert!(animal.get("oneOf").is_none());
	assert_eq!(animal["discriminator"], json!({"propertyName": "kind"}));
	assert_eq!(
		animal["anyOf"],
		json!([{"$ref": "#/$defs/Cat"}, {"$ref": "#/$defs/Dog"}])
	);
}

#[test]
fn dynamic_map_schema_is_sent_to_backend_for_validation() {
	let schema = json!({
		"type": "object",
		"properties": {
			"lookup": {"type": "object", "additionalProperties": {"type": "integer"}}
		}
	});
	let options = ChatOptions::default().with_response_format(JsonSpec::new("mapping", schema));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req = OpenAIRespAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("return a mapping"),
		options_set,
	)
	.unwrap();

	assert_eq!(
		web_req.payload["text"]["format"]["schema"]["properties"]["lookup"]["additionalProperties"],
		json!({"type": "integer"})
	);
}

#[test]
fn test_openai_resp_tool_choice_specific_tool_serialized_on_response_payload() {
	let chat_options = ChatOptions::default().with_tool_choice(ToolChoice::tool("get_weather"));
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let chat_req = ChatRequest::from_user("weather").with_tools(vec![Tool::new("get_weather")]);

	let web_req = OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, options_set)
		.expect("to_web_request_data should succeed");

	assert_eq!(
		web_req.payload["tool_choice"],
		json!({
			"type": "function",
			"name": "get_weather"
		})
	);
}

/// Test that assistant message text content uses "output_text" type (not "input_text").
///
/// This is required by OpenAI's Responses API - assistant content is model output,
/// so it must use "output_text". Using "input_text" causes:
/// "Invalid value: 'input_text'. Supported values are: 'output_text' and 'refusal'."
#[test]
fn test_openai_resp_assistant_message_uses_output_text_content_type() {
	let model_iden = ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-codex");

	// Create a chat request with an assistant message
	let chat_req = ChatRequest::default()
		.with_system("You are a helpful assistant.")
		.append_message(ChatMessage::user("What's the weather?"))
		.append_message(ChatMessage::assistant("The weather is sunny."));

	// Serialize to OpenAI Responses API format
	let parts = OpenAIRespAdapter::into_openai_request_parts(&model_iden, chat_req, None)
		.expect("Should serialize successfully");

	// Find the assistant message in input_items
	let assistant_msg = parts
		.input_items
		.iter()
		.find(|item| {
			item.get("type").and_then(|t| t.as_str()) == Some("message")
				&& item.get("role").and_then(|r| r.as_str()) == Some("assistant")
		})
		.expect("Should have an assistant message");

	// Check the content uses "output_text" type
	let content = assistant_msg
		.get("content")
		.and_then(|c| c.as_array())
		.expect("Assistant message should have content array");

	assert!(!content.is_empty(), "Content should not be empty");

	let first_content = &content[0];
	let content_type = first_content
		.get("type")
		.and_then(|t| t.as_str())
		.expect("Content should have a type");

	assert_eq!(
		content_type, "output_text",
		"Assistant message content should use 'output_text' type, not 'input_text'"
	);
}

#[test]
fn test_openai_resp_gpt_5_6_responses_defaults_to_explicit_cache_mode() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req = OpenAIRespAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)
	.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	assert!(web_req.payload["prompt_cache_options"].get("ttl").is_none());
	assert!(
		web_req.payload["input"][0]["content"][0]
			.get("prompt_cache_breakpoint")
			.is_none()
	);
}

#[test]
fn test_openai_resp_gpt_6_responses_defaults_to_explicit_cache_mode() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};

	let web_req = OpenAIRespAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)
	.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	assert!(web_req.payload["prompt_cache_options"].get("ttl").is_none());
	assert!(
		web_req.payload["input"][0]["content"][0]
			.get("prompt_cache_breakpoint")
			.is_none()
	);
}

#[test]
fn test_openai_resp_gpt_5_6_codex_responses_endpoint_omits_prompt_cache_options() -> Result<()> {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://chatgpt.com/backend-api/codex/"),
	};

	let web_req = OpenAIRespAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	assert!(web_req.payload.get("prompt_cache_options").is_none());
	Ok(())
}

#[test]
fn test_openai_resp_gpt_5_6_responses_cache_key_uses_api_default_cache_mode() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let chat_options = ChatOptions::default().with_prompt_cache_key("stable-key");
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
			.expect("to_web_request_data should succeed");

	assert!(web_req.payload.get("prompt_cache_options").is_none());
	assert!(
		web_req.payload["input"][0]["content"][0]
			.get("prompt_cache_breakpoint")
			.is_none()
	);
}

#[test]
fn test_openai_resp_gpt_5_6_responses_places_breakpoint_on_last_eligible_content_block() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let chat_req = ChatRequest::new(vec![
		ChatMessage::user(vec![
			ContentPart::from_text("stable text"),
			ContentPart::from_binary_url("image/png", "https://example.com/image.png", None),
			ContentPart::from_text("last text"),
		])
		.with_options(CacheControl::Ephemeral),
	]);

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, ChatOptionsSet::default())
			.expect("to_web_request_data should succeed");

	let blocks = web_req.payload["input"][0]["content"]
		.as_array()
		.expect("message content should be an array");
	assert!(blocks[0].get("prompt_cache_breakpoint").is_none());
	assert!(blocks[1].get("prompt_cache_breakpoint").is_none());
	assert_eq!(blocks[2]["prompt_cache_breakpoint"]["mode"], "explicit");
}

#[test]
fn test_openai_resp_gpt_5_6_responses_places_breakpoint_on_a_tool_result() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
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

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, ChatOptionsSet::default())
			.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	let input = web_req.payload["input"].as_array().expect("input should be an array");
	let outputs: Vec<&Value> = input.iter().filter(|item| item["type"] == "function_call_output").collect();
	assert_eq!(outputs.len(), 2);
	// The message's last result carries the breakpoint, as an `input_text` block.
	assert_eq!(outputs[0]["output"], "sunny");
	assert_eq!(
		outputs[1]["output"],
		json!([{ "type": "input_text", "text": "rainy", "prompt_cache_breakpoint": { "mode": "explicit" } }])
	);
}

#[test]
fn test_openai_resp_gpt_5_6_responses_leaves_a_tool_result_without_cache_control_a_string() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let calls = ChatMessage::assistant(vec![ToolCall {
		call_id: "call_1".to_string(),
		fn_name: "get_weather".to_string(),
		fn_arguments: json!({}),
		thought_signatures: None,
	}]);
	let chat_req = ChatRequest::new(vec![
		ChatMessage::user("hello").with_options(CacheControl::Ephemeral),
		calls,
		ChatMessage::from(ToolResponse::new("call_1", "sunny")),
	]);

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, ChatOptionsSet::default())
			.expect("to_web_request_data should succeed");

	let input = web_req.payload["input"].as_array().expect("input should be an array");
	let output = input
		.iter()
		.find(|item| item["type"] == "function_call_output")
		.expect("a function_call_output item");
	assert_eq!(output["output"], "sunny");
}

#[test]
fn test_openai_resp_gpt_5_6_responses_ignores_tool_cache_control() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let chat_req = ChatRequest::from_user("hello")
		.append_tool(Tool::new("get_weather").with_cache_control(CacheControl::Ephemeral));

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, chat_req, ChatOptionsSet::default())
			.expect("tool cache control should be ignored");

	assert_eq!(web_req.payload["prompt_cache_options"]["mode"], "explicit");
	assert!(web_req.payload["tools"][0].get("prompt_cache_breakpoint").is_none());
}

#[test]
fn test_openai_resp_gpt_5_5_responses_keeps_legacy_cache_retention() {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.5"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let chat_options = ChatOptions::default().with_cache_control(CacheControl::Ephemeral24h);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
			.expect("to_web_request_data should succeed");

	assert_eq!(web_req.payload["prompt_cache_retention"], "24h");
	assert!(web_req.payload.get("prompt_cache_options").is_none());
}

#[test]
fn test_openai_resp_adapter_adapters_openai_resp_tool_to_openai_tool_optional_description() -> Result<()> {
	// -- Setup & Fixtures
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let schema = json!({
		"type": "object",
		"properties": {"city": {"type": "string"}}
	});
	let request = ChatRequest::from_user("weather").with_tools(vec![
		Tool::new("without_description").with_schema(schema.clone()),
		Tool::new("with_description")
			.with_schema(schema.clone())
			.with_description("Get the weather"),
	]);

	// -- Exec
	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, request, ChatOptionsSet::default())?;

	// -- Check
	let tools = web_req.payload["tools"].as_array().ok_or("Should have a tools array")?;
	assert_eq!(tools.len(), 2);
	assert_eq!(tools[0]["type"], "function");
	assert_eq!(tools[0]["name"], "without_description");
	assert_eq!(tools[0]["parameters"], schema);
	assert!(tools[0].get("description").is_none());
	assert_eq!(tools[1]["type"], "function");
	assert_eq!(tools[1]["description"], "Get the weather");
	assert_eq!(tools[1]["parameters"], schema);

	Ok(())
}

#[test]
fn test_openai_resp_to_chat_response_captures_reasoning_and_thought_signature() -> Result<()> {
	let model_iden = ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.4-mini");
	let web_response = WebResponse {
		status: reqwest::StatusCode::OK,
		body: json!({
			"id": "resp_123",
			"status": "completed",
			"model": "gpt-5.4-mini-2026-03-17",
			"output": [
				{
					"id": "rs_1",
					"type": "reasoning",
					"encrypted_content": "enc_sig_1",
					"summary": [
						{"type": "summary_text", "text": "**Checking weather**\nLooking up Paris."}
					],
					"content": [
						{"type": "reasoning_text", "text": "Need to call get_weather."}
					]
				},
				{
					"type": "function_call",
					"call_id": "call_1",
					"name": "get_weather",
					"arguments": "{\"city\":\"Paris\"}"
				}
			],
			"usage": {
				"input_tokens": 20,
				"output_tokens": 15,
				"total_tokens": 35
			}
		}),
	};

	let response = OpenAIRespAdapter::to_chat_response(model_iden, web_response, ChatOptionsSet::default())?;

	assert_eq!(
		response.reasoning_content.as_deref(),
		Some("**Checking weather**\nLooking up Paris.\nNeed to call get_weather.")
	);
	assert_eq!(response.content.thought_signatures(), vec!["enc_sig_1"]);

	let tool_calls = response.tool_calls();
	assert_eq!(tool_calls.len(), 1);
	assert_eq!(tool_calls[0].call_id, "call_1");
	assert_eq!(tool_calls[0].fn_name, "get_weather");
	assert_eq!(
		tool_calls[0].thought_signatures.as_deref(),
		Some(["enc_sig_1".to_string()].as_slice())
	);

	Ok(())
}

#[test]
fn test_openai_resp_into_openai_request_parts_does_not_duplicate_mirrored_thought_signatures() -> Result<()> {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.4-mini"),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let assistant_content = MessageContent::from_parts(vec![
		ContentPart::ThoughtSignature("enc_sig_1".to_string()),
		ContentPart::ToolCall(ToolCall {
			call_id: "call_1".to_string(),
			fn_name: "get_weather".to_string(),
			fn_arguments: json!({"city": "Paris"}),
			thought_signatures: Some(vec!["enc_sig_1".to_string()]),
		}),
	]);
	let request = ChatRequest::new(vec![
		ChatMessage::user("weather in Paris"),
		ChatMessage::assistant(assistant_content),
		ChatMessage::from(ToolResponse::new("call_1", "22C")),
	]);

	let web_req =
		OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, request, ChatOptionsSet::default())?;
	let input = web_req.payload["input"].as_array().ok_or("input should be an array")?;
	let reasoning_items: Vec<&Value> = input.iter().filter(|item| item["type"] == "reasoning").collect();

	assert_eq!(
		reasoning_items.len(),
		1,
		"encrypted reasoning blob must not be emitted twice"
	);
	assert_eq!(reasoning_items[0]["encrypted_content"], "enc_sig_1");

	Ok(())
}

#[test]
fn test_openai_resp_to_chat_response_incomplete_reason_sets_stop_reason() -> Result<()> {
	for (reason, expect_max_tokens) in [("max_output_tokens", true), ("content_filter", false)] {
		let model_iden = ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.4-mini");
		let web_response = WebResponse {
			status: reqwest::StatusCode::OK,
			body: json!({
				"id": "resp_123",
				"status": "incomplete",
				"incomplete_details": {"reason": reason},
				"model": "gpt-5.4-mini-2026-03-17",
				"output": []
			}),
		};

		let response = OpenAIRespAdapter::to_chat_response(model_iden, web_response, ChatOptionsSet::default())?;

		match response.stop_reason {
			Some(StopReason::MaxTokens(_)) if expect_max_tokens => (),
			Some(StopReason::ContentFilter(_)) if !expect_max_tokens => (),
			other => panic!("unexpected stop reason for `{reason}`: {other:?}"),
		}
	}

	Ok(())
}

fn resp_payload(model: &str, options: ChatOptions) -> Value {
	let target = ServiceTarget {
		model: ModelIden::new(AdapterKind::OpenAIResp, model),
		auth: AuthData::from_single("test-key"),
		endpoint: OpenAIRespAdapter::default_endpoint(AdapterKind::OpenAIResp),
	};
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&options));
	OpenAIRespAdapter::to_web_request_data(target, ServiceType::Chat, ChatRequest::from_user("hello"), options_set)
		.expect("payload should build")
		.payload
}

#[test]
fn test_openai_resp_reasoning_models_omit_sampling_params() {
	for model in ["o3", "o4-mini", "gpt-5", "gpt-5-mini"] {
		let payload = resp_payload(model, ChatOptions::default().with_temperature(0.5).with_top_p(0.9));
		assert!(payload.get("temperature").is_none(), "temperature sent to {model}");
		assert!(payload.get("top_p").is_none(), "top_p sent to {model}");
	}
}

#[test]
fn test_openai_resp_non_reasoning_models_keep_sampling_params() {
	for model in ["gpt-4o", "gpt-4.1", "gpt-5-chat-latest", "gpt-5.6", "gpt-6-luna", "gpt-6-astra"] {
		let payload = resp_payload(model, ChatOptions::default().with_temperature(0.5).with_top_p(0.9));
		assert_eq!(payload["temperature"], 0.5, "temperature for {model}");
		assert_eq!(payload["top_p"], 0.9, "top_p for {model}");
	}
}

#[test]
fn test_openai_resp_include_reasoning_opts_into_summary_and_encrypted_content() {
	let default_payload = resp_payload("gpt-5", ChatOptions::default());
	assert!(default_payload.get("reasoning").is_none());
	assert!(default_payload.get("include").is_none());

	let accumulate_only_payload = resp_payload("gpt-5", ChatOptions::default().with_stream_accumulation(true));
	assert!(accumulate_only_payload.get("reasoning").is_none());
	assert!(accumulate_only_payload.get("include").is_none());

	let include_payload = resp_payload("gpt-5", ChatOptions::default().with_include_reasoning(true));
	assert_eq!(include_payload["reasoning"]["summary"], "detailed");
	assert_eq!(include_payload["include"], json!(["reasoning.encrypted_content"]));
}

// region:    --- Keyless

fn resp_web_req(auth: AuthData) -> crate::Result<WebRequestData> {
	let target = ServiceTarget {
		endpoint: Endpoint::from_static("https://keyless.example.com/v1/"),
		auth,
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5"),
	};

	OpenAIRespAdapter::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)
}

#[test]
fn test_openai_resp_auth_none_omits_authorization_header() -> Result<()> {
	let web_req = resp_web_req(AuthData::None)?;

	assert!(web_req.headers.get("Authorization").is_none());

	Ok(())
}

#[test]
fn test_openai_resp_auth_key_sets_authorization_header() -> Result<()> {
	let web_req = resp_web_req(AuthData::from_single("test-key"))?;

	assert_eq!(web_req.headers.get("Authorization"), Some("Bearer test-key"));

	Ok(())
}

#[test]
fn test_openai_resp_missing_env_still_fails() {
	let res = resp_web_req(AuthData::from_env("GENAI_TEST_ENV_NAME_THAT_IS_NOT_SET"));

	assert!(matches!(
		res,
		Err(Error::Resolver {
			resolver_error: crate::resolver::Error::ApiKeyEnvNotFound { .. },
			..
		})
	));
}

// endregion: --- Keyless

#[test]
fn test_openai_resp_to_chat_response_separates_commentary_from_answers() -> Result<()> {
	// -- Setup & Fixtures
	let model = ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6");
	let body = json!({
		"id": "resp_1",
		"status": "completed",
		"model": "gpt-5.6",
		"output": [
			{"type": "message", "phase": "commentary", "content": [
				{"type": "output_text", "text": "Hello"},
				{"type": "output_text", "text": "Checking."}
			]},
			{"type": "reasoning", "encrypted_content": "opaque"},
			{"type": "message", "phase": "final_answer", "content": [
				{"type": "output_text", "text": "Hello"}
			]},
			{"type": "message", "phase": "commentary", "content": [
				{"type": "output_text", "text": "Done checking."}
			]}
		]
	});

	// -- Exec
	let response = OpenAIRespAdapter::to_chat_response(
		model,
		WebResponse {
			status: reqwest::StatusCode::OK,
			body,
		},
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(response.first_text(), Some("Hello"));
	assert_eq!(response.texts(), ["Hello"]);
	assert_eq!(response.content.joined_texts().as_deref(), Some("Hello"));
	assert_eq!(response.content.clone().into_joined_texts().as_deref(), Some("Hello"));
	assert_eq!(response.content.clone().into_first_text().as_deref(), Some("Hello"));
	assert_eq!(response.content.clone().into_texts(), ["Hello"]);
	assert_eq!(response.content.thought_signatures(), ["opaque"]);

	let content = response.content;
	assert!(content.contains_commentary());
	assert_eq!(content.commentaries(), ["Hello", "Checking.", "Done checking."]);
	assert_eq!(content.commentary_and_texts(), ["Hello", "Checking.", "Hello", "Done checking."]);
	assert_eq!(
		content.commentary_and_text_parts().map(ContentPart::is_commentary).collect::<Vec<_>>(),
		[true, true, false, true]
	);
	assert_eq!(content.into_commentaries(), ["Hello", "Checking.", "Done checking."]);
	Ok(())
}

#[test]
fn test_openai_resp_from_resp_output_item_defaults_to_text_without_commentary_phase() -> Result<()> {
	// -- Setup & Fixtures
	let message = json!({
		"type": "message",
		"content": [{"type": "output_text", "text": "Hello"}]
	});

	// -- Exec & Check
	for phase in [None, Some(Value::Null), Some(json!("unknown")), Some(json!("final_answer"))] {
		let mut item = message.clone();
		if let Some(phase) = phase {
			item["phase"] = phase;
		}
		let content = MessageContent::from_parts(ContentPart::from_resp_output_item(item)?);
		assert_eq!(content.first_text(), Some("Hello"));
		assert!(!content.contains_commentary());
	}

	let mut item = message;
	item["phase"] = json!("commentary");
	let content = MessageContent::from_parts(ContentPart::from_resp_output_item(item)?);
	assert_eq!(content.first_text(), None);
	assert_eq!(content.joined_texts(), None);
	assert_eq!(content.commentaries(), ["Hello"]);
	assert_eq!(content.size(), "Hello".len());

	let reasoning_only = MessageContent::from(ContentPart::ReasoningContent("thought".to_string()));
	assert!(reasoning_only.commentary_and_texts().is_empty());

	Ok(())
}

#[test]
fn test_openai_resp_into_openai_request_parts_preserves_commentary_around_tool_calls() -> Result<()> {
	// -- Setup & Fixtures
	let model = ModelIden::new(AdapterKind::OpenAIResp, "gpt-5.6");
	let request = ChatRequest::new(vec![
		ChatMessage::user("weather"),
		ChatMessage::assistant(vec![
			ContentPart::Commentary("Checking.".to_string()),
			ContentPart::ToolCall(ToolCall {
				call_id: "call_1".to_string(),
				fn_name: "weather".to_string(),
				fn_arguments: json!({}),
				thought_signatures: None,
			}),
			ContentPart::Commentary("Still checking.".to_string()),
			ContentPart::from_text("Forecast ready."),
		]),
	]);

	// -- Exec
	let parts = OpenAIRespAdapter::into_openai_request_parts(&model, request, None)?;

	// -- Check
	assert_eq!(
		parts.input_items,
		vec![
			json!({"role": "user", "content": "weather"}),
			json!({
				"type": "message", "role": "assistant", "phase": "commentary",
				"content": [{"type": "output_text", "text": "Checking."}]
			}),
			json!({"type": "function_call", "call_id": "call_1", "name": "weather", "arguments": "{}"}),
			json!({
				"type": "message", "role": "assistant", "phase": "commentary",
				"content": [{"type": "output_text", "text": "Still checking."}]
			}),
			json!({
				"type": "message", "role": "assistant",
				"content": [{"type": "output_text", "text": "Forecast ready."}]
			}),
		]
	);
	Ok(())
}
