//! This is support implementation of the OpenAI Adapter which can also be called by other OpenAI Adapter Variants

use super::OpenAIModel;
use super::cache_policy::{
	OpenAiPromptCachePolicy, OpenAiProtocol, openai_prompt_cache_policy, requires_explicit_cache,
};
use super::schema::{OpenAiResponseFormatPlan, response_format_plan, tool_parameters_schema};
use crate::adapter::adapters::openai::OpenAIAdapter;
use crate::adapter::adapters::support::{
	ensure_usage_object, get_api_key, is_reasoning_detail, sum_usage_tokens, usage_error, usage_tokens,
};
use crate::adapter::{AdapterDispatcher, AdapterKind, ServiceType, ToWebRequestOptions, WebRequestData};
use crate::chat::{
	BinarySource, CacheControl, CacheCreationDetails, ChatOptionsSet, ChatRequest, ChatRole, CompletionTokensDetails,
	ContentPart, PromptTokensDetails, ReasoningEffort, ToolChoice, Usage, UsageParseError,
};
use crate::resolver::{AuthData, Endpoint};
use crate::webc::WebClient;
use crate::{Error, Headers, Result};
use crate::{ModelIden, ServiceTarget};
use serde_json::{Value, json};
use tracing::warn;
use value_ext::JsonValueExt;

/// Zero counts are reported as `None` (OpenAI's convention for non-applicable counters).
fn nonzero(count: Option<i32>) -> Option<i32> {
	count.filter(|count| *count != 0)
}

/// Returns the details object at `usage[key]`, if present and an object.
///
/// A present, non-object value is recorded as a usage parsing problem instead of failing.
fn details_object<'a>(usage: &'a Value, key: &str, parse_error: &mut Option<UsageParseError>) -> Option<&'a Value> {
	let value = usage.get(key)?;
	if value.is_null() {
		return None;
	}
	if value.is_object() {
		return Some(value);
	}
	crate::adapter::adapters::support::record_usage_error(
		parse_error,
		UsageParseError::InvalidUsagePayload {
			message: format!("usage field `{key}` is not an object"),
		},
	);
	None
}

/// Reasoning models answer `temperature`, `top_p` (and, on Chat Completions, `stop`) with an HTTP 400.
///
/// - o-series (`o1`, `o3`, `o4-*`) and the original `gpt-5` family always reject them.
/// - Versioned families (`gpt-5.1`+, `gpt-6*`) default to no reasoning, and accept them
///   unless a non-`Zero` reasoning effort is requested.
/// - `gpt-5-chat*` is a non-reasoning model and accepts them.
///
/// Only applies to the official OpenAI adapters; other OpenAI-compatible providers are untouched.
pub(in crate::adapter::adapters) fn openai_rejects_sampling_params(
	adapter_kind: AdapterKind,
	model_name: &str,
	reasoning_effort: Option<&ReasoningEffort>,
) -> bool {
	if !matches!(adapter_kind, AdapterKind::OpenAI | AdapterKind::OpenAIResp) {
		return false;
	}
	if model_name.contains("-chat") {
		return false;
	}
	let model = OpenAIModel::from(model_name);
	match model.family() {
		Some("o1" | "o3" | "o4") => true,
		// Original `gpt-5` family (`gpt-5`, `gpt-5-mini`, ...): always reasoning.
		Some("gpt") if model.version_str() == Some("5") => true,
		// Versioned `gpt-5.N` / `gpt-6*`: default to no reasoning, so they accept the params
		// unless a non-`Zero` reasoning effort is requested.
		Some("gpt") if model.version().is_some_and(|v| v >= 5.0) => {
			reasoning_effort.is_some_and(|e| !matches!(e, ReasoningEffort::Zero))
		}
		_ => false,
	}
}

fn insert_openai_reasoning_effort(payload: &mut Value, effort: &ReasoningEffort) -> Result<()> {
	let keyword = match effort {
		ReasoningEffort::Zero => "none",
		ReasoningEffort::Low => "low",
		ReasoningEffort::Medium => "medium",
		ReasoningEffort::High => "high",
		ReasoningEffort::XHigh => "xhigh",
		ReasoningEffort::Max => "max",
		ReasoningEffort::Minimal => "minimal",
		ReasoningEffort::Budget(_) => return Ok(()),
	};

	payload.x_insert("reasoning_effort", keyword)?;

	Ok(())
}

fn openai_tool_choice(tool_choice: Option<&ToolChoice>) -> Option<Value> {
	match tool_choice? {
		ToolChoice::Auto => Some(json!("auto")),
		ToolChoice::None => Some(json!("none")),
		ToolChoice::Required => Some(json!("required")),
		ToolChoice::Tool { name } => Some(json!({
			"type": "function",
			"function": { "name": name }
		})),
	}
}

/// Support functions for other adapters that share OpenAI APIs
impl OpenAIAdapter {
	pub(in crate::adapter::adapters) fn to_web_request_data_with_options(
		target: ServiceTarget,
		service_type: ServiceType,
		chat_req: ChatRequest,
		options_set: ChatOptionsSet<'_, '_>,
		custom: ToWebRequestOptions,
	) -> Result<WebRequestData> {
		Self::util_to_web_request_data(target, service_type, chat_req, options_set, Some(custom.into()))
	}

	pub(in crate::adapter::adapters) fn util_get_service_url(
		_model: &ModelIden,
		service_type: ServiceType,
		// -- utility arguments
		default_endpoint: Endpoint,
	) -> Result<String> {
		let base_url = default_endpoint.base_url();
		// Parse into URL and query-params
		let base_url = reqwest::Url::parse(base_url)
			.map_err(|err| Error::Internal(format!("Cannot parse url: {base_url}. Cause:\n{err}")))?;
		let original_query_params = base_url.query().to_owned();

		let suffix = match service_type {
			ServiceType::Chat | ServiceType::ChatStream => "chat/completions",
			ServiceType::Embed => "embeddings",
		};
		let mut full_url = base_url.join(suffix).map_err(|err| {
			Error::Internal(format!(
				"Cannot join suffix '{suffix}' for url: {base_url}. Cause:\n{err}"
			))
		})?;
		full_url.set_query(original_query_params);
		Ok(full_url.to_string())
	}

	/// Shared OpenAI to_web_request_data for various OpenAI compatible adapters
	/// NOTE: `messages` is inserted after tool fields to improve prompt-cache utilization.
	///        See PR 262: https://github.com/jeremychone/rust-genai/pull/262
	pub(in crate::adapter::adapters) fn util_to_web_request_data(
		target: ServiceTarget,
		service_type: ServiceType,
		chat_req: ChatRequest,
		options_set: ChatOptionsSet<'_, '_>,
		custom: Option<OpenAIToWebRequestOptions>,
	) -> Result<WebRequestData> {
		let ServiceTarget { model, auth, endpoint } = target;
		let (_, model_name) = model.model_name.namespace_and_name();
		let protocol = OpenAiProtocol::ChatCompletions;
		let prompt_cache_policy =
			openai_prompt_cache_policy(model.adapter_kind, model_name, &chat_req, &options_set, protocol);
		let response_format_plan = response_format_plan(&options_set);

		// -- url
		let url = AdapterDispatcher::get_service_url(&model, service_type, endpoint)?;

		// -- api_key / headers
		// NOTE: useful for local providers
		let allow_anonymous = matches!(auth, AuthData::None) && custom.as_ref().is_some_and(|c| c.allow_no_api_key);

		let headers = if !allow_anonymous {
			let api_key = get_api_key(auth, &model)?;
			Headers::from(("Authorization".to_string(), format!("Bearer {api_key}")))
		} else {
			Headers::default()
		};

		let stream = matches!(service_type, ServiceType::ChatStream);
		let managed_body_thinking = custom.as_ref().is_some_and(|custom| custom.managed_body_thinking);

		// -- compute reasoning_effort and eventual trimmed model_name
		// For now, just for openai AdapterKind
		let (reasoning_effort, model_name): (Option<ReasoningEffort>, &str) = {
			let (reasoning_effort, model_name) = options_set
				.reasoning_effort()
				.cloned()
				.map(|v| (Some(v), model_name))
				.unwrap_or_else(|| ReasoningEffort::from_model_name(model_name));

			(reasoning_effort, model_name)
		};

		// -- Build the basic payload

		let OpenAIRequestParts { messages, tools } =
			Self::into_openai_request_parts(&model, chat_req, prompt_cache_policy.as_ref())?;
		let mut payload = json!({
			"model": model_name,
			"stream": stream
		});

		if let Some(policy) = prompt_cache_policy.as_ref() {
			let mut prompt_cache_options = json!({"mode": "explicit"});
			if let Some(ttl) = policy.ttl {
				prompt_cache_options["ttl"] = json!(ttl);
			}
			payload.x_insert("prompt_cache_options", prompt_cache_options)?;
		}

		// -- Set reasoning effort
		if let Some(reasoning_effort) = reasoning_effort.as_ref() {
			if managed_body_thinking {
				let thinking_type = if matches!(reasoning_effort, ReasoningEffort::Zero) {
					"disabled"
				} else {
					"enabled"
				};
				payload.x_insert("thinking", json!({"type": thinking_type}))?;

				if !matches!(reasoning_effort, ReasoningEffort::Zero) {
					insert_openai_reasoning_effort(&mut payload, reasoning_effort)?;
				}
			} else {
				insert_openai_reasoning_effort(&mut payload, reasoning_effort)?;
			}
		}

		// -- Set verbosity
		if let Some(verbosity) = options_set.verbosity()
			&& let Some(keyword) = verbosity.as_keyword()
		{
			payload.x_insert("verbosity", keyword)?;
		}

		// -- Tools (before messages)
		if let Some(tools) = tools {
			payload.x_insert("/tools", tools)?;
		}
		if let Some(tool_choice) = openai_tool_choice(options_set.tool_choice()) {
			payload.x_insert("tool_choice", tool_choice)?;
		}

		// -- Messages (after tools)
		payload.x_insert("messages", messages)?;

		// -- Add options
		let response_format = match response_format_plan {
			OpenAiResponseFormatPlan::None => None,
			OpenAiResponseFormatPlan::JsonMode => Some(json!({"type": "json_object"})),
			OpenAiResponseFormatPlan::JsonSchema { name, schema } => Some(json!({
				"type": "json_schema",
				"json_schema": {
					"name": name,
					"strict": true,
					"schema": schema,
				}
			})),
		};

		if let Some(response_format) = response_format {
			payload["response_format"] = response_format;
		}

		// -- Add supported ChatOptions
		if stream && options_set.include_usage().unwrap_or(false) {
			payload.x_insert("stream_options", json!({"include_usage": true}))?;
		}

		let sampling_rejected =
			openai_rejects_sampling_params(model.adapter_kind, model_name, reasoning_effort.as_ref());

		if let Some(temperature) = options_set.temperature() {
			if sampling_rejected {
				warn!("temperature is not supported by '{model_name}' and was not sent");
			} else {
				payload.x_insert("temperature", temperature)?;
			}
		}

		if !options_set.stop_sequences().is_empty() {
			if sampling_rejected {
				warn!("stop sequences are not supported by '{model_name}' and were not sent");
			} else {
				payload.x_insert("stop", options_set.stop_sequences())?;
			}
		}

		// GPT-5.x, GPT-6.x and o-series models require "max_completion_tokens" instead of "max_tokens"
		let max_tokens_key = if model_name.starts_with("gpt-5")
			|| model_name.starts_with("gpt-6")
			|| model_name.starts_with("o1")
			|| model_name.starts_with("o3")
			|| model_name.starts_with("o4")
		{
			"max_completion_tokens"
		} else {
			"max_tokens"
		};
		if let Some(max_tokens) = options_set.max_tokens() {
			payload.x_insert(max_tokens_key, max_tokens)?;
		} else if let Some(custom) = custom.as_ref()
			&& let Some(max_tokens) = custom.default_max_tokens
		{
			payload.x_insert(max_tokens_key, max_tokens)?;
		}
		if let Some(top_p) = options_set.top_p() {
			if sampling_rejected {
				warn!("top_p is not supported by '{model_name}' and was not sent");
			} else {
				payload.x_insert("top_p", top_p)?;
			}
		}
		if let Some(seed) = options_set.seed() {
			// Mistral names it `random_seed` and 422s on an unknown `seed`.
			let seed_key = if matches!(model.adapter_kind, AdapterKind::Mistral) {
				"random_seed"
			} else {
				"seed"
			};
			payload.x_insert(seed_key, seed)?;
		}
		if let Some(service_tier) = options_set.service_tier()
			&& let Some(keyword) = service_tier.as_keyword()
		{
			payload.x_insert("service_tier", keyword)?;
		}

		// -- OpenAI prompt cache options
		if let Some(prompt_cache_key) = options_set.prompt_cache_key() {
			payload.x_insert("prompt_cache_key", prompt_cache_key)?;
		}
		if !requires_explicit_cache(model_name)
			&& let Some(cache_control) = options_set.cache_control()
		{
			let prompt_cache_retention = match cache_control {
				CacheControl::Memory | CacheControl::Ephemeral => Some("in_memory"),
				CacheControl::Ephemeral24h => Some("24h"),
				CacheControl::Ephemeral5m | CacheControl::Ephemeral1h => None,
			};
			if let Some(prompt_cache_retention) = prompt_cache_retention {
				payload.x_insert("prompt_cache_retention", prompt_cache_retention)?;
			}
		}

		// -- Provider-specific payload extension
		// Merged last so callers can intentionally override previously set fields.
		if let Some(extra_body) = options_set.extra_body() {
			payload.x_merge(extra_body.clone())?;
		}

		Ok(WebRequestData { url, headers, payload })
	}

	/// Note: Needs to be called from super::streamer as well
	///
	/// Parses the usage payload field by field so a malformed count never discards the other,
	/// usable counts (or the response). Any problem is reported in [`Usage::error`] alongside
	/// the provider's raw usage payload.
	pub(super) fn into_usage(adapter: AdapterKind, usage_value: Value) -> Usage {
		let raw_usage = usage_value.clone();
		let mut parse_error: Option<UsageParseError> = None;
		if usage_value.is_null() {
			// Absent usage is not a parsing problem.
			return Usage::default();
		}
		if !ensure_usage_object(&usage_value, &mut parse_error) {
			return Usage {
				error: usage_error(raw_usage, parse_error),
				..Default::default()
			};
		}

		// A count that is present and not a non-negative integer is reported in `parse_error`
		// (and reads as absent) instead of discarding the whole usage object.
		let prompt_tokens = nonzero(usage_tokens(&usage_value, "prompt_tokens", &mut parse_error));
		let completion_tokens = nonzero(usage_tokens(&usage_value, "completion_tokens", &mut parse_error));
		let total_tokens = nonzero(usage_tokens(&usage_value, "total_tokens", &mut parse_error));

		let prompt_tokens_details =
			details_object(&usage_value, "prompt_tokens_details", &mut parse_error).map(|details| {
				let cache_creation_tokens = nonzero(usage_tokens(details, "cache_creation_tokens", &mut parse_error))
					.or_else(|| nonzero(usage_tokens(details, "cache_write_tokens", &mut parse_error)));
				let cached_tokens = nonzero(usage_tokens(details, "cached_tokens", &mut parse_error));
				let audio_tokens = nonzero(usage_tokens(details, "audio_tokens", &mut parse_error));
				// `cache_creation_details` is a nested usage sub-object: a malformed entry is
				// reported and ignored, never failing the rest of the usage.
				let cache_creation_details = match details.get("cache_creation_details") {
					None | Some(Value::Null) => None,
					Some(ttl) if ttl.is_object() => {
						let ephemeral_5m_tokens = nonzero(usage_tokens(ttl, "ephemeral_5m_tokens", &mut parse_error));
						let ephemeral_1h_tokens = nonzero(usage_tokens(ttl, "ephemeral_1h_tokens", &mut parse_error));
						(ephemeral_5m_tokens.is_some() || ephemeral_1h_tokens.is_some()).then_some(
							CacheCreationDetails {
								ephemeral_5m_tokens,
								ephemeral_1h_tokens,
							},
						)
					}
					Some(_) => {
						crate::adapter::adapters::support::record_usage_error(
							&mut parse_error,
							UsageParseError::InvalidUsagePayload {
								message: "usage field `prompt_tokens_details.cache_creation_details` is not an object"
									.to_string(),
							},
						);
						None
					}
				};
				PromptTokensDetails {
					cache_creation_tokens,
					cache_creation_details,
					cached_tokens,
					audio_tokens,
				}
			});

		let completion_tokens_details = details_object(&usage_value, "completion_tokens_details", &mut parse_error)
			.map(|details| CompletionTokensDetails {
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
			});

		let mut usage = Usage {
			prompt_tokens,
			prompt_tokens_details,
			completion_tokens,
			completion_tokens_details,
			total_tokens,
			error: None,
		};
		usage.compact_details();

		// Unfortunately, xAI grok-3 does not compute reasoning tokens correctly.
		// Example: completion_tokens: 35, completion_tokens_details.reasoning_tokens: 192
		// BUT completion_tokens should be 35 + 192.
		// TODO: We might want to do this for other token details as well.
		// TODO: We could check if the math adds up first with the total token count, and only change it if it does not.
		//       This will allow us to be forward compatible if/when they fix this bug (yes, it is a bug).
		if matches!(adapter, AdapterKind::Xai)
			&& let Some(reasoning_tokens) = usage.completion_tokens_details.as_ref().and_then(|d| d.reasoning_tokens)
		{
			let completion_tokens = usage.completion_tokens.unwrap_or(0);
			usage.completion_tokens = Some(sum_usage_tokens(
				"completion_tokens",
				&[completion_tokens, reasoning_tokens],
				&mut parse_error,
			))
		}

		usage.error = usage_error(raw_usage, parse_error);
		usage
	}

	/// Takes the genai ChatMessages and builds the OpenAIChatRequestParts
	/// - `genai::ChatRequest.system`, if present, is added as the first message with role 'system'.
	/// - All messages get added with the corresponding roles (tools are not supported for now)
	fn into_openai_request_parts(
		model_iden: &ModelIden,
		chat_req: ChatRequest,
		cache_policy: Option<&OpenAiPromptCachePolicy>,
	) -> Result<OpenAIRequestParts> {
		let mut messages: Vec<Value> = Vec::new();

		// -- Process the system
		if let Some(system_msg) = chat_req.system {
			messages.push(json!({"role": "system", "content": system_msg}));
		}

		// -- Process the messages
		for msg in chat_req.messages {
			let cache_controlled = cache_policy.is_some()
				&& msg
					.options
					.as_ref()
					.and_then(|options| options.cache_control.as_ref())
					.is_some();

			// Note: Will handle more types later
			match msg.role {
				// For now, system and tool messages go to the system
				ChatRole::System => {
					if let Some(content) = msg.content.into_joined_texts() {
						if cache_controlled {
							let mut values = vec![json!({"type": "text", "text": content})];
							apply_chat_cache_breakpoint(model_iden, &mut values, "message")?;
							messages.push(json!({"role": "system", "content": values}));
						} else {
							messages.push(json!({"role": "system", "content": content}))
						}
					}
					// TODO: Probably need to warn if it is a ToolCalls type of content
				}

				// User - For now support Text and Binary
				ChatRole::User => {
					// -- If we have only text, then, we jjust returned the joined_texts
					if msg.content.is_text_only() && !cache_controlled {
						// NOTE: for now, if no content, just return empty string (respect current logic)
						let content = json!(msg.content.joined_texts().unwrap_or_else(String::new));
						messages.push(json! ({"role": "user", "content": content}));
					} else {
						let mut values: Vec<Value> = Vec::new();
						for part in msg.content {
							match part {
								ContentPart::Text(content) => values.push(json!({"type": "text", "text": content})),
								ContentPart::Binary(binary) => {
									let is_audio = binary.is_audio();
									let is_image = binary.is_image();

									// let Binary {
									// 	content_type, source, ..
									// } = binary;

									if is_audio {
										match &binary.source {
											BinarySource::Url(_url) => {
												warn!(
													"OpenAI doesn't support audio from URL, need to handle it gracefully"
												);
											}
											BinarySource::Base64(content) => {
												let format = openai_audio_format(&binary.content_type);
												values.push(json!({
													"type": "input_audio",
													"input_audio": {
														"data": content,
														"format": format
													}
												}));
											}
										}
									} else if is_image {
										let image_url = binary.into_url();
										values.push(json!({"type": "image_url", "image_url": {"url": image_url}}));
									} else if binary.is_video() {
										// OpenAI-compatible providers that support video (e.g. Alibaba qwen)
										// accept it as a `video_url` content part, symmetric to `image_url`.
										let video_url = binary.into_url();
										values.push(json!({"type": "video_url", "video_url": {"url": video_url}}));
									} else if matches!(&binary.source, BinarySource::Url(_)) {
										// TODO: Need to return error
										warn!("OpenAI doesn't support file from URL, need to handle it gracefully");
									} else {
										let filename = binary.name.clone();
										let file_base64_url = binary.into_url();
										values.push(json!({"type": "file", "file": {
											"filename": filename,
											"file_data": file_base64_url
										}}))
									}
								}

								// Use `match` instead of `if let`. This will allow to future-proof this
								// implementation in case some new message content types would appear,
								// this way library would not compile if not all methods are implemented
								// continue would allow to gracefully skip pushing unserializable message
								// TODO: Probably need to warn if it is a ToolCalls type of content
								ContentPart::ToolCall(_) => (),
								ContentPart::ToolResponse(_) => (),
								ContentPart::ThoughtSignature(_) => (),
								ContentPart::ReasoningContent(_) => (),
								ContentPart::Commentary(_) => (),
								// Custom are ignored for this logic
								ContentPart::Custom(_) => {}
							}
						}
						if cache_controlled {
							apply_chat_cache_breakpoint(model_iden, &mut values, "message")?;
						}
						messages.push(json! ({"role": "user", "content": values}));
					}
				}

				// Assistant - For now support Text and ToolCalls
				ChatRole::Assistant => {
					let mut texts: Vec<String> = Vec::new();
					let mut tool_calls: Vec<Value> = Vec::new();
					let mut reasoning_parts: Vec<String> = Vec::new();
					let mut reasoning_details: Vec<Value> = Vec::new();
					for part in msg.content {
						match part {
							ContentPart::Text(text) => texts.push(text),
							ContentPart::ToolCall(tool_call) => {
								//
								tool_calls.push(json!({
									"type": "function",
									"id": tool_call.call_id,
									"function": {
										"name": tool_call.fn_name,
										"arguments": tool_call.fn_arguments.to_string(),
									}
								}))
							}
							// Extract reasoning content parts to hoist into sibling field
							ContentPart::ReasoningContent(reasoning) => reasoning_parts.push(reasoning),

							// TODO: Probably need towarn on this one (probably need to add binary here)
							ContentPart::Binary(_) => (),
							ContentPart::ToolResponse(_) => (),
							ContentPart::ThoughtSignature(_) => {}
							ContentPart::Commentary(_) => {}
							// OpenRouter's reasoning blocks, captured verbatim by the response path,
							// go back verbatim: a signed or encrypted block cannot be rebuilt from
							// the plaintext, and the gateway requires the original sequence. Blocks
							// from another adapter stay behind: strict providers refuse the field
							// (Groq with a 400, Mistral with a 422).
							ContentPart::Custom(custom) if is_reasoning_detail(&custom) => {
								if custom.adapter_kind().is_none_or(|kind| kind == model_iden.adapter_kind) {
									reasoning_details.push(custom.data)
								}
							}
							// Other Custom parts are ignored for this logic
							ContentPart::Custom(_) => {}
						}
					}
					let mut message = if cache_controlled {
						let mut values = texts
							.into_iter()
							.map(|text| json!({"type": "text", "text": text}))
							.collect::<Vec<Value>>();
						apply_chat_cache_breakpoint(model_iden, &mut values, "message")?;
						json!({"role": "assistant", "content": values})
					} else {
						let content = texts.join("\n\n");
						json!({"role": "assistant", "content": content})
					};
					if !tool_calls.is_empty() {
						message.x_insert("tool_calls", tool_calls)?;
					}
					// Echo reasoning_content back for providers that require it (Kimi, DeepSeek)
					// Note: In practice there is at most one ReasoningContent part per message,
					//       but we join defensively in case multiple parts are present.
					if !reasoning_parts.is_empty() {
						if matches!(model_iden.adapter_kind, AdapterKind::Mistral) {
							// Mistral rejects a `reasoning_content` field (422, extra fields are
							// forbidden) and takes the reasoning back the way it sent it: as a
							// `thinking` chunk leading the content.
							prepend_mistral_thinking(&mut message, reasoning_parts.join("\n"));
						} else {
							message.x_insert("reasoning_content", reasoning_parts.join("\n"))?;
						}
					}
					// Echo reasoning_details back for OpenRouter, which needs the provider's
					// signed/encrypted blocks — not just the plaintext — to keep a model's
					// continuity across a tool round trip. Both fields may be present at once.
					if !reasoning_details.is_empty() {
						message.x_insert("reasoning_details", reasoning_details)?;
					}
					messages.push(message);
				}

				// Tool - For now, support only tool responses
				ChatRole::Tool => {
					let mut last_response = None;
					for part in msg.content {
						if let ContentPart::ToolResponse(tool_response) = part {
							last_response = Some(messages.len());
							messages.push(json!({
								"role": "tool",
								"content": tool_response.content,
								"tool_call_id": tool_response.call_id,
							}))
						}
					}
					// A string content can't carry a breakpoint: the message's last response
					// goes as one `text` block, which can.
					if cache_controlled && let Some(at) = last_response {
						let content = messages[at]["content"].take();
						let mut values = vec![json!({"type": "text", "text": content})];
						apply_chat_cache_breakpoint(model_iden, &mut values, "message")?;
						messages[at]["content"] = Value::Array(values);
					}

					// TODO: Probably need to trace/warn that this will be ignored
				}
			}
		}

		// -- Process the tools
		let tools = chat_req.tools.map(|tools| {
			tools
				.into_iter()
				.map(|tool| {
					let strict = tool.strict.unwrap_or(false);
					let parameters = tool_parameters_schema(tool.schema, strict);

					json!({
						"type": "function",
						"function": {
							"name": tool.name,
							"description": tool.description,
							"parameters": parameters,
							"strict": strict,
						}
					})
				})
				.collect::<Vec<Value>>()
		});

		Ok(OpenAIRequestParts { messages, tools })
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
		// NOTE: In this case, we accept it if the API key is not defined, and let the provider complain.
		//       This is compared to web request data that requires it before the request, except if the options say otherwise.
		//       Will need to align at some point.
		let api_key = auth.single_key_value().ok();
		let headers = api_key
			.map(|api_key| Headers::from(("Authorization".to_string(), format!("Bearer {api_key}"))))
			.unwrap_or_default();

		// -- Exec request
		let res = web_client
			.do_get(&url, &headers)
			.await
			.map_err(|webc_error| Error::WebAdapterCall {
				adapter_kind: kind,
				webc_error,
			})?;

		Self::parse_model_names(kind, res.body)
	}

	fn parse_model_names(kind: AdapterKind, mut body: Value) -> Result<Vec<String>> {
		let mut models: Vec<String> = Vec::new();

		if let Value::Array(models_value) = body.x_take("data")? {
			for mut model in models_value {
				// Kunavo's catalog mixes chat, image, video and audio models.
				if matches!(kind, AdapterKind::Kunavo)
					&& model.pointer("/kunavo/endpoint").and_then(Value::as_str) != Some("chat")
				{
					continue;
				}
				let model_name: String = model.x_take("id")?;
				models.push(model_name);
			}
		} else {
			// TODO: Need to add tracing
			// error!("OllamaAdapter::list_models did not have any models {res:?}");
		}

		Ok(models)
	}
}

/// Whether an OpenAI request can be sent without an `Authorization` header.
///
/// Only the two OpenAI kinds qualify. Their default auth is `AuthData::FromEnv`, so `AuthData::None` means the
/// caller set it explicitly (e.g., keyless OpenAI-compatible endpoint). Delegating adapters keep requiring a key.
pub(in crate::adapter) fn is_keyless_openai(model: &ModelIden, auth: &AuthData) -> bool {
	matches!(model.adapter_kind, AdapterKind::OpenAI | AdapterKind::OpenAIResp) && matches!(auth, AuthData::None)
}

/// Custom OpenAI structure for Adapters to use to customize
/// the default [`OpenAIAdapter::util_to_web_request_data`]
///
/// These options are supplied by adapter implementations to describe
/// provider-specific request-body behavior. They are not general chat
/// settings, and each field is opt-in.
#[derive(Default)]
pub struct OpenAIToWebRequestOptions {
	/// Optional fallback for providers that requires max tokens.
	///
	/// The Fireworks adapter uses this only when no effective `max_tokens` option
	/// was supplied. Other adapter paths leave this fallback unset.
	pub default_max_tokens: Option<u32>,

	/// Allows a provider request to be built without an API key.
	///
	/// When this is true and authentication is `AuthData::None`, the shared
	/// builder omits the `Authorization` header instead of requiring a key.
	/// This is intended for local or otherwise anonymous OpenAI-compatible
	/// endpoints. It affects only adapter paths that explicitly enable it and
	/// remains false for normal remote providers.
	pub allow_no_api_key: bool,

	/// Enables provider-specific `thinking.type` serialization coordinated with `reasoning_effort`.
	///
	/// `DeepSeekAdapter` is currently the only adapter that opts in. Its
	/// OpenAI-compatible endpoint receives `thinking.type = "disabled"` for
	/// explicit zero effort, or `"enabled"` for non-zero effort, while the
	/// existing reasoning-effort serialization is retained where supported.
	/// `Budget(_)` continues to follow the existing serializer behavior and
	/// does not become a keyword value. Other OpenAI-compatible adapters leave
	/// this false, so their payloads do not gain a `thinking` field.
	pub managed_body_thinking: bool,
}

// region:    --- Froms

impl From<ToWebRequestOptions> for OpenAIToWebRequestOptions {
	fn from(options: ToWebRequestOptions) -> Self {
		Self {
			default_max_tokens: options.default_max_tokens,
			..Default::default()
		}
	}
}

// endregion: --- Froms

// region:    --- Support

struct OpenAIRequestParts {
	messages: Vec<Value>,
	tools: Option<Vec<Value>>,
}

fn apply_chat_cache_breakpoint(_model_iden: &ModelIden, content: &mut [Value], _scope: &'static str) -> Result<()> {
	let Some(content_block) = content.iter_mut().rev().find(|value| {
		matches!(
			value.get("type").and_then(Value::as_str),
			Some("text" | "image_url" | "input_audio" | "file" | "refusal")
		)
	}) else {
		return Ok(());
	};

	content_block.x_insert("prompt_cache_breakpoint", json!({"mode": "explicit"}))?;
	Ok(())
}

/// The `input_audio.format` for an audio content type: OpenAI accepts `wav` and `mp3`.
///
/// `Binary::is_audio` ignores case and surrounding whitespace, so this does too, and it drops any
/// media type parameters (`audio/wav; codecs=1`). The MPEG spellings of MP3 and the `x-`/`vnd.`
/// spellings of WAV map to the names OpenAI expects.
fn openai_audio_format(content_type: &str) -> String {
	let media_type = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
	let subtype = media_type.rsplit('/').next().unwrap_or("");
	match subtype {
		"mpeg" | "mpeg3" | "x-mpeg-3" | "x-mp3" => "mp3",
		"x-wav" | "wave" | "x-pn-wav" | "vnd.wave" => "wav",
		other => other,
	}
	.to_string()
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
#[path = "adapter_shared_tests.rs"]
// The shared builder test uses neutral model names because this checks the
// shared reasoning suffix parser, not GPT-specific request behavior.
mod tests;

// endregion: --- Tests

/// Turn an assistant message's `content` into Mistral's chunk array with a
/// `thinking` chunk first. A plain string becomes a `text` chunk; an empty one
/// (a tool-call-only turn) is dropped.
fn prepend_mistral_thinking(message: &mut Value, reasoning: String) {
	let thinking = json!({"type": "thinking", "thinking": [{"type": "text", "text": reasoning}]});
	let mut chunks = vec![thinking];
	match message.get_mut("content").map(Value::take) {
		Some(Value::String(text)) if !text.is_empty() => chunks.push(json!({"type": "text", "text": text})),
		Some(Value::Array(values)) => chunks.extend(values),
		_ => {}
	}
	message["content"] = Value::Array(chunks);
}

/// Split a chunked `content` array — Mistral's reasoning-model shape,
/// `[{"type":"thinking","thinking":[{"type":"text","text":…}]}, {"type":"text","text":…}]` —
/// into `(text, reasoning)`. Either side is `None` when no chunk of that kind had text.
pub(super) fn split_content_chunks(chunks: &[Value]) -> (Option<String>, Option<String>) {
	let mut text = String::new();
	let mut reasoning = String::new();
	for chunk in chunks {
		match chunk.get("type").and_then(Value::as_str) {
			Some("text") => {
				if let Some(t) = chunk.get("text").and_then(Value::as_str) {
					text.push_str(t);
				}
			}
			Some("thinking") => match chunk.get("thinking") {
				Some(Value::Array(inner)) => {
					for part in inner {
						if let Some(t) = part.get("text").and_then(Value::as_str) {
							reasoning.push_str(t);
						}
					}
				}
				Some(Value::String(t)) => reasoning.push_str(t),
				_ => {}
			},
			_ => {}
		}
	}
	let non_empty = |s: String| (!s.is_empty()).then_some(s);
	(non_empty(text), non_empty(reasoning))
}
