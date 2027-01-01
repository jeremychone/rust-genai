//! genai ChatRequest ↔ Bedrock Converse JSON mapping.
//!
//! Converse normalizes message shape across all Bedrock publishers, so the main wire-format
//! work lives here. Publisher-specific bits (reasoning budget, etc.) go under
//! `additionalModelRequestFields` via [`BedrockPublisher`].

use crate::adapter::adapters::anthropic::{AnthropicAdapter, AnthropicModel, insert_anthropic_reasoning};
use crate::adapter::adapters::support::{ensure_usage_object, sum_usage_tokens, usage_error, usage_tokens};
use crate::chat::{
	Binary, BinarySource, ChatOptionsSet, ChatRequest, ChatResponse, ChatRole, ContentPart, MessageContent,
	ReasoningEffort, StopReason, Tool, ToolCall, ToolChoice, ToolName, Usage, UsageParseError,
};
use crate::webc::WebResponse;
use crate::{Error, ModelIden, Result};
use serde_json::{Map, Value, json};
use tracing::warn;
use value_ext::JsonValueExt;

/// Which Bedrock publisher a model ID targets. Used only to fill
/// `additionalModelRequestFields` — message shape is identical across publishers.
#[derive(Debug, Clone, Copy)]
pub(super) enum BedrockPublisher {
	Anthropic,
	AmazonNova,
	OpenAI,
	Other,
}

const INFERENCE_PROFILE_PREFIXES: &[&str] = &["us", "us-gov", "eu", "apac", "au", "ca", "jp", "in", "global"];

impl BedrockPublisher {
	/// Model IDs are of the form `<publisher>.<model>...` or
	/// `<geo>.<publisher>.<model>...` (cross-region inference profiles).
	pub(super) fn from_model_id(model_id: &str) -> Self {
		let mut segments = model_id.split('.');
		let first = segments.next().unwrap_or_default();
		let publisher = if INFERENCE_PROFILE_PREFIXES.contains(&first) {
			segments.next().unwrap_or_default()
		} else {
			first
		};

		match publisher {
			"anthropic" => Self::Anthropic,
			"amazon" => Self::AmazonNova, // Nova models; Titan would also hit this
			"openai" => Self::OpenAI,
			_ => Self::Other,
		}
	}
}

/// Build the JSON body for a Converse / ConverseStream call.
pub(super) fn build_converse_payload(
	model_iden: &ModelIden,
	chat_req: ChatRequest,
	options_set: ChatOptionsSet<'_, '_>,
) -> Result<Value> {
	let (_, model_name) = model_iden.model_name.namespace_and_name();
	let (suffix_effort, model_name) = ReasoningEffort::from_model_name(model_name);
	let reasoning_effort = options_set.reasoning_effort().or(suffix_effort.as_ref());
	let publisher = BedrockPublisher::from_model_id(model_name);

	let ConverseRequestParts {
		system,
		messages,
		tools,
	} = into_converse_request_parts(chat_req, publisher)?;

	let mut payload = json!({});

	if let Some(system) = system {
		payload.x_insert("system", system)?;
	}

	// -- Tools (before messages)
	if let Some(tools) = tools {
		let mut tool_config = json!({ "tools": tools });
		if let Some(tool_choice) = converse_tool_choice(options_set.tool_choice()) {
			tool_config.x_insert("toolChoice", tool_choice)?;
		}
		payload.x_insert("toolConfig", tool_config)?;
	}

	// -- Messages (after tools)
	payload.x_insert("messages", messages)?;

	// inferenceConfig
	let mut inference: Map<String, Value> = Map::new();
	// Apply Nova's compatibility guard whenever the effective effort maps to high, including
	// when it comes from a model-name suffix. This avoids a Bedrock validation error without
	// imposing an adapter-side token cap. Stop sequences remain independent of this guard.
	let is_nova_high_effort = nova_high_effort(publisher, reasoning_effort);
	if let Some(max_tokens) = resolve_max_tokens(&options_set, publisher, model_name, is_nova_high_effort) {
		inference.insert("maxTokens".to_string(), json!(max_tokens));
	}
	if is_nova_high_effort {
		// Nova rejects maxTokens, temperature and topP alongside high reasoning effort.
		if options_set.max_tokens().is_some() || options_set.temperature().is_some() || options_set.top_p().is_some() {
			warn!(
				"Bedrock Nova: max_tokens, temperature and top_p are not allowed with high reasoning effort; omitting them"
			);
		}
	} else {
		// Some Anthropic models only accept default sampling values and answer temperature / topP with a 400.
		let supports_sampling = match publisher {
			BedrockPublisher::Anthropic => {
				AnthropicModel::parse(anthropic_model_name(model_name))
					.capabilities()
					.supports_sampling_params
			}
			_ => true,
		};
		if supports_sampling {
			if let Some(temperature) = options_set.temperature() {
				inference.insert("temperature".to_string(), json!(temperature));
			}
			if let Some(top_p) = options_set.top_p() {
				inference.insert("topP".to_string(), json!(top_p));
			}
		} else if options_set.temperature().is_some() || options_set.top_p().is_some() {
			warn!("Bedrock '{model_name}': temperature and top_p are not supported by this model and were not sent");
		}
	}
	if !options_set.stop_sequences().is_empty() {
		inference.insert("stopSequences".to_string(), json!(options_set.stop_sequences()));
	}
	if !inference.is_empty() {
		payload.x_insert("inferenceConfig", Value::Object(inference))?;
	}

	// additionalModelRequestFields — publisher-specific (reasoning, etc.)
	if let Some(effort) = reasoning_effort
		&& let Some(additional) = publisher_additional_fields(
			publisher,
			model_name,
			effort,
			options_set.include_reasoning().unwrap_or_default(),
		)? {
		payload.x_insert("additionalModelRequestFields", additional)?;
	}

	Ok(payload)
}

/// Map a genai `ToolChoice` to the Converse `toolConfig.toolChoice` union.
/// DOC: <https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_ToolChoice.html>
fn converse_tool_choice(tool_choice: Option<&ToolChoice>) -> Option<Value> {
	match tool_choice? {
		ToolChoice::Auto => Some(json!({ "auto": {} })),
		ToolChoice::Required => Some(json!({ "any": {} })),
		ToolChoice::Tool { name } => Some(json!({ "tool": { "name": name } })),
		// Converse has no "none" member; the model default (auto) applies.
		ToolChoice::None => {
			warn!("Bedrock Converse: tool_choice 'none' is not supported and was not sent");
			None
		}
	}
}

/// Parse a Converse JSON response into a genai `ChatResponse`.
pub(super) fn parse_converse_response(model_iden: ModelIden, web_response: WebResponse) -> Result<ChatResponse> {
	let WebResponse { mut body, .. } = web_response;

	// -- Stop reason
	let stop_reason = body
		.x_take::<Option<String>>("stopReason")
		.ok()
		.flatten()
		.map(|s| StopReason::from(normalize_stop_reason(s.as_str()).to_string()));

	// -- Usage
	let usage_value = body.x_take::<Value>("usage").ok();
	let usage = usage_value.map(parse_usage).unwrap_or_default();

	// -- Content — output.message.content is an array of blocks
	let content_items: Vec<Value> = body.x_take("/output/message/content").unwrap_or_default();

	let mut content: MessageContent = MessageContent::default();
	let mut reasoning_content: Vec<String> = Vec::new();
	let mut thought_signatures: Vec<String> = Vec::new();

	for mut item in content_items {
		// Each item has exactly one field indicating block type.
		if let Ok(text) = item.x_take::<String>("text") {
			content.push(ContentPart::from_text(text));
		} else if let Ok(mut tool_use) = item.x_take::<Value>("toolUse") {
			let call_id = tool_use.x_take::<String>("toolUseId")?;
			let fn_name = tool_use.x_take::<String>("name")?;
			let fn_arguments = tool_use.x_take::<Value>("input").unwrap_or_default();
			content.push(ContentPart::ToolCall(ToolCall {
				call_id,
				fn_name,
				fn_arguments,
				thought_signatures: None,
			}));
		} else if let Ok(mut reasoning) = item.x_take::<Value>("reasoningContent") {
			// Converse reasoning block: `{ reasoningText: { text, signature? } }` or
			// `{ redactedContent: <base64> }`. Signed and redacted blocks are kept as content
			// parts so the turn can be replayed (see `assistant_content_to_converse_blocks`).
			if let Ok(redacted) = reasoning.x_take::<String>("redactedContent") {
				thought_signatures.push(redacted.clone());
				content.push(ContentPart::ThoughtSignature(redacted));
			} else if let Ok(text) = reasoning.x_take::<String>("/reasoningText/text") {
				if let Ok(signature) = reasoning.x_take::<String>("/reasoningText/signature") {
					thought_signatures.push(signature.clone());
					content.push(ContentPart::ThoughtSignature(signature));
					content.push(ContentPart::ReasoningContent(text.clone()));
				}
				reasoning_content.push(text);
			}
		} else {
			// Unknown block type — preserve as custom for forward-compat.
			content.push(ContentPart::from_custom(item, Some(model_iden.clone())));
		}
	}

	// Mirror the signatures onto the first tool call, as the streaming `StreamEnd` does, for
	// callers that only keep the tool calls.
	if !thought_signatures.is_empty()
		&& let Some(tool_call) = content.iter_mut().find_map(|part| match part {
			ContentPart::ToolCall(tool_call) => Some(tool_call),
			_ => None,
		}) {
		tool_call.thought_signatures = Some(thought_signatures);
	}

	let reasoning_content = if reasoning_content.is_empty() {
		None
	} else {
		Some(reasoning_content.join("\n"))
	};

	let provider_model_iden = model_iden.clone();

	Ok(ChatResponse {
		content,
		reasoning_content,
		model_iden,
		provider_model_iden,
		stop_reason,
		usage,
		captured_raw_body: None,
		response_headers: None, // Set by the client exec_chat
		response_id: None,
	})
}

/// Map Converse `stopReason` values onto the set expected by `StopReason::from`.
/// Converse values include: end_turn, tool_use, max_tokens, stop_sequence, guardrail_intervened, content_filtered.
pub(super) fn normalize_stop_reason(converse_reason: &str) -> &str {
	// genai's StopReason::from already handles common names ("end_turn", "tool_use", "max_tokens",
	// "stop_sequence"). Pass through as-is.
	converse_reason
}

pub(super) fn parse_usage(usage_value: Value) -> Usage {
	if usage_value.is_null() {
		return Usage::default();
	}
	let raw_usage = usage_value.clone();
	let mut parse_error: Option<UsageParseError> = None;
	if !ensure_usage_object(&usage_value, &mut parse_error) {
		return Usage {
			error: usage_error(raw_usage, parse_error),
			..Default::default()
		};
	}

	let input_tokens = usage_tokens(&usage_value, "inputTokens", &mut parse_error).unwrap_or(0);
	let output_tokens = usage_tokens(&usage_value, "outputTokens", &mut parse_error).unwrap_or(0);
	let total_tokens = match usage_tokens(&usage_value, "totalTokens", &mut parse_error) {
		Some(total) => total,
		None => sum_usage_tokens("total_tokens", &[input_tokens, output_tokens], &mut parse_error),
	};

	// Bedrock reports cache stats under cacheReadInputTokens / cacheWriteInputTokens when supported.
	let cache_read = usage_tokens(&usage_value, "cacheReadInputTokens", &mut parse_error);
	let cache_write = usage_tokens(&usage_value, "cacheWriteInputTokens", &mut parse_error);

	// Converse reports `inputTokens` net of the cache tokens, and `totalTokens` includes them. As for the
	// Anthropic adapter, `prompt_tokens` is the whole prompt: input + cache read + cache write.
	let prompt_tokens = sum_usage_tokens(
		"prompt_tokens",
		&[input_tokens, cache_read.unwrap_or(0), cache_write.unwrap_or(0)],
		&mut parse_error,
	);

	let prompt_tokens_details = if cache_read.is_some() || cache_write.is_some() {
		Some(crate::chat::PromptTokensDetails {
			cache_creation_tokens: cache_write,
			cache_creation_details: None,
			cached_tokens: cache_read,
			audio_tokens: None,
		})
	} else {
		None
	};

	Usage {
		prompt_tokens: Some(prompt_tokens),
		prompt_tokens_details,
		completion_tokens: Some(output_tokens),
		completion_tokens_details: None,
		total_tokens: Some(total_tokens),

		error: usage_error(raw_usage, parse_error),
	}
}

fn resolve_max_tokens(
	options_set: &ChatOptionsSet,
	publisher: BedrockPublisher,
	model_name: &str,
	is_nova_high_effort: bool,
) -> Option<u32> {
	let max_tokens = options_set.max_tokens().filter(|_max_tokens| !is_nova_high_effort);
	max_tokens.or_else(|| match publisher {
		BedrockPublisher::Anthropic => {
			let capabilities = AnthropicModel::parse(anthropic_model_name(model_name)).capabilities();
			Some(AnthropicAdapter::resolve_max_tokens_for_capabilities(
				&capabilities,
				options_set,
			))
		}
		_ => None,
	})
}

fn publisher_additional_fields(
	publisher: BedrockPublisher,
	model_name: &str,
	effort: &ReasoningEffort,
	include_reasoning: bool,
) -> Result<Option<Value>> {
	let fields = match publisher {
		// Same fields as the Anthropic API, `Zero`'s per-model thinking opt-out included.
		BedrockPublisher::Anthropic => {
			anthropic_reasoning_fields(anthropic_model_name(model_name), effort, include_reasoning)?
		}
		BedrockPublisher::AmazonNova => {
			// Nova 2 takes `reasoningConfig { type, maxReasoningEffort }` (required when enabled).
			// Reasoning is off by default, so `Zero` sends nothing; Nova 1 and Titan (also `amazon.*`)
			// don't accept the field.
			nova_reasoning_effort(effort).map(|level| {
				json!({
					"inferenceConfig": { "reasoningConfig": { "type": "enabled", "maxReasoningEffort": level } }
				})
			})
		}
		BedrockPublisher::OpenAI => {
			// Passed through to the OpenAI Responses API, which takes `reasoning.effort`.
			// `reasoning.summary` is rejected on Bedrock, so reasoning only comes back encrypted.
			let effort = match effort {
				ReasoningEffort::Zero => Some("none"),
				other => other.as_keyword(),
			};
			effort.map(|effort| json!({ "reasoning": { "effort": effort } }))
		}
		BedrockPublisher::Other => None,
	};
	Ok(fields)
}

fn anthropic_reasoning_fields(
	model_name: &str,
	effort: &ReasoningEffort,
	include_reasoning: bool,
) -> Result<Option<Value>> {
	let capabilities = AnthropicModel::parse(model_name).capabilities();
	let mut fields = json!({});
	let mut output_config: Map<String, Value> = Map::new();
	insert_anthropic_reasoning(
		&mut fields,
		&mut output_config,
		&capabilities,
		effort,
		include_reasoning,
	)?;
	if !output_config.is_empty() {
		fields.x_insert("output_config", Value::Object(output_config))?;
	}

	Ok(fields.as_object().is_some_and(|fields| !fields.is_empty()).then_some(fields))
}

fn anthropic_model_name(model_id: &str) -> &str {
	model_id.split_once("anthropic.").map_or(model_id, |(_, name)| name)
}

/// Nova's `maxReasoningEffort` for a genai effort, or `None` for reasoning off.
fn nova_reasoning_effort(effort: &ReasoningEffort) -> Option<&'static str> {
	match effort {
		ReasoningEffort::Zero => None,
		ReasoningEffort::Minimal | ReasoningEffort::Low => Some("low"),
		ReasoningEffort::Medium => Some("medium"),
		ReasoningEffort::High | ReasoningEffort::XHigh | ReasoningEffort::Max => Some("high"),
		ReasoningEffort::Budget(n) if *n <= 1024 => Some("low"),
		ReasoningEffort::Budget(n) if *n <= 8000 => Some("medium"),
		ReasoningEffort::Budget(_) => Some("high"),
	}
}

fn nova_high_effort(publisher: BedrockPublisher, effort: Option<&ReasoningEffort>) -> bool {
	matches!(publisher, BedrockPublisher::AmazonNova) && effort.and_then(nova_reasoning_effort) == Some("high")
}

struct ConverseRequestParts {
	system: Option<Value>,
	messages: Vec<Value>,
	tools: Option<Vec<Value>>,
}

/// Translate a genai `ChatRequest` into Converse's `{system, messages, toolConfig}` shape.
fn into_converse_request_parts(chat_req: ChatRequest, publisher: BedrockPublisher) -> Result<ConverseRequestParts> {
	let mut messages: Vec<Value> = Vec::new();
	let mut systems: Vec<String> = Vec::new();
	// Shared across messages, since contiguous user messages get merged into one.
	let mut document_names: Vec<String> = Vec::new();

	if let Some(system) = chat_req.system {
		systems.push(system);
	}

	for msg in chat_req.messages {
		match msg.role {
			ChatRole::System => {
				if let Some(text) = msg.content.joined_texts() {
					systems.push(text);
				}
			}
			ChatRole::User => {
				let blocks = user_content_to_converse_blocks(msg.content, &mut document_names);
				push_converse_message(&mut messages, "user", blocks);
			}
			ChatRole::Assistant => {
				let blocks = assistant_content_to_converse_blocks(msg.content, publisher);
				push_converse_message(&mut messages, "assistant", blocks);
			}
			ChatRole::Tool => {
				// Tool responses become a user message whose content is tool_result blocks.
				let blocks = tool_content_to_converse_blocks(msg.content);
				push_converse_message(&mut messages, "user", blocks);
			}
		}
	}

	let system = if systems.is_empty() {
		None
	} else {
		// Converse expects system as an array of {text} blocks.
		let parts: Vec<Value> = systems.into_iter().map(|s| json!({ "text": s })).collect();
		Some(Value::Array(parts))
	};

	let tools: Option<Vec<Value>> = chat_req
		.tools
		.map(|tools| tools.into_iter().map(tool_to_converse_tool).collect::<Result<Vec<Value>>>())
		.transpose()?;

	Ok(ConverseRequestParts {
		system,
		messages,
		tools,
	})
}

/// Push `blocks` as a `role` message, merging into the last message when it has the same role.
/// Converse requires alternating roles, so e.g. parallel tool results must share one user message.
fn push_converse_message(messages: &mut Vec<Value>, role: &str, blocks: Vec<Value>) {
	if blocks.is_empty() {
		return;
	}
	if let Some(last) = messages.last_mut()
		&& last["role"] == role
		&& let Some(content) = last.get_mut("content").and_then(Value::as_array_mut)
	{
		content.extend(blocks);
		return;
	}
	messages.push(json!({ "role": role, "content": blocks }));
}

fn user_content_to_converse_blocks(content: MessageContent, document_names: &mut Vec<String>) -> Vec<Value> {
	let mut blocks = Vec::new();
	for part in content {
		match part {
			ContentPart::Text(text) => blocks.push(json!({ "text": text })),
			ContentPart::Binary(binary) => {
				if let Some(block) = binary_to_converse_block(binary, document_names) {
					blocks.push(block);
				}
			}
			ContentPart::ToolResponse(tool_response) => {
				blocks.push(json!({
					"toolResult": {
						"toolUseId": tool_response.call_id,
						"content": [{ "text": tool_response.content }],
					}
				}));
			}
			// Not valid in user role for Converse — skip.
			ContentPart::ToolCall(_) => {}
			ContentPart::ThoughtSignature(_) => {}
			ContentPart::ReasoningContent(_) => {}
			ContentPart::Custom(_) => {}
			ContentPart::Commentary(_) => {}
		}
	}
	blocks
}

/// Assistant turns replay their reasoning blocks ahead of `toolUse`, so the model continues from
/// its own reasoning after a tool result. Parts arrive as `StreamEnd::captured_content` /
/// `parse_converse_response` lay them out: a `ThoughtSignature` immediately followed by its
/// `ReasoningContent` is a signed `reasoningText` block, and a lone `ThoughtSignature` is a
/// `redactedContent` blob. Unsigned reasoning text can't be replayed and is dropped. When the
/// content carries no signatures, the ones mirrored onto the first tool call are used, but only
/// for OpenAI: the mirror keeps neither the block kind nor the reasoning text, so it can only be
/// replayed as `redactedContent`, which is what OpenAI's encrypted reasoning is. Other publishers'
/// signatures (e.g. Claude's `reasoningText` signature, or another provider's) would be rejected.
fn assistant_content_to_converse_blocks(content: MessageContent, publisher: BedrockPublisher) -> Vec<Value> {
	let mut reasoning_blocks: Vec<Value> = Vec::new();
	let mut other_parts: Vec<ContentPart> = Vec::new();
	let mut parts = content.into_iter().peekable();
	while let Some(part) = parts.next() {
		match part {
			ContentPart::ThoughtSignature(signature) => {
				if let Some(ContentPart::ReasoningContent(_)) = parts.peek()
					&& let Some(ContentPart::ReasoningContent(text)) = parts.next()
				{
					reasoning_blocks.push(json!({
						"reasoningContent": { "reasoningText": { "text": text, "signature": signature } }
					}));
				} else {
					reasoning_blocks.push(json!({ "reasoningContent": { "redactedContent": signature } }));
				}
			}
			ContentPart::ReasoningContent(_) => {}
			other => other_parts.push(other),
		}
	}

	if reasoning_blocks.is_empty()
		&& matches!(publisher, BedrockPublisher::OpenAI)
		&& let Some(mirrored) = other_parts.iter().find_map(|part| match part {
			ContentPart::ToolCall(tool_call) => tool_call.thought_signatures.clone(),
			_ => None,
		}) {
		reasoning_blocks.extend(
			mirrored
				.into_iter()
				.map(|blob| json!({ "reasoningContent": { "redactedContent": blob } })),
		);
	}

	let mut blocks = reasoning_blocks;
	for part in other_parts {
		match part {
			ContentPart::Text(text) => blocks.push(json!({ "text": text })),
			ContentPart::ToolCall(tool_call) => {
				let input = if tool_call.fn_arguments.is_null() {
					Value::Object(Map::new())
				} else {
					tool_call.fn_arguments
				};
				blocks.push(json!({
					"toolUse": {
						"toolUseId": tool_call.call_id,
						"name": tool_call.fn_name,
						"input": input,
					}
				}));
			}
			// Unsupported in assistant role for Converse.
			ContentPart::Binary(_) => {}
			ContentPart::ToolResponse(_) => {}
			ContentPart::Custom(_) => {}
			ContentPart::Commentary(_) => {}
			// Consumed above.
			ContentPart::ThoughtSignature(_) | ContentPart::ReasoningContent(_) => {}
		}
	}
	blocks
}

fn tool_content_to_converse_blocks(content: MessageContent) -> Vec<Value> {
	let mut blocks = Vec::new();
	for part in content {
		if let ContentPart::ToolResponse(tool_response) = part {
			blocks.push(json!({
				"toolResult": {
					"toolUseId": tool_response.call_id,
					"content": [{ "text": tool_response.content }],
				}
			}));
		}
	}
	blocks
}

fn binary_to_converse_block(binary: Binary, document_names: &mut Vec<String>) -> Option<Value> {
	let is_image = binary.is_image();
	let Binary {
		content_type,
		source,
		name,
	} = binary;

	// Converse format: image blocks use { image: { format, source: { bytes } } }
	// and document blocks use { document: { format, name, source: { bytes } } }.
	// URL-based sources aren't supported here yet.
	let data = match source {
		BinarySource::Base64(data) => data,
		BinarySource::Url(_) => {
			warn!("Bedrock Converse: URL-based binary sources are not yet supported, skipping");
			return None;
		}
	};

	let format = converse_format_from_content_type(&content_type, is_image)?;

	if is_image {
		Some(json!({
			"image": {
				"format": format,
				"source": { "bytes": data },
			}
		}))
	} else {
		let name = unique_document_name(name.as_deref(), document_names);
		Some(json!({
			"document": {
				"format": format,
				"name": name,
				"source": { "bytes": data },
			}
		}))
	}
}

/// Converse document names must be unique within a message and may only contain alphanumerics,
/// single spaces, hyphens, parentheses and square brackets. Derive one from the file name.
fn unique_document_name(file_name: Option<&str>, used: &mut Vec<String>) -> String {
	let stem = file_name
		.map(|name| name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name))
		.unwrap_or_default();
	let sanitized: String = stem
		.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '(' | ')' | '[' | ']') {
				c
			} else {
				'-'
			}
		})
		.collect();
	let base = sanitized.split_whitespace().collect::<Vec<_>>().join(" ");
	let base = if base.is_empty() { "document".to_string() } else { base };

	let mut name = base.clone();
	let mut n = 2;
	while used.contains(&name) {
		name = format!("{base}-{n}");
		n += 1;
	}
	used.push(name.clone());
	name
}

fn converse_format_from_content_type(content_type: &str, is_image: bool) -> Option<&'static str> {
	if is_image {
		match content_type {
			"image/jpeg" | "image/jpg" => Some("jpeg"),
			"image/png" => Some("png"),
			"image/gif" => Some("gif"),
			"image/webp" => Some("webp"),
			_ => {
				warn!("Bedrock Converse: unsupported image content-type: {content_type}");
				None
			}
		}
	} else {
		match content_type {
			"application/pdf" => Some("pdf"),
			"text/csv" => Some("csv"),
			"application/msword" => Some("doc"),
			"application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Some("docx"),
			"application/vnd.ms-excel" => Some("xls"),
			"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Some("xlsx"),
			"text/html" => Some("html"),
			"text/plain" => Some("txt"),
			"text/markdown" => Some("md"),
			_ => {
				warn!("Bedrock Converse: unsupported document content-type: {content_type}");
				None
			}
		}
	}
}

fn tool_to_converse_tool(tool: Tool) -> Result<Value> {
	let Tool {
		name,
		description,
		schema,
		..
	} = tool;

	let name = match name {
		ToolName::Custom(name) => name,
		ToolName::WebSearch => {
			return Err(Error::AdapterNotSupported {
				adapter_kind: crate::adapter::AdapterKind::BedrockApi,
				feature: "web_search builtin tool".to_string(),
			});
		}
	};

	let mut tool_spec = json!({
		"name": name,
		"inputSchema": { "json": schema },
	});
	if let Some(description) = description {
		tool_spec.x_insert("description", description)?;
	}

	Ok(json!({ "toolSpec": tool_spec }))
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

	use super::*;
	use crate::adapter::AdapterKind;
	use crate::chat::{ChatMessage, ChatOptions, ToolResponse};

	#[test]
	fn parse_usage_counts_cache_tokens_in_prompt_tokens() -> Result<()> {
		// -- Setup & Fixtures
		// Converse reports `inputTokens` net of the cache tokens; `totalTokens` includes them.
		let usage_value = serde_json::json!({
			"inputTokens": 10,
			"outputTokens": 5,
			"totalTokens": 25,
			"cacheReadInputTokens": 7,
			"cacheWriteInputTokens": 3
		});

		// -- Exec
		let usage = parse_usage(usage_value);

		// -- Check
		assert_eq!(usage.prompt_tokens, Some(20));
		assert_eq!(usage.completion_tokens, Some(5));
		assert_eq!(usage.total_tokens, Some(25));
		let details = usage.prompt_tokens_details.as_ref().ok_or("Should have cache details")?;
		assert_eq!(details.cached_tokens, Some(7));
		assert_eq!(details.cache_creation_tokens, Some(3));

		Ok(())
	}

	#[test]
	fn parse_usage_without_cache_keeps_input_tokens() {
		let usage = parse_usage(serde_json::json!({"inputTokens": 10, "outputTokens": 5, "totalTokens": 15}));

		assert_eq!(usage.prompt_tokens, Some(10));
		assert_eq!(usage.total_tokens, Some(15));
		assert!(usage.prompt_tokens_details.is_none());
	}

	#[test]
	fn parse_usage_malformed_count_is_reported_not_fatal() {
		let usage = parse_usage(serde_json::json!({"inputTokens": 10, "outputTokens": "oops", "totalTokens": 15}));
		assert_eq!(usage.prompt_tokens, Some(10));
		assert_eq!(usage.total_tokens, Some(15));
		let error = usage.error.as_ref().expect("usage error expected");
		assert_eq!(
			error.error,
			crate::chat::UsageParseError::InvalidTokenCount {
				field: "outputTokens".to_string()
			}
		);
	}

	fn payload_for(model: &str, chat_req: ChatRequest, options: &ChatOptions) -> Result<Value> {
		let model_iden = ModelIden::new(AdapterKind::BedrockApi, model);
		let options_set = ChatOptionsSet::default().with_chat_options(Some(options));
		Ok(build_converse_payload(&model_iden, chat_req, options_set)?)
	}

	fn tool_call() -> ToolCall {
		ToolCall {
			call_id: "call_1".to_string(),
			fn_name: "weather".to_string(),
			fn_arguments: json!({}),
			thought_signatures: None,
		}
	}

	#[test]
	fn publisher_is_read_with_and_without_a_profile_prefix() {
		for (id, expected) in [
			("anthropic.claude-sonnet-4-5-20250929-v1:0", "Anthropic"),
			("us.anthropic.claude-sonnet-4-5-20250929-v1:0", "Anthropic"),
			("global.anthropic.claude-haiku-4-5-20251001-v1:0", "Anthropic"),
			("amazon.nova-pro-v1:0", "AmazonNova"),
			("apac.amazon.nova-lite-v1:0", "AmazonNova"),
			("global.openai.gpt-5.6-terra", "OpenAI"),
			("openai.gpt-5.4", "OpenAI"),
			("meta.llama3-1-70b-instruct-v1:0", "Other"),
		] {
			assert_eq!(format!("{:?}", BedrockPublisher::from_model_id(id)), expected, "{id}");
		}
	}

	#[test]
	fn bare_anthropic_id_gets_thinking_config() -> Result<()> {
		// -- Setup & Fixtures
		let options = ChatOptions::default().with_reasoning_effort(ReasoningEffort::Low);
		let chat_req = ChatRequest::new(vec![ChatMessage::user("hi")]);

		// -- Exec
		let payload = payload_for("anthropic.claude-sonnet-4-5-20250929-v1:0", chat_req, &options)?;

		// -- Check
		assert_eq!(
			payload["additionalModelRequestFields"]["thinking"]["budget_tokens"],
			1024
		);
		Ok(())
	}

	#[test]
	fn adaptive_anthropic_model_gets_adaptive_thinking_and_effort() -> Result<()> {
		// -- Setup & Fixtures
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);
		let high = ChatOptions::default().with_reasoning_effort(ReasoningEffort::High);
		let zero = ChatOptions::default().with_reasoning_effort(ReasoningEffort::Zero);

		// -- Exec
		let high_payload = payload_for("us.anthropic.claude-opus-5-5", chat_req(), &high)?;
		let zero_payload = payload_for("us.anthropic.claude-opus-5-5", chat_req(), &zero)?;

		// -- Check
		assert_eq!(
			high_payload["additionalModelRequestFields"],
			json!({ "thinking": { "type": "adaptive" }, "output_config": { "effort": "high" } })
		);
		assert_eq!(high_payload["inferenceConfig"], json!({ "maxTokens": 128_000 }));
		// Opus 5.5 can't turn thinking off and rejects `thinking.type: disabled`: lowest effort instead.
		assert_eq!(
			zero_payload["additionalModelRequestFields"],
			json!({ "output_config": { "effort": "low" } })
		);
		Ok(())
	}

	#[test]
	fn test_bedrock_converse_build_converse_payload_anthropic_suffix() -> Result<()> {
		// -- Setup & Fixtures
		let model_id = "us.anthropic.claude-opus-5-5-xhigh";
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);
		let default_options = ChatOptions::default();
		let explicit_options = ChatOptions::default().with_reasoning_effort(ReasoningEffort::Low);

		// -- Exec
		let suffix = payload_for(model_id, chat_req(), &default_options)?;
		let explicit = payload_for(model_id, chat_req(), &explicit_options)?;

		// -- Check
		assert_eq!(
			suffix["additionalModelRequestFields"],
			json!({ "thinking": { "type": "adaptive" }, "output_config": { "effort": "xhigh" } })
		);
		assert_eq!(suffix["inferenceConfig"], json!({ "maxTokens": 128_000 }));
		assert_eq!(
			explicit["additionalModelRequestFields"]["output_config"]["effort"],
			"low"
		);
		Ok(())
	}

	#[test]
	fn test_bedrock_converse_build_converse_payload_nova_suffix() -> Result<()> {
		// -- Setup & Fixtures
		let model_id = "us.amazon.nova-2-lite-v1:0-high";
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);
		let sampling_options = ChatOptions::default().with_temperature(0.5);
		let explicit_options = sampling_options.clone().with_reasoning_effort(ReasoningEffort::Zero);

		// -- Exec
		let suffix = payload_for(model_id, chat_req(), &sampling_options)?;
		let explicit = payload_for(model_id, chat_req(), &explicit_options)?;

		// -- Check
		assert!(suffix.get("inferenceConfig").is_none());
		assert_eq!(
			suffix["additionalModelRequestFields"]["inferenceConfig"]["reasoningConfig"]["maxReasoningEffort"],
			"high"
		);
		assert_eq!(explicit["inferenceConfig"], json!({ "temperature": 0.5 }));
		assert!(explicit.get("additionalModelRequestFields").is_none());
		Ok(())
	}

	#[test]
	fn anthropic_zero_effort_sends_the_model_thinking_opt_out() -> Result<()> {
		// -- Setup & Fixtures
		let zero = ChatOptions::default().with_reasoning_effort(ReasoningEffort::Zero);

		for (model, expected) in [
			(
				"us.anthropic.claude-opus-5",
				Some(json!({ "thinking": { "type": "disabled" } })),
			),
			(
				"us.anthropic.claude-haiku-5-5",
				Some(json!({ "thinking": { "type": "disabled" } })),
			),
			(
				"us.anthropic.claude-sonnet-5-5",
				Some(json!({ "thinking": { "type": "between_tools" } })),
			),
			("us.anthropic.claude-sonnet-4-5-20250929-v1:0", None),
		] {
			// -- Exec
			let payload = payload_for(model, ChatRequest::new(vec![ChatMessage::user("hi")]), &zero)?;

			// -- Check
			assert_eq!(
				payload.get("additionalModelRequestFields"),
				expected.as_ref(),
				"{model}"
			);
		}

		// A `-zero` model-name suffix resolves to the same opt-out.
		let suffix = payload_for(
			"us.anthropic.claude-opus-5-zero",
			ChatRequest::new(vec![ChatMessage::user("hi")]),
			&ChatOptions::default(),
		)?;
		assert_eq!(
			suffix["additionalModelRequestFields"],
			json!({ "thinking": { "type": "disabled" } })
		);
		Ok(())
	}

	#[test]
	fn parallel_tool_responses_share_one_user_message() -> Result<()> {
		// -- Setup & Fixtures
		let call = |id: &str| ToolCall {
			call_id: id.to_string(),
			..tool_call()
		};
		let chat_req = ChatRequest::new(vec![ChatMessage::user("weather in Paris and Lyon?")])
			.append_message(ChatMessage::from(vec![call("call_a"), call("call_b")]))
			.append_message(ToolResponse::new("call_a", "20C"))
			.append_message(ToolResponse::new("call_b", "22C"))
			.append_message(ChatMessage::user("and tomorrow?"));

		// -- Exec
		let payload = payload_for("us.anthropic.claude-opus-5-5", chat_req, &ChatOptions::default())?;

		// -- Check
		let messages = payload["messages"].as_array().ok_or("messages")?;
		assert_eq!(messages.len(), 3);
		assert_eq!(messages[2]["role"], "user");
		assert_eq!(messages[2]["content"][0]["toolResult"]["toolUseId"], "call_a");
		assert_eq!(messages[2]["content"][1]["toolResult"]["toolUseId"], "call_b");
		assert_eq!(messages[2]["content"][2]["text"], "and tomorrow?");
		Ok(())
	}

	#[test]
	fn nova_gets_a_reasoning_effort_level() -> Result<()> {
		// -- Setup & Fixtures
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);
		let medium = ChatOptions::default()
			.with_reasoning_effort(ReasoningEffort::Medium)
			.with_temperature(0.5);
		let zero = ChatOptions::default().with_reasoning_effort(ReasoningEffort::Zero);

		// -- Exec
		let medium = payload_for("us.amazon.nova-2-lite-v1:0", chat_req(), &medium)?;
		let zero = payload_for("us.amazon.nova-2-lite-v1:0", chat_req(), &zero)?;

		// -- Check
		assert_eq!(
			medium["additionalModelRequestFields"],
			json!({ "inferenceConfig": { "reasoningConfig": { "type": "enabled", "maxReasoningEffort": "medium" } } })
		);
		assert_eq!(medium["inferenceConfig"], json!({ "temperature": 0.5 }));
		assert!(zero.get("inferenceConfig").is_none());
		assert!(zero.get("additionalModelRequestFields").is_none());
		Ok(())
	}

	#[test]
	fn nova_high_effort_drops_sampling_settings() -> Result<()> {
		// -- Setup & Fixtures
		let options = ChatOptions::default()
			.with_reasoning_effort(ReasoningEffort::High)
			.with_max_tokens(4000)
			.with_temperature(0.5)
			.with_top_p(0.9);
		let chat_req = ChatRequest::new(vec![ChatMessage::user("hi")]);

		// -- Exec
		let payload = payload_for("amazon.nova-2-lite-v1:0", chat_req, &options)?;

		// -- Check
		assert!(payload.get("inferenceConfig").is_none());
		assert_eq!(
			payload["additionalModelRequestFields"]["inferenceConfig"]["reasoningConfig"]["maxReasoningEffort"],
			"high"
		);
		Ok(())
	}

	#[test]
	fn test_bedrock_converse_build_converse_payload_max_tokens_option_precedence() -> Result<()> {
		// -- Setup & Fixtures
		let model_iden = ModelIden::new(AdapterKind::BedrockApi, "us.amazon.nova-2-lite-v1:0-medium");
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);
		let client = ChatOptions::default().with_max_tokens(6000);
		let per_call = ChatOptions::default().with_max_tokens(7000);
		let options_set = ChatOptionsSet::default().with_client_options(Some(&client));

		// -- Exec
		let default = build_converse_payload(&model_iden, chat_req(), options_set.clone())?;
		let override_payload =
			build_converse_payload(&model_iden, chat_req(), options_set.with_chat_options(Some(&per_call)))?;

		// -- Check
		assert_eq!(default["inferenceConfig"], json!({ "maxTokens": 6000 }));
		assert_eq!(override_payload["inferenceConfig"], json!({ "maxTokens": 7000 }));
		Ok(())
	}

	#[test]
	fn test_bedrock_converse_build_converse_payload_stop_sequences_without_max_tokens() -> Result<()> {
		// -- Setup & Fixtures
		let options = ChatOptions::default().with_stop_sequence("END");
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);

		// -- Exec & Check
		for model_id in [
			"us.amazon.nova-2-lite-v1:0-high",
			"global.openai.gpt-5.6-terra",
			"meta.llama3-1-70b-instruct-v1:0",
		] {
			let payload = payload_for(model_id, chat_req(), &options)?;
			assert_eq!(
				payload["inferenceConfig"],
				json!({ "stopSequences": ["END"] }),
				"{model_id}"
			);
		}
		Ok(())
	}

	#[test]
	fn anthropic_sampling_params_follow_model_capabilities() -> Result<()> {
		// -- Setup & Fixtures
		let options = ChatOptions::default()
			.with_max_tokens(4000)
			.with_temperature(0.5)
			.with_top_p(0.9);
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi")]);

		// -- Exec
		let opus_4_7 = payload_for("global.anthropic.claude-opus-4-7", chat_req(), &options)?;
		let sonnet_4_5 = payload_for("global.anthropic.claude-sonnet-4-5-20250929-v1:0", chat_req(), &options)?;

		// -- Check
		assert_eq!(opus_4_7["inferenceConfig"], json!({ "maxTokens": 4000 }));
		assert_eq!(
			sonnet_4_5["inferenceConfig"],
			json!({ "maxTokens": 4000, "temperature": 0.5, "topP": 0.9 })
		);
		Ok(())
	}

	#[test]
	fn openai_gets_reasoning_effort() -> Result<()> {
		// -- Setup & Fixtures
		let options = ChatOptions::default().with_reasoning_effort(ReasoningEffort::Medium);
		let chat_req = ChatRequest::new(vec![ChatMessage::user("hi")]);

		// -- Exec
		let payload = payload_for("global.openai.gpt-5.6-terra", chat_req, &options)?;

		// -- Check
		assert_eq!(
			payload["additionalModelRequestFields"],
			json!({ "reasoning": { "effort": "medium" } })
		);
		Ok(())
	}

	#[test]
	fn assistant_turn_replays_signed_and_redacted_reasoning_before_tool_use() -> Result<()> {
		// -- Setup & Fixtures
		let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![
			ContentPart::ThoughtSignature("sig-1".to_string()),
			ContentPart::ReasoningContent("thinking".to_string()),
			ContentPart::ThoughtSignature("blob".to_string()),
			ContentPart::from_text("Checking."),
			ContentPart::ToolCall(tool_call()),
		]));
		let chat_req = ChatRequest::new(vec![ChatMessage::user("hi"), assistant]);

		// -- Exec
		let payload = payload_for("us.anthropic.claude-haiku-4-5", chat_req, &ChatOptions::default())?;

		// -- Check
		assert_eq!(
			payload["messages"][1]["content"],
			json!([
				{ "reasoningContent": { "reasoningText": { "text": "thinking", "signature": "sig-1" } } },
				{ "reasoningContent": { "redactedContent": "blob" } },
				{ "text": "Checking." },
				{ "toolUse": { "toolUseId": "call_1", "name": "weather", "input": {} } },
			])
		);
		Ok(())
	}

	#[test]
	fn assistant_turn_falls_back_to_tool_call_signatures() -> Result<()> {
		// -- Setup & Fixtures
		let mut call = tool_call();
		call.thought_signatures = Some(vec!["blob".to_string()]);
		let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![ContentPart::ToolCall(call)]));
		let chat_req = ChatRequest::new(vec![ChatMessage::user("hi"), assistant]);

		// -- Exec
		let payload = payload_for("global.openai.gpt-5.6-terra", chat_req, &ChatOptions::default())?;

		// -- Check
		assert_eq!(
			payload["messages"][1]["content"][0],
			json!({ "reasoningContent": { "redactedContent": "blob" } })
		);
		Ok(())
	}

	#[test]
	fn assistant_turn_skips_tool_call_signatures_for_non_openai() -> Result<()> {
		// -- Setup & Fixtures
		let mut call = tool_call();
		call.thought_signatures = Some(vec!["sig-1".to_string()]);
		let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![ContentPart::ToolCall(call)]));
		let chat_req = || ChatRequest::new(vec![ChatMessage::user("hi"), assistant.clone()]);

		for model in ["us.anthropic.claude-haiku-4-5", "us.amazon.nova-2-lite-v1:0"] {
			// -- Exec
			let payload = payload_for(model, chat_req(), &ChatOptions::default())?;

			// -- Check
			assert_eq!(
				payload["messages"][1]["content"],
				json!([{ "toolUse": { "toolUseId": "call_1", "name": "weather", "input": {} } }]),
				"{model}"
			);
		}
		Ok(())
	}

	#[test]
	fn documents_get_unique_valid_names() -> Result<()> {
		// -- Setup & Fixtures
		let user = ChatMessage::user(MessageContent::from_parts(vec![
			ContentPart::from_binary_base64("application/pdf", "AAAA", Some("report.v2.pdf".to_string())),
			ContentPart::from_binary_base64("application/pdf", "BBBB", Some("report.v2.pdf".to_string())),
			ContentPart::from_binary_base64("text/plain", "CCCC", None),
		]));
		let chat_req = ChatRequest::new(vec![user]);

		// -- Exec
		let payload = payload_for("amazon.nova-lite-v1:0", chat_req, &ChatOptions::default())?;

		// -- Check
		let names: Vec<&str> = payload["messages"][0]["content"]
			.as_array()
			.ok_or("content should be an array")?
			.iter()
			.filter_map(|block| block["document"]["name"].as_str())
			.collect();
		assert_eq!(names, ["report-v2", "report-v2-2", "document"]);
		Ok(())
	}

	#[test]
	fn merged_user_messages_keep_document_names_unique() -> Result<()> {
		// -- Setup & Fixtures
		let user = || {
			ChatMessage::user(MessageContent::from_parts(vec![ContentPart::from_binary_base64(
				"application/pdf",
				"AAAA",
				Some("report.pdf".to_string()),
			)]))
		};
		let chat_req = ChatRequest::new(vec![user(), user()]);

		// -- Exec
		let payload = payload_for("amazon.nova-lite-v1:0", chat_req, &ChatOptions::default())?;

		// -- Check
		let messages = payload["messages"].as_array().ok_or("messages")?;
		assert_eq!(messages.len(), 1);
		let names: Vec<&str> = messages[0]["content"]
			.as_array()
			.ok_or("content should be an array")?
			.iter()
			.filter_map(|block| block["document"]["name"].as_str())
			.collect();
		assert_eq!(names, ["report", "report-2"]);
		Ok(())
	}

	#[test]
	fn full_bedrock_anthropic_id_parses_as_anthropic_model() -> Result<()> {
		// -- Setup & Fixtures
		let model_id = "us.anthropic.claude-sonnet-4-5-20250929-v1:0";

		// -- Exec
		let model = AnthropicModel::parse(anthropic_model_name(model_id));

		// -- Check
		assert_eq!(model.normalized_name, "claude-sonnet-4-5-20250929-v1:0");
		assert_eq!(model.version(), Some((4, 5)));
		assert_eq!(model.date_label, Some("20250929"));
		let payload = payload_for(
			model_id,
			ChatRequest::new(vec![ChatMessage::user("hi")]),
			&ChatOptions::default(),
		)?;
		assert_eq!(payload["inferenceConfig"], json!({ "maxTokens": 64_000 }));
		Ok(())
	}

	#[test]
	fn tool_choice_is_sent_in_tool_config() -> Result<()> {
		// -- Setup & Fixtures
		let model_id = "us.anthropic.claude-sonnet-4-5-20250929-v1:0";
		let chat_req = || {
			ChatRequest::new(vec![ChatMessage::user("weather in Paris?")])
				.with_tools(vec![Tool::new("get_weather").with_description("Get the weather")])
		};
		let cases = [
			(ToolChoice::Auto, Some(json!({ "auto": {} }))),
			(ToolChoice::Required, Some(json!({ "any": {} }))),
			(
				ToolChoice::tool("get_weather"),
				Some(json!({ "tool": { "name": "get_weather" } })),
			),
			// Converse has no "none" member, so nothing is sent.
			(ToolChoice::None, None),
		];

		for (tool_choice, expected) in cases {
			// -- Exec
			let options = ChatOptions::default().with_tool_choice(tool_choice.clone());
			let payload = payload_for(model_id, chat_req(), &options)?;

			// -- Check
			assert_eq!(
				payload["toolConfig"].get("toolChoice"),
				expected.as_ref(),
				"tool_choice: {tool_choice:?}"
			);
			assert_eq!(payload["toolConfig"]["tools"][0]["toolSpec"]["name"], "get_weather");
		}

		// Without tools there is no toolConfig to carry the choice.
		let options = ChatOptions::default().with_tool_choice(ToolChoice::Required);
		let payload = payload_for(model_id, ChatRequest::new(vec![ChatMessage::user("hi")]), &options)?;
		assert!(payload.get("toolConfig").is_none());

		Ok(())
	}

	#[test]
	fn response_keeps_reasoning_blocks_for_replay() -> Result<()> {
		// -- Setup & Fixtures
		let body = json!({
			"output": { "message": { "role": "assistant", "content": [
				{ "reasoningContent": { "reasoningText": { "text": "thinking", "signature": "sig-1" } } },
				{ "reasoningContent": { "redactedContent": "blob" } },
				{ "toolUse": { "toolUseId": "call_1", "name": "weather", "input": {} } },
			]}},
			"stopReason": "tool_use",
			"usage": { "inputTokens": 1, "outputTokens": 1, "totalTokens": 2 },
		});
		let web_response = WebResponse {
			status: reqwest::StatusCode::OK,
			body,
		};

		// -- Exec
		let res = parse_converse_response(ModelIden::new(AdapterKind::BedrockApi, "m"), web_response)?;

		// -- Check
		assert_eq!(res.reasoning_content.as_deref(), Some("thinking"));
		let parts: Vec<String> = res
			.content
			.parts()
			.iter()
			.map(|part| match part {
				ContentPart::ThoughtSignature(sig) => format!("sig:{sig}"),
				ContentPart::ReasoningContent(text) => format!("text:{text}"),
				ContentPart::ToolCall(call) => format!("call:{:?}", call.thought_signatures),
				_ => "other".to_string(),
			})
			.collect();
		assert_eq!(
			parts,
			["sig:sig-1", "text:thinking", "sig:blob", r#"call:Some(["sig-1", "blob"])"#]
		);
		Ok(())
	}
}

// endregion: --- Tests
