use super::AnthropicAdapter;
use super::ant_model::{AnthropicMaxTokens, AnthropicModel, AnthropicModelCapabilities};
use crate::Result;
use crate::adapter::adapters::anthropic::ant_reasoning::insert_anthropic_reasoning;
use crate::adapter::adapters::support::{
	ensure_usage_object, get_api_key, is_reasoning_detail, sum_usage_tokens, usage_error, usage_tokens,
};
use crate::adapter::{Adapter, AdapterKind, ServiceType, ToWebRequestOptions, WebRequestData};
use crate::chat::{
	Binary, BinarySource, CacheControl, CacheCreationDetails, ChatOptionsSet, ChatRequest, ChatResponse,
	ChatResponseFormat, ChatRole, CompletionTokensDetails, ContentPart, JsonSchemaDialect, MessageContent,
	PromptTokensDetails, ReasoningEffort, StopReason, Tool, ToolCall, ToolChoice, ToolConfig, ToolName, Usage,
	UsageParseError, sanitize_json_schema,
};
use crate::resolver::{AuthData, Endpoint};
use crate::webc::{WebClient, WebResponse};
use crate::{Headers, ModelIden, ServiceTarget};
use serde_json::{Map, Value, json};
use tracing::warn;
use value_ext::JsonValueExt;

const ANTHROPIC_VERSION: &str = "2023-06-01";

// NOTE: For Anthropic, the max_tokens must be specified.
//       To avoid surprises, the default value for genai is the maximum for a given model.
// Current logic:
// - if model contains `3-opus` or `3-haiku` 4x max token limit,
// - otherwise assume 8k model
//
// NOTE: Will need to add the thinking option: https://docs.anthropic.com/en/docs/build-with-claude/extended-thinking
// For max model tokens see: https://docs.anthropic.com/en/docs/about-claude/models/overview
//
// fall back
pub(in crate::adapter::adapters) const MAX_TOKENS_64K: u32 = 64000; // claude-opus-4-5 claude-sonnet... (4 and above), claude-haiku..., claude-3-7-sonnet,
// custom
pub(in crate::adapter::adapters) const MAX_TOKENS_128K: u32 = 128000; // claude-opus-4-8 fable mythos
pub(in crate::adapter::adapters) const MAX_TOKENS_32K: u32 = 32000; // claude-opus-4
pub(in crate::adapter::adapters) const MAX_TOKENS_8K: u32 = 8192; // claude-3-5-sonnet, claude-3-5-haiku
pub(in crate::adapter::adapters) const MAX_TOKENS_4K: u32 = 4096; // claude-3-opus, claude-3-haiku

/// Shared Antropic Methods
impl AnthropicAdapter {
	/// Resolves the max_tokens value for an Anthropic model, using the user-provided
	/// value if set, or a model-appropriate default.
	pub(in crate::adapter::adapters) fn resolve_max_tokens_for_capabilities(
		capabilities: &AnthropicModelCapabilities,
		options_set: &ChatOptionsSet,
	) -> u32 {
		options_set.max_tokens().unwrap_or({
			// most likely models used, so put first. Also a little wider with `claude-sonnet` (since name from version 4)
			match capabilities.max_tokens {
				// TODO: Opus 4.8 should be here as well
				AnthropicMaxTokens::Tokens128K => MAX_TOKENS_128K,
				AnthropicMaxTokens::Tokens64K => MAX_TOKENS_64K,
				AnthropicMaxTokens::Tokens32K => MAX_TOKENS_32K,
				AnthropicMaxTokens::Tokens8K => MAX_TOKENS_8K,
				AnthropicMaxTokens::Tokens4K => MAX_TOKENS_4K,
			}
			// for now, fall back on the 64K by default (might want to be more conservative)
		})
	}

	pub(in crate::adapter::adapters) fn into_usage(usage_value: Value) -> Usage {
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

		// IMPORTANT: For Anthropic, the `input_tokens` does not include `cache_creation_input_tokens` or `cache_read_input_tokens`.
		// Therefore, it must be normalized in the OpenAI style, where it includes both cached and written tokens (for symmetry).
		let input_tokens = usage_tokens(&usage_value, "input_tokens", &mut parse_error).unwrap_or(0);
		let cache_creation_input_tokens =
			usage_tokens(&usage_value, "cache_creation_input_tokens", &mut parse_error).unwrap_or(0);
		let cache_read_input_tokens =
			usage_tokens(&usage_value, "cache_read_input_tokens", &mut parse_error).unwrap_or(0);
		let completion_tokens = usage_tokens(&usage_value, "output_tokens", &mut parse_error).unwrap_or(0);
		// Anthropic reports the thinking share of `output_tokens` as
		// `output_tokens_details.thinking_tokens` (adaptive thinking). It maps to
		// `completion_tokens_details.reasoning_tokens`, the field the OpenAI and Gemini
		// adapters fill, so the split reads the same across adapters. `output_tokens`
		// already includes it, so `completion_tokens` needs no normalization.
		let thinking_tokens = usage_value
			.get("output_tokens_details")
			.filter(|details| details.is_object())
			.and_then(|details| usage_tokens(details, "thinking_tokens", &mut parse_error))
			.filter(|&tokens| tokens > 0);

		// Parse cache_creation breakdown if present (TTL-specific breakdown)
		let cache_creation_details = usage_value
			.get("cache_creation")
			.and_then(|cache_creation| parse_cache_creation_details(cache_creation, &mut parse_error));

		// compute the prompt_tokens
		let prompt_tokens = sum_usage_tokens(
			"prompt_tokens",
			&[input_tokens, cache_creation_input_tokens, cache_read_input_tokens],
			&mut parse_error,
		);

		// Compute total_tokens
		let total_tokens = sum_usage_tokens("total_tokens", &[prompt_tokens, completion_tokens], &mut parse_error);

		// For now the logic is to have a Some of PromptTokensDetails if at least one of those value is not 0
		// TODO: Needs to be normalized across adapters.
		let prompt_tokens_details =
			if cache_creation_input_tokens > 0 || cache_read_input_tokens > 0 || cache_creation_details.is_some() {
				Some(PromptTokensDetails {
					cache_creation_tokens: Some(cache_creation_input_tokens),
					cache_creation_details,
					cached_tokens: Some(cache_read_input_tokens),
					audio_tokens: None,
				})
			} else {
				None
			};

		Usage {
			prompt_tokens: Some(prompt_tokens),
			prompt_tokens_details,

			completion_tokens: Some(completion_tokens),
			completion_tokens_details: thinking_tokens.map(|reasoning_tokens| CompletionTokensDetails {
				accepted_prediction_tokens: None,
				rejected_prediction_tokens: None,
				reasoning_tokens: Some(reasoning_tokens),
				audio_tokens: None,
			}),

			total_tokens: Some(total_tokens),

			error: usage_error(raw_usage, parse_error),
		}
	}

	/// Takes the GenAI ChatMessages and constructs the System string and JSON Messages for Anthropic.
	/// - Will push the `ChatRequest.system` and system message to `AnthropicRequestParts.system`
	pub(in crate::adapter::adapters) fn into_anthropic_request_parts(
		mut chat_req: ChatRequest,
		request_cache_control: Option<CacheControl>,
	) -> Result<AnthropicRequestParts> {
		let mut messages: Vec<Value> = Vec::new();
		// (content, cache_control)
		let mut systems: Vec<(String, Option<CacheControl>)> = Vec::new();

		// Track TTL ordering for validation (1h must come before 5m)
		let mut seen_5m_cache = false;

		// NOTE: For now, this means the first System cannot have a cache control
		//       so that we do not change too much.
		if let Some(system) = chat_req.system {
			systems.push((system, None));
		}

		// Track explicit message-level breakpoints so request-level cache_control can defer to them.
		let mut has_msg_cache = false;

		// -- Process the messages
		for msg in chat_req.messages {
			let cache_control = msg.options.and_then(|o| o.cache_control);
			// Any explicit message cache_control (incl. System-role, part of the static prefix)
			// counts as a breakpoint; request-level placement (below) defers to it.
			if cache_control.is_some() {
				has_msg_cache = true;
			}

			// Check TTL ordering constraint
			if let Some(ref cc) = cache_control {
				match cc {
					CacheControl::Memory | CacheControl::Ephemeral | CacheControl::Ephemeral5m => {
						seen_5m_cache = true;
					}
					CacheControl::Ephemeral1h | CacheControl::Ephemeral24h => {
						if seen_5m_cache {
							warn!(
								"Anthropic cache TTL ordering violation: a longer-TTL entry (Ephemeral1h/Ephemeral24h) appears after Ephemeral/Ephemeral5m. \
								Longer-TTL cache entries must appear before shorter (5-minute) entries. \
								See: https://docs.anthropic.com/en/docs/build-with-claude/prompt-caching#mixing-different-ttls"
							);
						}
					}
				}
			}

			match msg.role {
				// Collect only text for system; other content parts are ignored by Anthropic here.
				ChatRole::System => {
					if let Some(system_text) = msg.content.joined_texts() {
						systems.push((system_text, cache_control));
					}
				}

				// User message: text, binary (image/document), and tool_result supported.
				ChatRole::User => {
					if msg.content.is_text_only() {
						let text = msg.content.joined_texts().unwrap_or_else(String::new);
						let content = apply_cache_control_to_text(cache_control.as_ref(), text);
						messages.push(json!({"role": "user", "content": content}));
					} else {
						let mut values: Vec<Value> = Vec::new();
						for part in msg.content {
							match part {
								ContentPart::Text(text) => {
									values.push(json!({"type": "text", "text": text}));
								}
								ContentPart::Binary(binary) => {
									let is_image = binary.is_image();
									let Binary {
										content_type, source, ..
									} = binary;

									if is_image {
										match &source {
											BinarySource::Url(_) => {
												// As of this API version, Anthropic doesn't support images by URL directly in messages.
												warn!(
													"Anthropic doesn't support images from URL, need to handle it gracefully"
												);
											}
											BinarySource::Base64(content) => {
												values.push(json!({
													"type": "image",
													"source": {
														"type": "base64",
														"media_type": content_type,
														"data": content,
													}
												}));
											}
										}
									} else {
										match &source {
											BinarySource::Url(url) => {
												values.push(json!({
													"type": "document",
													"source": {
														"type": "url",
														"url": url,
													}
												}));
											}
											BinarySource::Base64(b64) => {
												values.push(json!({
													"type": "document",
													"source": {
														"type": "base64",
														"media_type": content_type,
														"data": b64,
													}
												}));
											}
										}
									}
								}
								// ToolCall is not valid in user content for Anthropic; skip gracefully.
								ContentPart::ToolCall(_tc) => {}
								ContentPart::ToolResponse(tool_response) => {
									values.push(json!({
										"type": "tool_result",
										"content": tool_response.content,
										"tool_use_id": tool_response.call_id,
									}));
								}
								ContentPart::ThoughtSignature(_) => {}
								ContentPart::ReasoningContent(_) => {}
								ContentPart::Commentary(_) => {}
								ContentPart::Custom(custom_part) => values.push(custom_part.data),
							}
						}
						let values = apply_cache_control_to_parts(cache_control.as_ref(), values);
						messages.push(json!({"role": "user", "content": values}));
					}
				}

				// Assistant can mix text and tool_use entries.
				ChatRole::Assistant => {
					let mut values: Vec<Value> = Vec::new();
					let mut has_tool_use = false;
					let mut has_text = false;
					let mut thought_signatures: Vec<String> = Vec::new();
					let mut reasoning_contents: Vec<String> = Vec::new();
					// The thinking blocks in the order they came: `None` for the next signed
					// block, `Some(block)` for one kept as a custom part (`redacted_thinking`,
					// or a block passed through as is).
					let mut thinking_blocks: Vec<Option<Value>> = Vec::new();
					let mut other_parts: Vec<ContentPart> = Vec::new();

					for part in msg.content {
						match part {
							ContentPart::ThoughtSignature(signature) => {
								thought_signatures.push(signature);
								thinking_blocks.push(None);
							}
							ContentPart::ReasoningContent(reasoning) => reasoning_contents.push(reasoning),
							ContentPart::Custom(custom_part) if is_thinking_block(&custom_part.data) => {
								thinking_blocks.push(Some(custom_part.data));
							}
							other => other_parts.push(other),
						}
					}

					// `ToolCall.thought_signatures` is a convenience mirror. Use it only when
					// canonical message content does not already carry signatures.
					if thought_signatures.is_empty()
						&& let Some(mirrored) = other_parts.iter().find_map(|part| match part {
							ContentPart::ToolCall(tool_call) => tool_call.thought_signatures.clone(),
							_ => None,
						}) {
						// The mirror keeps no position, so its blocks lead.
						thinking_blocks = std::iter::repeat_n(None, mirrored.len()).chain(thinking_blocks).collect();
						thought_signatures = mirrored;
					}

					// Anthropic only accepts a thinking block when it carries both its reasoning
					// text and the matching signature, so the two lists must line up one-to-one.
					//
					// They can legitimately fail to line up: a conversation carried over from a
					// provider that returns unsigned reasoning (OpenAI, DeepSeek, ...), or an
					// assistant message built by hand with `.with_reasoning_content(..)`. Pairing
					// by position anyway would sign the wrong text, which Anthropic rejects, so
					// drop the thinking blocks and send the rest of the message instead.
					if reasoning_contents.len() == thought_signatures.len() {
						// Anthropic requires every thinking block before text/tool-use blocks,
						// and gets them back in the order they came.
						let mut signed =
							reasoning_contents
								.into_iter()
								.zip(thought_signatures)
								.map(|(thinking, signature)| {
									json!({
										"type": "thinking",
										"thinking": thinking,
										"signature": signature,
									})
								});
						for block in thinking_blocks {
							values.extend(block.or_else(|| signed.next()));
						}
					} else if !reasoning_contents.is_empty() || !thought_signatures.is_empty() {
						tracing::warn!(
							reasoning_count = reasoning_contents.len(),
							signature_count = thought_signatures.len(),
							"anthropic - assistant message has unpaired reasoning content and thought signatures; \
							 omitting thinking blocks from this message"
						);
						// A block kept as a custom part needs no pairing, so it still goes back.
						values.extend(thinking_blocks.into_iter().flatten());
					}

					for part in other_parts {
						match part {
							ContentPart::Text(text) => {
								has_text = true;
								values.push(json!({"type": "text", "text": text}));
							}
							ContentPart::ToolCall(tool_call) => {
								has_tool_use = true;
								// Anthropic API requires `input` to be an object, never null.
								// Streaming parsers may produce null arguments when deltas are
								// missing or empty; fall back to an empty object in that case.
								let input = if tool_call.fn_arguments.is_null() {
									Value::Object(Map::new())
								} else {
									tool_call.fn_arguments
								};
								// see: https://docs.anthropic.com/en/docs/build-with-claude/tool-use#example-of-successful-tool-result
								values.push(json!({
									"type": "tool_use",
									"id": tool_call.call_id,
									"name": tool_call.fn_name,
									"input": input,
								}));
							}
							// Unsupported for assistant role in Anthropic message content
							ContentPart::Binary(_) => {}
							ContentPart::ToolResponse(_) => {}
							ContentPart::Commentary(_) => {}
							ContentPart::ThoughtSignature(_) | ContentPart::ReasoningContent(_) => {}
							// OpenRouter's reasoning blocks aren't Anthropic content: it refuses
							// their `type` with a 400 when a conversation moves here.
							ContentPart::Custom(custom_part) if is_reasoning_detail(&custom_part) => {}
							ContentPart::Custom(custom_part) => values.push(custom_part.data),
						}
					}

					if !has_tool_use && has_text && cache_control.is_none() && values.len() == 1 {
						// Optimize to simple string when it's only one text part and no cache control.
						let text = values
							.first()
							.and_then(|v| v.get("text"))
							.and_then(|v| v.as_str())
							.unwrap_or_default()
							.to_string();
						let content = apply_cache_control_to_text(None, text);
						messages.push(json!({"role": "assistant", "content": content}));
					} else {
						let values = apply_cache_control_to_parts(cache_control.as_ref(), values);
						messages.push(json!({"role": "assistant", "content": values}));
					}
				}

				// Tool responses are represented as user tool_result items in Anthropic.
				ChatRole::Tool => {
					let mut values: Vec<Value> = Vec::new();
					// Text rides in the same user message, after the tool_result blocks (Anthropic
					// requires tool_result blocks to come first in the content array).
					let mut text_values: Vec<Value> = Vec::new();
					for part in msg.content {
						match part {
							ContentPart::ToolResponse(tool_response) => {
								values.push(json!({
									"type": "tool_result",
									"content": tool_response.content,
									"tool_use_id": tool_response.call_id,
								}));
							}
							ContentPart::Text(text) => text_values.push(json!({"type": "text", "text": text})),
							ContentPart::Custom(custom_part) => values.push(custom_part.data),
							_ => {}
						}
					}
					values.extend(text_values);
					if !values.is_empty() {
						let values = apply_cache_control_to_parts(cache_control.as_ref(), values);
						messages.push(json!({"role": "user", "content": values}));
					}
				}
			}
		}

		// -- Request-level cache control (Approach B): with no explicit breakpoint, auto-mark the
		// static prefix — the last system block (caches tools+system), else the last tool; no-op otherwise.
		if let Some(req_cc) = request_cache_control {
			let has_tool_cache = chat_req
				.tools
				.as_ref()
				.map(|tools| tools.iter().any(|t| t.cache_control.is_some()))
				.unwrap_or(false);

			if !has_msg_cache && !has_tool_cache {
				if let Some(last_system) = systems.last_mut() {
					last_system.1 = Some(req_cc);
				} else if let Some(last_tool) = chat_req.tools.as_mut().and_then(|tools| tools.last_mut()) {
					last_tool.cache_control = Some(req_cc);
				}
			}
		}

		// -- Create the Anthropic system
		// NOTE: Anthropic does not have a "role": "system", just a single optional system property
		let system = if !systems.is_empty() {
			let has_any_cache = systems.iter().any(|(_, cc)| cc.is_some());
			let system: Value = if has_any_cache {
				// Build multi-part system with per-part cache_control
				let parts: Vec<Value> = systems
					.iter()
					.map(|(content, cc)| {
						if let Some(cc) = cc {
							json!({"type": "text", "text": content, "cache_control": cache_control_to_json(cc)})
						} else {
							json!({"type": "text", "text": content})
						}
					})
					.collect();
				json!(parts)
			} else {
				let content_buff = systems.iter().map(|(content, _)| content.as_str()).collect::<Vec<&str>>();
				// we add empty line in between each system
				let content = content_buff.join("\n\n");
				json!(content)
			};
			Some(system)
		} else {
			None
		};

		// -- Process the tools

		let tools: Option<Vec<Value>> = chat_req
			.tools
			.map(|tools| {
				tools
					.into_iter()
					.map(Self::tool_to_anthropic_tool)
					.collect::<Result<Vec<Value>>>()
			})
			.transpose()?;

		Ok(AnthropicRequestParts {
			system,
			messages,
			tools,
		})
	}

	pub(in crate::adapter::adapters) fn build_web_request_data(
		endpoint: Endpoint,
		auth: AuthData,
		model: ModelIden,
		service_type: ServiceType,
		chat_req: ChatRequest,
		options_set: ChatOptionsSet<'_, '_>,
	) -> Result<WebRequestData> {
		Self::to_web_request_data_with_options(
			ServiceTarget { endpoint, auth, model },
			service_type,
			chat_req,
			options_set,
			ToWebRequestOptions::default(),
		)
	}

	pub(in crate::adapter::adapters) fn to_web_request_data_with_options(
		target: ServiceTarget,
		service_type: ServiceType,
		chat_req: ChatRequest,
		options_set: ChatOptionsSet<'_, '_>,
		custom: ToWebRequestOptions,
	) -> Result<WebRequestData> {
		let ServiceTarget { endpoint, auth, model } = target;

		// -- api_key
		let api_key = get_api_key(auth, &model)?;

		// -- url
		let url = Self::get_service_url(&model, service_type, endpoint)?;

		// -- headers
		let headers = Headers::from(vec![
			("x-api-key".to_string(), api_key),
			("anthropic-version".to_string(), ANTHROPIC_VERSION.to_string()),
		]);

		let payload =
			Self::build_anthropic_request_payload_with_options(&model, service_type, chat_req, options_set, custom)?;

		Ok(WebRequestData { url, headers, payload })
	}

	/// The Messages API request body, shared with the Vertex AI Anthropic publisher
	/// (which moves `model` to the URL and adds `anthropic_version`).
	pub(in crate::adapter::adapters) fn build_anthropic_request_payload(
		model: &ModelIden,
		service_type: ServiceType,
		chat_req: ChatRequest,
		options_set: ChatOptionsSet<'_, '_>,
	) -> Result<Value> {
		Self::build_anthropic_request_payload_with_options(
			model,
			service_type,
			chat_req,
			options_set,
			ToWebRequestOptions::default(),
		)
	}

	fn build_anthropic_request_payload_with_options(
		model: &ModelIden,
		service_type: ServiceType,
		chat_req: ChatRequest,
		options_set: ChatOptionsSet<'_, '_>,
		custom: ToWebRequestOptions,
	) -> Result<Value> {
		let response_schema = options_set.response_format().and_then(|format| match format {
			ChatResponseFormat::JsonSpec(spec) => Some(sanitize_json_schema(
				&spec.schema,
				JsonSchemaDialect::AnthropicStructured,
			)),
			ChatResponseFormat::JsonMode => None,
		});

		// -- Parts
		let AnthropicRequestParts {
			system,
			messages,
			tools,
		} = Self::into_anthropic_request_parts(chat_req, options_set.cache_control().cloned())?;

		// -- Extract Model Name and Reasoning
		let (_, raw_model_name) = model.model_name.namespace_and_name();
		let (model_name, computed_reasoning_effort) = resolve_model_name_and_effort(raw_model_name, &options_set);
		let anthropic_model = AnthropicModel::parse(model_name);
		let capabilities = anthropic_model.capabilities();

		// -- Build the basic payload
		let stream = matches!(service_type, ServiceType::ChatStream);
		let mut payload = json!({
			"model": anthropic_model.normalized_name.to_string(),
			"stream": stream
		});

		if let Some(system) = system {
			payload.x_insert("system", system)?;
		}

		// -- Tools (before messages)
		if let Some(tools) = tools {
			payload.x_insert("/tools", tools)?;
		}
		if let Some(tool_choice) = anthropic_tool_choice(options_set.tool_choice()) {
			payload.x_insert("tool_choice", tool_choice)?;
		}

		// -- Messages (after tools)
		payload.x_insert("messages", messages)?;

		// -- Set the reasoning effort
		// Both reasoning effort and structured-output format write into `output_config`.
		// Build a shared map so both contributions end up in the same object.
		let mut output_config: Map<String, Value> = Map::new();

		if let Some(computed_reasoning_effort) = computed_reasoning_effort {
			let include_reasoning = options_set.include_reasoning().unwrap_or_default();
			insert_anthropic_reasoning(
				&mut payload,
				&mut output_config,
				&capabilities,
				&computed_reasoning_effort,
				include_reasoning,
			)?;
		}

		// -- Add supported ChatOptions
		if let Some(schema) = response_schema {
			// https://platform.claude.com/docs/en/build-with-claude/structured-outputs#json-outputs
			output_config.insert(
				"format".to_string(),
				json!({
					"type": "json_schema",
					"schema": schema,
				}),
			);
		}

		// Insert output_config once, merging effort + format into a single object.
		if !output_config.is_empty() {
			payload.x_insert("output_config", Value::Object(output_config))?;
		}

		// Some models only accept default sampling values and answer `temperature` / `top_p` with a 400.
		// (`extra_body` can still set them.)
		if let Some(temperature) = options_set.temperature() {
			if capabilities.supports_sampling_params {
				payload.x_insert("temperature", temperature)?;
			} else {
				tracing::warn!("temperature is not supported by '{model_name}' and was not sent");
			}
		}

		if !options_set.stop_sequences().is_empty() {
			payload.x_insert("stop_sequences", options_set.stop_sequences())?;
		}

		let max_tokens = options_set
			.max_tokens()
			.or(custom.default_max_tokens)
			.unwrap_or_else(|| Self::resolve_max_tokens_for_capabilities(&capabilities, &options_set));
		payload.x_insert("max_tokens", max_tokens)?; // required for Anthropic

		if let Some(top_p) = options_set.top_p() {
			if capabilities.supports_sampling_params {
				payload.x_insert("top_p", top_p)?;
			} else {
				tracing::warn!("top_p is not supported by '{model_name}' and was not sent");
			}
		}

		if let Some(extra_body) = options_set.extra_body() {
			payload.x_merge(extra_body.clone())?;
		}

		Ok(payload)
	}

	pub(in crate::adapter::adapters) fn build_chat_response(
		model_iden: ModelIden,
		web_response: WebResponse,
	) -> Result<ChatResponse> {
		let WebResponse { mut body, .. } = web_response;

		// -- Capture the provider_model_iden
		// TODO: Need to be implemented (if available), for now, just clone model_iden
		let provider_model_name: Option<String> = body.x_remove("model").ok();
		let provider_model_iden = model_iden.from_optional_name(provider_model_name);

		// -- Capture the usage
		let usage = body.x_take::<Value>("usage");

		let usage = usage.map(Self::into_usage).unwrap_or_default();
		let stop_reason = body
			.x_take::<Option<String>>("stop_reason")
			.ok()
			.flatten()
			.map(StopReason::from);

		// -- Capture the content
		let mut content: MessageContent = MessageContent::default();

		// NOTE: Here we are going to concatenate all of the Anthropic text content items into one
		//       genai MessageContent::Text. This is more in line with the OpenAI API style,
		//       but loses the fact that they were originally separate items.
		let json_content_items: Vec<Value> = body.x_take("content")?;

		let mut reasoning_content: Vec<String> = Vec::new();
		let mut thought_signatures: Vec<String> = Vec::new();

		for mut item in json_content_items {
			let typ: String = item.x_take("type")?;
			match typ.as_ref() {
				"text" => {
					let part = ContentPart::from_text(item.x_take::<String>("text")?);
					content.push(part);
				}
				"thinking" => {
					let reasoning: String = item.x_take("thinking")?;
					let signature = item.x_take::<String>("signature").unwrap_or_default();
					reasoning_content.push(reasoning.clone());
					if !signature.is_empty() {
						thought_signatures.push(signature.clone());
						content.push(ContentPart::ThoughtSignature(signature));
						content.push(ContentPart::ReasoningContent(reasoning));
					}
				}
				"tool_use" => {
					let call_id = item.x_take::<String>("id")?;
					let fn_name = item.x_take::<String>("name")?;
					// if not found, will be Value::Null
					let fn_arguments = item.x_take::<Value>("input").unwrap_or_default();
					let tool_call = ToolCall {
						call_id,
						fn_name,
						fn_arguments,
						thought_signatures: None,
					};

					let part = ContentPart::ToolCall(tool_call);
					content.push(part);
				}
				other_typ => {
					// insert it back
					item.x_insert("type", other_typ)?;
					content.push(ContentPart::from_custom(item, Some(model_iden.clone())))
				}
			}
		}

		if !thought_signatures.is_empty()
			&& let Some(tool_call) = content.iter_mut().find_map(|part| match part {
				ContentPart::ToolCall(tool_call) => Some(tool_call),
				_ => None,
			}) {
			tool_call.thought_signatures = Some(thought_signatures.clone());
		}

		let reasoning_content = if !reasoning_content.is_empty() {
			Some(reasoning_content.join("\n"))
		} else {
			None
		};

		Ok(ChatResponse {
			content,
			reasoning_content,
			model_iden,
			provider_model_iden,
			stop_reason,
			usage,
			captured_raw_body: None, // Set by the client exec_chat
			response_headers: None,  // Set by the client exec_chat
			response_id: None,
		})
	}

	pub(in crate::adapter::adapters) async fn list_model_names_for_end_target(
		kind: AdapterKind,
		endpoint: Endpoint,
		auth: AuthData,
		web_client: &WebClient,
	) -> Result<Vec<String>> {
		// -- url
		let base_url = endpoint.base_url();
		let url = format!("{base_url}models");

		// -- auth / headers
		let api_key = auth.single_key_value().ok();
		let headers = api_key
			.map(|api_key| {
				Headers::from(vec![
					("x-api-key".to_string(), api_key),
					("anthropic-version".to_string(), ANTHROPIC_VERSION.to_string()),
				])
			})
			.unwrap_or_default();

		// -- Exec request
		let mut res = web_client
			.do_get(&url, &headers)
			.await
			.map_err(|webc_error| crate::Error::WebAdapterCall {
				adapter_kind: kind,
				webc_error,
			})?;

		// -- Format result
		let mut models: Vec<String> = Vec::new();

		if let Value::Array(models_value) = res.body.x_take("data")? {
			for mut model in models_value {
				let model_name: String = model.x_take("id")?;
				models.push(model_name);
			}
		}

		Ok(models)
	}

	fn tool_to_anthropic_tool(tool: Tool) -> Result<Value> {
		let Tool {
			name,
			description,
			schema,
			config,
			cache_control,
			eager_input_streaming,
			strict,
			..
		} = tool;

		let name = match name {
			ToolName::WebSearch => "web_search".to_string(),
			ToolName::Custom(name) => name,
		};

		let mut tool_value = json!({"name": name});

		// -- Add type for builtin tool
		#[allow(clippy::single_match)] // will have more
		match name.as_str() {
			"web_search" => {
				tool_value.x_insert("type", "web_search_20250305")?;
			}
			_ => (),
		}

		// NOTE: Fo now, if tool_value.type then, assume bultin and set config as propertie
		if tool_value.get("type").is_some() {
			if let Some(config) = config {
				match config {
					ToolConfig::WebSearch(config) => {
						if let Some(max_uses) = config.max_uses {
							let _ = tool_value.x_insert("max_uses", max_uses);
						}
						if let Some(allowed_domains) = config.allowed_domains {
							let _ = tool_value.x_insert("allowed_domains", allowed_domains);
						}
						if let Some(blocked_domains) = config.blocked_domains {
							let _ = tool_value.x_insert("blocked_domains", blocked_domains);
						}
					}
					// if custom, we assume we flatten the config properties since we are in a builtin
					ToolConfig::Custom(config) => {
						// NOTE: For now, ignore if not object
						tool_value.x_merge(config)?;
					}
				}
			}
		} else {
			let schema = if strict == Some(true) {
				schema.map(|schema| sanitize_json_schema(&schema, JsonSchemaDialect::AnthropicStructured))
			} else {
				schema
			};
			tool_value.x_insert("input_schema", schema)?;
			if let Some(strict) = strict {
				tool_value.x_insert("strict", strict)?;
			}
			if let Some(description) = description {
				// TODO: need to handle error
				let _ = tool_value.x_insert("description", description);
			}
			// Anthropic fine-grained tool streaming (GA): opt-in per tool.
			if eager_input_streaming == Some(true) {
				let _ = tool_value.x_insert("eager_input_streaming", true);
			}
		}

		if let Some(cc) = cache_control {
			let _ = tool_value.x_insert("cache_control", cache_control_to_json(&cc));
		}

		Ok(tool_value)
	}
}

/// The model name to send and the reasoning effort, from a model name without its genai namespace.
///
/// With no explicit `reasoning_effort`, a trailing effort keyword (e.g., `-high`) is stripped
/// from the name and becomes the effort. With an explicit effort, the name is kept as is.
/// Hosts that put the model in the URL use the returned name there, so URL and body agree.
pub(in crate::adapter::adapters) fn resolve_model_name_and_effort<'a>(
	model_name: &'a str,
	options_set: &ChatOptionsSet<'_, '_>,
) -> (&'a str, Option<ReasoningEffort>) {
	match options_set.reasoning_effort() {
		// 'zero' is canonical; 'none' is a backward-compat alias.
		None => {
			let (effort, model_name) = ReasoningEffort::from_model_name(model_name);
			(model_name, effort)
		}
		Some(effort) => (model_name, Some(effort.clone())),
	}
}

pub(in crate::adapter) struct AnthropicRequestParts {
	pub system: Option<Value>,
	pub messages: Vec<Value>,
	pub tools: Option<Vec<Value>>,
}

// region:    --- Support

/// Convert CacheControl to Anthropic JSON format.
///
/// See: https://docs.anthropic.com/en/docs/build-with-claude/prompt-caching#1-hour-cache-duration
fn cache_control_to_json(cache_control: &CacheControl) -> Value {
	match cache_control {
		CacheControl::Ephemeral => {
			json!({"type": "ephemeral"})
		}
		CacheControl::Memory => {
			json!({"type": "ephemeral"})
		}
		CacheControl::Ephemeral5m => {
			json!({"type": "ephemeral", "ttl": "5m"})
		}
		CacheControl::Ephemeral1h => {
			json!({"type": "ephemeral", "ttl": "1h"})
		}
		// Anthropic's max ephemeral TTL is 1h, so 24h clamps to 1h (see CacheControl::Ephemeral24h docs).
		CacheControl::Ephemeral24h => {
			json!({"type": "ephemeral", "ttl": "1h"})
		}
	}
}

/// Parse cache_creation breakdown from Anthropic API response.
///
/// The API returns TTL-specific token counts in the `cache_creation` object:
/// ```json
/// "cache_creation": {
///     "ephemeral_5m_input_tokens": 456,
///     "ephemeral_1h_input_tokens": 100
/// }
/// ```
pub(super) fn parse_cache_creation_details(
	cache_creation: &Value,
	parse_error: &mut Option<UsageParseError>,
) -> Option<CacheCreationDetails> {
	let ephemeral_5m_tokens = usage_tokens(cache_creation, "ephemeral_5m_input_tokens", parse_error);
	let ephemeral_1h_tokens = usage_tokens(cache_creation, "ephemeral_1h_input_tokens", parse_error);

	// Only return Some if at least one TTL has tokens
	if ephemeral_5m_tokens.is_some() || ephemeral_1h_tokens.is_some() {
		Some(CacheCreationDetails {
			ephemeral_5m_tokens,
			ephemeral_1h_tokens,
		})
	} else {
		None
	}
}

/// Apply the cache control logic to a text content
fn apply_cache_control_to_text(cache_control: Option<&CacheControl>, content: String) -> Value {
	if let Some(cc) = cache_control {
		let value = json!({"type": "text", "text": content, "cache_control": cache_control_to_json(cc)});
		json!(vec![value])
	}
	// simple return
	else {
		json!(content)
	}
}

/// Apply the cache control logic to a text content
fn apply_cache_control_to_parts(cache_control: Option<&CacheControl>, parts: Vec<Value>) -> Vec<Value> {
	let mut parts = parts;
	if let Some(cc) = cache_control
		&& !parts.is_empty()
		&& let Some(last_value) = parts.last_mut()
	{
		// NOTE: For now, if it fails, then, no cache
		let _ = last_value.x_insert("cache_control", cache_control_to_json(cc));
		// TODO: Should warn
	}
	parts
}

fn anthropic_tool_choice(tool_choice: Option<&ToolChoice>) -> Option<Value> {
	match tool_choice? {
		ToolChoice::Auto => Some(json!({"type": "auto"})),
		ToolChoice::None => Some(json!({"type": "none"})),
		ToolChoice::Required => Some(json!({"type": "any"})),
		ToolChoice::Tool { name } => Some(json!({
			"type": "tool",
			"name": name
		})),
	}
}

/// A thinking block kept as a custom part: `redacted_thinking`, as both the streamed and
/// the non-streamed response keep it, or a `thinking` block passed through as is.
fn is_thinking_block(data: &Value) -> bool {
	matches!(
		data.get("type").and_then(Value::as_str),
		Some("thinking" | "redacted_thinking")
	)
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "adapter_shared_tests.rs"]
mod tests;

// endregion: --- Tests
