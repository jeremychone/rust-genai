`.` minor | `-` Fix | `+` Addition | `^` improvement | `!` Change | `>` Refactor

## WIP - v0.8.0-alpha.3

- `+` **chat** - `Usage::error: Option<UsageError>` reports non-fatal usage parsing problems (`raw_usage` plus a `UsageParseError`: invalid or clipped token counts, malformed payload shape) across adapters, including at stream end, instead of dropping the whole usage object or logging it at error level. Responses and streams are unchanged when usage is valid or absent, and `None` is omitted when serializing. (PR #454)

- `!` **chat** - `Usage` has a new public field `error: Option<UsageError>`; downstream `Usage` struct literals need to add `error: None` or `..Default::default()`.

- `!` **openai_resp** - Streaming assistant commentary now emits `ChatStreamEvent::CommentaryChunk`, not answer text. Deltas whose phase is unknown may arrive later. With full accumulation, turns containing commentary keep commentary, answer text, and tool calls in provider output order. Downstream exhaustive `ChatStreamEvent` matches must handle the new variant.

- `!` **openai_resp** - Non-streaming assistant messages with `phase: "commentary"` now use `ContentPart::Commentary`, which is excluded from answer text getters and retains its phase in assistant history. Use `MessageContent::commentaries()` or the combined commentary and text accessors to read it. Downstream exhaustive `ContentPart` matches must handle the new variant.

- `!` deepseek - set default_max_tokens: 364000 (was unset before). If unset, capped at ~64k

- `-` **openai** - With `normalize_reasoning_content`, an unclosed `<think>` block (e.g. `max_tokens` reached inside the thought) is now returned as reasoning instead of leaking into the answer text, and every `<think>...</think>` block is extracted instead of only the first.

- `^` **anthropic** - `ReasoningEffort::Zero` sends `output_config.effort: "low"` to the Claude models that can't turn thinking off (Opus 5.5, Fable, Mythos and newer releases), instead of leaving them on their default effort. Applies to Converse on Bedrock too. A debug log says when `Zero` can't be fully honored.

## 2026-12-11 [v0.8.0-alpha.2](https://github.com/jeremychone/rust-genai/compare/v0.8.0-alpha.1...v0.8.0-alpha.2)

- `+` New Adapters:
  - `atlara::` - **Atlara** - local-first, OpenAI-compatible API for open models running on your own computer or in the cloud. Uses `ATLARA_API_KEY` and `https://api.atlara.ai/v1/`; the model ID is preserved and case-sensitive. Adds `AdapterKind::Atlara`, so downstream exhaustive matches must be updated. (PR #433)
  - `impact_relay::` - **Impact Relay** - OpenAI-compatible gateway, only selected by namespace. Uses `IMPACT_RELAY_API_KEY` and `https://api.impact-relay.com/v1/`; the model ID is preserved. Adds `AdapterKind::ImpactRelay`, so downstream exhaustive matches must be updated. (PR #423)

- `-` **anthropic** - `ReasoningEffort::Zero` sends each Claude model the `thinking` opt-out it accepts, instead of a `disabled` value some models reject with a 400: Opus 5, Sonnet 5 and Haiku 5.5 take `{"type": "disabled"}`, Sonnet 5.5 takes `{"type": "between_tools"}`, and Opus 5.5, Fable, Mythos and any newer release keep their default (no `thinking` field). Bedrock Converse applies the same per-model opt-out in `additionalModelRequestFields`. (PR #416)

- `-` **bedrock** - SigV4 signs the `host` header with a non-default port, as reqwest sends it, so `http://localhost:4566` signs `host: localhost:4566` and the recomputed signature matches. Default ports are omitted and IPv6 literals keep their brackets. (PR #427)

- `-` **ollama** - A tool message with several `ToolResponse` parts, the usual result of parallel tool calls, now sends one `tool` message per result on the native `/api/chat` protocol, instead of each response overwriting the previous one. Ollama Cloud shares the builder, so it gets the fix too. (PR #419)

- `+` **openai** - An OpenAI-compatible endpoint can run without an API key by setting `AuthData::None` on an `AdapterKind::OpenAI` target, which omits the `Authorization` header for chat and embeddings. The default stays `AuthData::FromEnv("OPENAI_API_KEY")`, a missing key still fails with `ApiKeyEnvNotFound`, and delegating adapters and `OpenAIResp` still require a key. (PR #420)

- `-` **openai_resp** - A stream that ends without a terminal event (`response.completed`, `response.failed`, `response.incomplete`, `error` or `[DONE]`) now fails with `Error::StreamParse` instead of looking complete. `[DONE]` and an unreadable `response.completed` or `response.incomplete` frame still keep the text and streamed tool calls and end cleanly, and a transport or HTTP error ends the stream without a second terminal-event error. (PR #422)

- `-` **opencode_go** - Chat and chat stream requests send the required `x-opencode-session` header on both the OpenAI and the MiniMax paths, so they no longer fail with HTTP 400 `MissingSessionID`. The value is the `prompt_cache_key` chat option, else one process-wide `ses_<uuid>`, and a lowercase `extra_headers` entry overrides it. (PR #421)

## 2026-12-03 [v0.8.0-alpha.1](https://github.com/jeremychone/rust-genai/compare/v0.7.7...v0.8.0-alpha.1)

See the [v0.8.0 migration guide](docs/migration/migration-v_0_7_to_0_8.md).

- `!` **chat** - Replace the four stream capture flags with `with_stream_accumulation(true)` to collect text, reasoning, thought signatures, and tool calls in `StreamEnd`. Off by default; live events and raw-body capture are unchanged. Use `with_include_reasoning(true)` and `with_include_usage(true)` to request provider data. (PR #403)
- `+` **chat** - `StreamEnd` retains provider-supplied usage, stop reason, and response ID even without accumulation. Chat and stream responses capture HTTP headers automatically; `Headers::get` is case-insensitive. (PR #403)
- `-` **bedrock** - Both auth modes strip reasoning suffixes like `-xhigh` from Converse and ConverseStream URLs. Effort precedence: per-call options, client defaults, then suffix.
- `!` **bedrock** - Unset `max_tokens` now uses Bedrock defaults for `amazon.*` and OpenAI models instead of 5,000 and 16,384, respectively. Anthropic defaults and Nova high-effort restrictions are unchanged.

## 2026-12-03 [v0.7.7](https://github.com/jeremychone/rust-genai/compare/v0.7.6...v0.7.7)

- `+` New Adapters:
  - `morse::` - **Morse** - OpenAI-compatible inference API for open-weight models (DeepSeek, GLM, Qwen, Kimi, Gemma and others), only selected by namespace. Uses `MORSE_API_KEY` and `https://inference.trymorse.ai/v1/`; the `vendor/model` ID is preserved and embeddings are unsupported. Adds `AdapterKind::Morse`, so downstream exhaustive matches must be updated. (PR #409)
- `-` **openai** - A `CacheControl` on a tool message is honored instead of dropped: the message's last tool result is sent as a single text block carrying the `prompt_cache_breakpoint`, on Chat Completions (`content`) and on the Responses API (`output`), so an agent loop can cache up to its latest tool result. A tool message without `CacheControl`, and every model before GPT-5.6, keeps the plain string. (PR #412)
- `-` **vertex** - A Claude model name with a reasoning-effort suffix (for example `vertex::claude-sonnet-4-6-high`) no longer puts that suffix into the `rawPredict`/`streamRawPredict` URL, where Vertex answered 404; the URL takes the name the body already uses, with the effort sent as `output_config.effort`. The suffix resolution now lives in a shared `resolve_model_name_and_effort`, used by the Anthropic and Vertex adapters. (PR #414)
- `-` **webc** - A `\r\n` split across two chunks no longer ends an SSE event early: the `\r` that ended a chunk is remembered, and a `\n` opening the next chunk is dropped instead of being read as a second line end. A single-line `data:` stream was unaffected, but an Anthropic-style stream behind a proxy that sends `\r\n` could lose a delta. (PR #408)
- `^` webc - A body that is not SSE and is cut at the 4 KiB cap now ends with `\n[truncated]`, the retained body is documented as SSE-normalized, and the variant doc says it arrives boxed in `Error::WebStream`. (PR #407)
- `^` otel - `error.type` looks inside `Error::WebStream` for a boxed genai error, so a streamed `HttpError` reports its status (such as `429`) and `stream_response_not_sse` is reachable, instead of every wrapped failure reading `web_stream`. (PR #407)
- `+` tests - webc unit tests for a `\r\n` split inside an event, inside the blank line, and with an empty chunk in between; plus not-SSE bodies at exactly the cap, without a `Content-Type`, and garbage after a first event. (PR #407, #408)

## 2026-11-27 [v0.7.6](https://github.com/jeremychone/rust-genai/compare/v0.7.5...v0.7.6)

- `+` New Adapters:
  - `llmtr::` - **LLMTR** - OpenAI-compatible gateway, only selected by namespace. Uses `LLMTR_API_KEY` and `https://llmtr.com/v1/`; the `vendor/model` ID is preserved. Adds `AdapterKind::Llmtr`, so downstream exhaustive matches must be updated. (PR #405)
- `-` **gemini** - Server-side tool parts (`toolCall`, `toolResponse`, `executableCode`, `codeExecutionResult`) are kept, streamed included, and replayed in place with their own `thoughtSignature` instead of being dropped, so a tool loop no longer sends a `functionCall` carrying a server part's signature. (PR #395)
- `-` **webc** - A streamed response whose body never yields an SSE `data` line now fails with the new `Error::StreamResponseNotSse` instead of ending as a silent empty stream, so a gateway or base URL that answers `200` with a JSON or HTML page surfaces that page. Detection is by content, not by `Content-Type`: a line carrying a field other than `data`, `event`, `id`, or `retry` marks the body as not SSE, while a mislabeled but valid SSE stream is untouched. The first 4 KiB of the body is kept, cut on a UTF-8 char boundary, and nothing is retained once a `data` event arrives. The error reaches the caller as `Error::WebStream { error: Box<Error::StreamResponseNotSse> }`, so it must be downcast, and the added `Error` variant requires downstream exhaustive matches to be updated. (PR #406)
- `.` otel - Cover `Error::StreamResponseNotSse` in the `error.type` derivation.
- `.` examples - remove `c14-cost-cap` and `llm-budget`, since cost compute is not part of this crate scope, and the examples should be part of the respective costing crates.

## 2026-11-14 [v0.7.5](https://github.com/jeremychone/rust-genai/compare/v0.7.4...v0.7.5)

- `+` New Adapters:
  - `uberllm::` - **UberLLM** - OpenAI-compatible gateway for text models from many labs, only selected by namespace. Uses `UBERLLM_API_KEY` and `https://api.uberllm.dev/v1/`; embeddings are unsupported. Adds `AdapterKind::UberLlm`, so downstream exhaustive matches must be updated. (PR #379)
- `-` **bedrock** - `temperature` and `topP` are omitted from `inferenceConfig` for the Anthropic models that only accept the defaults (Opus 4.7+, Sonnet 5+, Haiku 5+, Fable, Mythos), by consulting the same `supports_sampling_params` capability the Anthropic adapter uses; a `tracing::warn!` is logged and `extra_body` can still set either. (PR #384)
- `-` cohere - `ChatOptions::seed` is forwarded as `seed` in the v1 `/chat` payload, next to the other sampling options, instead of being dropped. (PR #385)
- `-` **openai** - `temperature`, `top_p` and, on Chat Completions, `stop` are omitted for reasoning models: the o-series and the original `gpt-5` family always reject them, versioned `gpt-5.N`/`gpt-6*` only with a non-`Zero` reasoning effort, and `-chat` ids such as `gpt-5-chat-latest` keep them. Other OpenAI-compatible adapters are untouched, each dropped parameter logs a `tracing::warn!`, and `extra_body` can still set any of them. (PR #386)
- `-` **cohere** - `all_model_names` reads the live `GET /v1/models` list instead of a hardcoded list, so new and retired models need no code change.
- `-` **ollama_cloud** - `ChatOptions::reasoning_effort` is sent as the top-level `think` body param, through the same `into_think_value` mapping the local Ollama adapter uses, instead of being dropped. (PR #388)
- `-` **bedrock** - `ChatOptions::tool_choice` is sent as `toolConfig.toolChoice` in Converse requests: `Auto` as `{"auto": {}}`, `Required` as `{"any": {}}`, and a named tool as `{"tool": {"name": ...}}`, next to the tools it applies to. Converse has no "none" member, so `None` sends nothing and logs a `tracing::warn!`; `toolChoice` is only written when the request carries tools. (PR #389)


## 2026-11-11 [v0.7.4](https://github.com/jeremychone/rust-genai/compare/v0.7.3...v0.7.4)

- `+` adapter - add **Standard Compute** OpenAI-compatible adapter (`standardcompute::`) (#377)
- `-` model_name - `Deserialize` accepts the tagged form `Serialize` emits and a plain string, so a saved `ModelName` round-trips instead of failing. (PR #380)
- `-` embed - An `EmbedOptions` that only sets `dimensions` no longer drops a client-level `capture_raw_body`; unset request fields inherit it, an explicit value still overrides. (PR #381)
- `-` openai_resp - Streamed reasoning is captured from `output_item.done` and the terminal `output` when no delta arrived, and `thought_signatures` survive `response.incomplete` and EOF. (PR #382)
- `-` anthropic - A `thinking` block with a missing or empty `signature` no longer fails the response: `reasoning_content` is still captured, with no empty `ThoughtSignature` part. (PR #382)
- `^` gemini_ix - Every `gemini-4*` model routes to the Gemini Interactions adapter, not only `gemini-4-argon`; `gemini::` and `gemini_ix::` namespaces still win. (PR #383)

## 2026-11-03 [v0.7.3](https://github.com/jeremychone/rust-genai/compare/v0.7.2...v0.7.3)

- `+` New Adapters:
  - `cheapaimodel::` - Cheapaimodel - OpenAI-compatible chat gateway, namespace only, no embeddings. `CHEAPAIMODEL_API_KEY`, `https://api.cheapaimodel.ai/v1/`. Adds `AdapterKind::Cheapaimodel`. (PR #375)
- `-` cohere - `all_model_names` lists `command-a-03-2025`, `command-r-plus-08-2024`, `command-r-08-2024` and `command-r7b-12-2024` instead of the four ids deprecated on 2025-09-15. (PR #356)
- `-` bedrock - `prompt_tokens` includes the cache tokens Converse leaves out of `inputTokens`, so `prompt_tokens + completion_tokens` equals `total_tokens`. Unchanged without cache fields. (PR #357)
- `-` bedrock - Adaptive-thinking Claude models get adaptive thinking and `output_config.effort` from the Anthropic capabilities, instead of a fixed `thinking.type: enabled` budget. `Zero` sends no reasoning fields, since Bedrock rejects `thinking.type: disabled`. (PR #359)
- `-` bedrock - Contiguous same-role messages, such as parallel tool results, merge into one Converse message, with unique document names. (PR #359)
- `-` openai - OpenRouter's streamed `reasoning_details` are merged into whole signed, summary, and encrypted blocks under `capture_reasoning_content`, so a streamed tool loop echoes them back as `Custom` parts. (PR #360)
- `-` openai - `reasoning.*` blocks captured on another adapter are no longer sent to providers that refuse them, and Anthropic drops them; a part with no origin still goes back. (PR #360)
- `-` openai - Streamed tool calls are keyed by `index` in a `BTreeMap`, so a gap no longer invents copies of the current call and a huge `index` allocates nothing. (PR #360)
- `-` ollama - A JSON-schema response format goes to the top-level `format` param in the Ollama and Ollama Cloud adapters, instead of being dropped. (PR #362)
- `-` gemini - Streamed reasoning is captured with `capture_reasoning_content` rather than `capture_content`, and every thought part of a chunk joins one reasoning chunk. (PR #364)
- `-` anthropic - Streamed `output_tokens_details.thinking_tokens` is captured as `completion_tokens_details.reasoning_tokens`, as on the non-streaming path. (PR #365)
- `-` vertex - Claude gets `tool_choice`, `output_config.effort`, `response_format` and `extra_body`, which the hand-built body dropped. The body now comes from the Anthropic adapter's `build_anthropic_request_payload`, minus `model` (it is in the URL) and plus `anthropic_version`. (PR #366)
- `-` openai - `EmbedOptions::with_encoding_format("base64")` decodes the little-endian f32 bytes OpenAI returns, instead of failing with `StreamParse`. Invalid base64 or a length not a multiple of 4 returns `Error::Internal`. The `float` default is unchanged, and Baidu gets the fix too. (PR #368)
- `-` openai_resp - `stop` and `seed` are not sent, since the Responses API answers them with an HTTP 400; the adapter logs a `tracing::warn!`, and `extra_body` can still set either. (PR #370)
- `-` anthropic - `temperature` and `top_p` are omitted for the models that only accept the defaults: Claude Opus 4.7+, Sonnet 5+, Haiku 5+, Fable and Mythos. `AnthropicModelCapabilities` gains `supports_sampling_params`; the builder logs a `tracing::warn!`, and `extra_body` can still set either. (PR #371)
- `-` openai - A streamed tool call delta without an `index`, as Gemini's OpenAI-compatible endpoint sends, is no longer dropped: an `id` continues that call or starts the next, no `id` continues the last slot, or starts the next when it carries a function name. Slots are capped at 128. (PR #372)
- `-` gemini - Gemini 4+ take a `thinkingLevel` rather than a `thinkingBudget`, and get the `skip_thought_signature_validator` stand-in on a first function call without a signature, as Gemini 3 does, on the Gemini API and Vertex. Gemini 2.5 and version-less names such as `gemini-flash-latest` keep the budget and no stand-in; Gemma 4 still takes a level. (PR #373)
- `+` tests - Yakbak replays, one case per fix above: gemini (#364, #373), anthropic (#361, #363, #365, #371), openai_resp (#358, #370), bedrock (#357), vertex (#366), ollama (#362), cohere (#351). (PR #374)

## 2026-10-27 [v0.7.0..v0.7.2](https://github.com/jeremychone/rust-genai/compare/v0.7.0...v0.7.2)

- `+` New Adapters:
  - `cloudgpu::` - CloudGpu - OpenAI-compatible chat provider, only selected by namespace. Uses `CLOUDGPU_API_KEY` and `https://cloudgpu.app/v1/`; embeddings are unsupported. The new `AdapterKind::CloudGpu` variant requires downstream exhaustive matches to be updated. (PR #355)
  - `runcrate::` - Runcrate - OpenAI-compatible chat and embeddings provider, only selected by namespace. Uses `RUNCRATE_API_KEY` and `https://api.runcrate.ai/v1/`. The new `AdapterKind::Runcrate` variant requires downstream exhaustive matches to be updated. (PR #350)
- `-` anthropic - Keep a streamed answer's `redacted_thinking` blocks, in their place among the signed thinking blocks, as the custom parts a non-streamed answer already makes of them, so `captured_content` carries them under the same `capture_reasoning_content` opt-in, and send every thinking block back in the order it came, still ahead of the text and the tool use. A `thinking` block passed through as a custom part takes its place among them too, and unpaired signatures and reasoning are still dropped with the warning. (PR #342)
- `-` anthropic - Resolve the default max output tokens from the parsed model version rather than substring matching: Claude Opus 4.8 uses 128K, Opus 4.6 and 4.7 use 64K (both fell through to 32K before), Opus 4.0 and 4.1 keep 32K, and Opus 3.x keeps 4K. (PR #343)
- `-` openai_resp - Capture a non-streaming answer's reasoning summaries and encrypted reasoning content in `ChatResponse::reasoning_content` and the thought signatures, and stop emitting a mirrored `{"type": "reasoning", "encrypted_content": ...}` input item twice when replaying an assistant tool turn. (PR #344)
- `-` gemini - Forward `ChatOptions::seed` to `generationConfig.seed` and merge `extra_body` into the request payload, and return `reasoning_content: None` instead of `Some("")` when a non-streaming answer has no thought parts. (PR #345)
- `-` client - Apply `AuthData::RequestOverride` and the client-level and per-request headers in `exec_embed`, and merge the client-level `chat_options.extra_headers` in `exec_chat` and `exec_chat_stream`. (PR #346)
- `-` openai - Keep every piece of a streamed chunk, not only the first: reasoning, content, and each `delta.tool_calls` entry are queued and drained before the next message, which also removes the two drifted copies of the delta handling and applies to every OpenAI-compatible adapter kind. (PR #347)
- `-` cohere - Send prior user and assistant turns in the v1 `chat_history` entry's `message` field instead of `content`. (PR #351)
- `-` vertex - Use `:streamRawPredict` for streaming Claude requests, while non-streaming requests continue to use `:rawPredict`. (PR #352)
- `-` vertex - Replace the retired Gemini 2.5 models in the static model list with `gemini-3.8-flash`, and update Vertex examples and tests. (PR #353)
- `-` chat - Map Claude refusals and Gemini image and language finish reasons to `StopReason::ContentFilter`, and Claude context-window and Mistral model-length stops to `StopReason::MaxTokens`, preserving the raw provider strings. These reasons previously mapped to `Other`. (PR #354)

## 2026-10-19 [v0.7.0](https://github.com/jeremychone/rust-genai/compare/v0.6.5...v0.7.0)

(see [v0.7.0 migration](docs/migration/migration-v_0_6_to_0_7.md) | [genai versions](https://crates.io/crates/genai/versions))

### API Breaking Changes

- `!` API CHANGE: `Client::new()` construction and `ClientBuilder::build()` are now fallible, returning `Result<Client>`. 
  - `Client::default()` has been removed and replaced by `Client::new() -> Result<Client>`. 
  - This eliminates internal `.expect(...)` panics during HTTP client initialization, aligning with genai's zero-panic strategy. (PR #292)
- `!` API CHANGE: `ReasoningEffort::None` is renamed to `ReasoningEffort::Zero`, avoiding confusion with `Option::None`. The canonical keyword is now `"zero"` (was `"none"`), `as_keyword()` and `Display` emit `"zero"`, and `from_keyword()` still accepts `"none"` as a backward-compatible alias.
- `!` API CHANGE: `JsonSpec::schema_with_additional_properties_false` is removed. Provider adapters now sanitize schemas as required by their target API. `JsonSchemaDialect` and `sanitize_json_schema(...)` are available for explicit schema sanitization.
- `!` API CHANGE: When serializing genai types to json, Optional fields with `None` are now omitted from JSON instead of serialized as `null`. ([migration guide](docs/migration/migration-v_0_6_to_0_7.md) | [merged PR search](https://github.com/jeremychone/rust-genai/pulls?q=is%3Apr+is%3Amerged+in%3Atitle+%22types+json+serialization+now+skip+none%22))
- `!` Cargo feature: reqwest's `system-proxy` is now the genai `system-proxy` feature, enabled by default. Builds with `default-features = false` no longer read the macOS and Windows system proxy settings unless `system-proxy` is enabled. Proxy environment variables are still honored. (PR #334)

### API Minor Changes (New Properties / Variants)

- `!` API CHANGE: `Error::HttpError` adds a `headers: Box<HeaderMap>` field carrying the response headers of failed streaming HTTP calls.
- `!` API CHANGE: `Tool` adds the public `custom_format: Option<Value>` field for provider-native freeform custom-tool formats. Downstream `Tool` struct literals must add `custom_format: None`, or preferably migrate to `Tool::new(...)` and builder methods. `Tool::with_custom_format(...)` is the new builder API.
- `!` API CHANGE: `ChatOptions` adds the public `raw_frame_sink: Option<Arc<dyn ChatFrameSink>>` field for observing raw stream frames across providers. Downstream `ChatOptions` struct literals must add `raw_frame_sink: None` or use `..Default::default()`.
- `!` API CHANGE: `ChatOptions` adds `stream_header_timeout` and `stream_read_timeout`, both `Option<std::time::Duration>`. Struct literals must add these fields or use `..Default::default()`. (PR #321)
- `+` Add `AdapterKind::ApiRoute`; exhaustive matches must handle the new variant. (PR #323)
- `+` Add `AdapterKind::Mistral`; exhaustive matches must handle the new variant. (PR #328)
- `+` Add `ClientBuilder::append_provider_config`, `ClientConfig::append_provider_config`, and `ClientConfig::provider_config` to configure per-adapter endpoint and auth targets declaratively without custom resolver closures. (PR #289)

### Behavior Refinement / Changes

- Chat:
  - `-` Preserve each tool call's thought signatures when converting `Vec<ToolCall>` into an assistant message, avoiding duplicate OpenAI Responses reasoning items and incorrect Gemini signature pairing. ([#306](https://github.com/jeremychone/rust-genai/issues/306)) (PR #307)
- Anthropic:
  - `-` Enable reasoning effort and adaptive thinking for Haiku 5+, avoiding rejected legacy `thinking.enabled` / `budget_tokens` payloads for effort-based requests. Recognize thinking as enabled by default and use a 128K default max output budget. Haiku 4.5 behavior is unchanged. (PR #329)
  - `Zero` now positively disables reasoning, whereas it previously triggered adaptive thinking.
  - Sonnet 5 sends `thinking: {"type": "disabled"}`, because thinking is on by default.
  - Other models omit `thinking` and `output_config.effort`.
  - Fable and Mythos omit `thinking`, because it is always on and cannot be explicitly disabled.
  - The Anthropic `-zero` model suffix is canonical, while `-none` remains a backward-compatible alias. Both map to `Zero` and are stripped.
  - `^` Preserve signed thinking blocks and thought signatures across streaming and non-streaming tool turns. Rebuilds thinking blocks ahead of text and tool calls, adds `ChatResponse::into_assistant_message_for_tool_use`, and safely omits unpaired thinking blocks. (PR #275)
  - `-` Map `usage.output_tokens_details.thinking_tokens` to `completion_tokens_details.reasoning_tokens` on the non-streaming path, so the thinking share of `output_tokens` reads the same way as for the OpenAI and Gemini adapters; `completion_tokens` is unchanged, since Anthropic's `output_tokens` already includes it. (PR #303)
- Gemini:
  - `-` Keep a `thoughtSignature` next to the part it arrived on. The response keeps wire order instead of hoisting every signature to the front (consecutive text parts still merge), each function call mirrors its own signature in `thought_signatures` rather than the first call carrying all of them, and on the way back a signature is embedded in the text or `functionCall` part it precedes, with `ToolCall.thought_signatures` honoured when no signature part precedes the call. Fixes a two-call turn whose second call lost its signature and whose first call carried the wrong one, and a text-plus-call turn whose signature moved onto the text. (PR #302)
  - `^` Map `ReasoningEffort::Zero` to a budget of `0`, which might be rejected by the provider on some models.
- OpenAI and Bedrock:
  - `^` Apply the `ReasoningEffort::Zero` rename to OpenAI and Bedrock adapter mappings while preserving provider-specific keyword mappings.
- Client:
  - `-` Apply `ServiceTargetResolver` when resolving adapter config in `Client::all_model_names()`. (PR #288)
- Bedrock:
  - `^` `bedrock_sigv4` now reads `AuthData` as an AWS profile name, rather than ignoring it; a shared `AuthResolver` that returns a non-profile value for every adapter now triggers a profile lookup. (PR #310)

### New Providers

- `+` **Mistral AI**: OpenAI-compatible Chat Completions adapter, default env `MISTRAL_API_KEY`, endpoint `https://api.mistral.ai/v1/` (activated on `mistral::` namespace). Supports typed `thinking` content chunks in streaming and non-streaming responses, replays assistant reasoning as a leading `thinking` chunk, and maps `ChatOptions::seed` to `random_seed`. (PR #328)
- `+` **AtlasCloud**: default env `ATLASCLOUD_API_KEY`, endpoint `https://api.atlascloud.ai/v1/` (activated on `atlascloud::` namespace) (PR #259)
- `+` **Requesty**: OpenAI-compatible gateway, default env `REQUESTY_API_KEY`, endpoint `https://router.requesty.ai/v1/` (activated on `requesty::` namespace) (PR #317)
- `+` **API Route**: OpenAI-compatible Chat Completions gateway, default env `API_ROUTE_API_KEY`, endpoint `https://global.api-route.com/v1/` (activated only on `api_route::` namespace). Unqualified model routing is unchanged. (PR #323)
- `+` **Qwen Cloud**: default env `QWEN_CLOUD_API_KEY`, endpoint `https://dashscope-intl.aliyuncs.com/compatible-mode/v1/` (activated on `qwen_cloud::` namespace)
- `+` **Kimi**: default env `KIMI_API_KEY`, endpoint `https://api.moonshot.ai/v1/` (activated on `kimi::` namespace or `kimi-` model prefix)
- `+` **OMLX**: default env `OMLX_API_KEY` (can be absent), endpoint `OMLX_ENDPOINT` (default `http://127.0.0.1:8000/v1/`), OpenAI adapter with chat template kwargs (activated on `omlx::` namespace or `omlx-` model prefix)
- `+` **Custom Adapter (`genai_{n}::`)**:
  - Generic OpenAI-compatible adapter routing for custom or self-hosted endpoints by number index `n`.
  - Configured via environment variables `GENAI_{n}_ENDPOINT` (required) and `GENAI_{n}_API_KEY` (optional).
  - Example (custom for omlx):
    - Model: `genai_1::gemma-4-12B-it-8bit`
    - Env: `GENAI_1_ENDPOINT=http://127.0.0.1:8000/v1/`
    - Env: `GENAI_1_API_KEY=secret_key` (optional)
- `+` **Gemini Interactions API (`gemini_ix::`)**: default env `GEMINI_API_KEY`, endpoint `https://generativelanguage.googleapis.com/v1beta/` (activated on `gemini_ix::` namespace) (PR #293)
  - Opt-in adapter for Google Gemini Interactions API supporting server-side conversation state (`previous_response_id` and `store`).
  - Full streaming and non-streaming support for function calling, thought signatures, media and binary inputs, and structured JSON output.
  - Exposes `genai::adapter::gemini_ix` helper types (`EnrichedEvent`, `UrlCitation`, `GroundingToolCount`) for decoding search grounding citations and server-side tool metadata via `ChatFrameSink`.
  - `+` Model names starting with `gemini-4-argon` route to the `gemini_ix` adapter by default, without a namespace.

### Additions & Fixes

- `-` ChatOptions - Allow partial deserialization without `stop_sequences`, defaulting it to an empty vector. (PR #285)
- `+` Adapter - Add `AdapterKind::all()` to enumerate built-in adapters, excluding `Custom`. (PR #286)
- `+` Error - Add `Error::status()` and `webc::Error::status()` accessors for HTTP status inspection. (PR #287)
- `+` Chat - Add `ChatFrameSink` and `ChatOptions::with_raw_frame_sink` / `with_raw_frame_fn` to observe raw stream frames across providers. (PR #290)
- `+` Chat - Add independent streaming header and raw body read timeouts via `ChatOptions::with_stream_header_timeout` / `with_stream_read_timeout`. Per-call values override client defaults independently; unset values inherit defaults, with no additional limit by default. Heartbeats and partial frames reset the read wait, including for error-body reads. These transport-only options are not serialized, existing reqwest deadlines still apply, and `webc::StreamTimeout::{Headers, Read}` identifies the timeout phase. (PR #321)
- Anthropic:
  - `!` Responses API function tools without `strict` no longer send `strict: false`, so OpenAI's default applies. Use `with_strict(false)` to keep the previous payload. (PR #333)
  - `+` Expose streaming SSE ping messages as provider-neutral `ChatStreamEvent::Heartbeat` events, allowing callers to distinguish a live long-running stream from a stall. (PR #271)
  - `+` Add prompt caching on tools via `Tool::with_cache_control`, and make request-level `ChatOptions::with_cache_control` automatically apply a cache breakpoint to the static (tools+system) prefix, which was previously ignored. `Ephemeral24h` is documented as clamped to Anthropic's max `1h` TTL.
  - `+` Support the `extra_body` `ChatOptions` field, merging extra request body fields. ([#255](https://github.com/jeremychone/rust-genai/pull/255))
  - `-` Capture streaming cache tokens from the `message_delta` fallback. (PR #258)
  - `-` Fix Anthropic streaming usage capture to treat `message_start` and `message_delta` usage as cumulative snapshots, preventing token over-counting. (PR #279)
  - `-` Fix: reuse Client WebClient for model listing. ([#249](https://github.com/jeremychone/rust-genai/pull/249))
  - `+` Sanitize JSON Schema for structured responses and strict tools. (PR #263)
  - `^` Preserve signed thinking blocks and thought signatures across streaming and non-streaming tool turns. (PR #275)
  - `-` Keep a streamed answer's tool call when `max_tokens` cuts the answer off inside a `tool_use` block. Anthropic ends such a stream with `message_delta` (`max_tokens`) and `message_stop` and never sends `content_block_stop`, so the call was dropped and the answer looked like one with no calls. The call is now captured at `message_stop` with its input as far as it got, as a string when it does not parse (an empty one when the cut came before any input); a finished answer is unchanged. (PR #340)
- OpenAI:
  - `-` Propagate Responses API streaming `error` events as `genai::Error::ChatResponse` and cleanly terminate the stream. (PR #296)
  - `-` Use the completed arguments from `response.output_item.done` for streaming `function_call` items when the delta arguments were truncated or arrived before `output_item.added`. (PR #332)
  - `-` Keep a streamed Responses answer's tool calls when it ends with `response.incomplete`, for example when `max_output_tokens` cuts it short, instead of dropping them; a cut-off call keeps its arguments as a string, since they do not parse. A completed answer is unchanged. (PR #339)
  - `+` Capture OpenRouter's `reasoning_details` (signed, encrypted and summary reasoning blocks) as `Custom` parts on the non-streaming path and echo them verbatim, in order, on assistant messages, so a multi-turn tool round trip through OpenRouter keeps the model's continuity token; `reasoning_content` is still echoed beside them. (PR #301)
  - `+` Route GPT-6 models (such as `gpt-6-astra`) to the OpenAI Responses API adapter.
  - `-` Send `max_completion_tokens` instead of `max_tokens` for `gpt-6*` models on the Chat Completions path, avoiding a 400 from OpenAI. (PR #331)
  - `+` Support OpenAI Responses freeform custom tools with grammar-constrained raw-string input. Custom tools serialize as `type: "custom"`, custom tool-call input streams incrementally, and round-trips as `custom_tool_call` / `custom_tool_call_output` items. (PR #266)
  - `^` Capture `cache_write_tokens` from prompt-cache usage and normalize it to `Usage.prompt_tokens_details.cache_creation_tokens` for Chat Completions and Responses API payloads.
  - `^` GPT-5.6 and later now use cache opt-in only. Here is how to opt in: (see [PR #260](https://github.com/jeremychone/rust-genai/pull/260))
    - Set a request-level cache intent with `ChatOptions::with_cache_control(...)` or provide a `prompt_cache_key`. OpenAI then uses `prompt_cache_options.mode = "implicit"` and manages cache placement without an invented content breakpoint.
    - Set message-level cache control to use explicit mode and place one cache breakpoint on the last eligible content block. Chat Completions supports text, image, audio, file, and refusal blocks. Responses supports input text, input image, and input file blocks.
    - Otherwise, when there is no request-level cache intent, `prompt_cache_key`, message-level cache control, or tool-level cache control, the mode is set to `"explicit"` with no breakpoint. Nothing is implicitly cached.
    - Tool-level cache control is ignored by OpenAI because the supported protocols do not provide a valid tool-definition breakpoint representation. It does not change the cache mode, fail serialization, or emit an unsupported breakpoint field.
    - Message-level cache placement is best effort. When a controlled message has no eligible content block, OpenAI omits the breakpoint and continues request serialization without failing.
    - This policy applies only to native OpenAI Chat Completions and Responses requests for GPT-5.6 and later. Older OpenAI models retain legacy cache-retention behavior, and OpenAI-compatible adapters do not receive these OpenAI-specific fields.
    - Existing normalized usage continues to expose cache reads through `cached_tokens` and cache writes through `cache_creation_tokens`.
  - `+` Sanitize JSON Schema for structured responses and strict tools. (PR #263)
- Gemini:
  - `-` Send all accumulated thought signatures with their corresponding parts on multi-turn tool calls. (PR #316)
  - `-` Count server-side built-in tool-use tokens in normalized prompt usage and allow mixing built-in and user-defined function tools. (PR #284)
  - `^` Forward JSON Schema raw via `responseJsonSchema` and `parametersJsonSchema`. (PR #257)
  - `-` Protect known model names such as `deepseek-r1-zero` from reasoning suffix stripping by using a whitelist in `from_model_name()`.
  - `-` Send each function call's id back with the call and its response, so Gemini can match calls to the same function in one turn. Calls without an id, and responses whose function name cannot be resolved, keep the previous wire shape. (PR #335)
- Bedrock:
  - `-` Wait for the ConverseStream `metadata` frame after `messageStop` before emitting `End`, preserving usage and cache-token details; finalize at EOF when metadata is absent. Streaming and non-streaming paths share usage normalization, with saturating addition when total tokens are missing. (PR #326)
  - `-` Preserve signed `reasoningText` and opaque `redactedContent` blocks in streaming and non-streaming responses and replay them ahead of assistant text and tool calls. Tool-call-only signature fallback is limited to the OpenAI publisher, avoiding replay of Claude or other providers' signatures as redacted reasoning. (PR #326)
  - `-` Detect publishers correctly for bare model IDs and geographic inference-profile prefixes. Add Bedrock OpenAI `reasoning.effort` mapping and a 16384-token default output budget; map Nova reasoning effort to `maxReasoningEffort`, omit reasoning config for `Zero`, and omit `maxTokens`, `temperature`, and `topP` for high effort. Empty `inferenceConfig` is omitted. (PR #326)
  - `^` Derive valid, unique document names within each message from binary file names, rather than naming every document `"document"`. (PR #326)
  - `-` Fix Bedrock streamer to queue and preserve frame events after `Start`, preventing dropped text deltas or tool-call chunks from the initial frame. (PR #297)
  - `-` Refresh SigV4 credentials before they expire instead of caching the first `provide_credentials()` snapshot for the life of the process, mirroring the AWS SDK identity cache (10s early refresh, 15-minute default TTL, deduplicated refreshes, jitter), so long-lived processes stop failing with signature errors. (PR #308)
  - `-` Accept `AWS_BEARER_TOKEN_BEDROCK` as a fallback for `BEDROCK_API_KEY` in the `bedrock_api` adapter, with an empty value falling through to the next candidate; an explicit `AuthData` is still used as-is. (PR #308)
  - `-` Build the `bedrock_sigv4` request URL for the region that is signed, fixing `SignatureDoesNotMatch` when the region comes from `~/.aws/config` or IMDS; user-supplied endpoints (VPC endpoint, proxy, gateway) are left untouched. (PR #308)
  - `+` Select the AWS profile per client in `bedrock_sigv4` via `AuthData` (`Key("<profile>")`, `FromEnv("<VAR>")`, or `MultiKeys({ "profile": "<name>" })`); `None` or a blank value keeps the ambient chain (`AWS_PROFILE`, else `default`). The credential cache is now per profile, each keeping its own provider, region, and credentials, refreshed before expiry; same-profile concurrent refreshes are no longer deduplicated, since the lock is not held across a fetch (one profile's slow fetch does not block another). (PR #310)
- Ollama:
  - `^` Map `prompt_eval_cached_count` to `Usage.prompt_tokens_details.cached_tokens` in streaming and non-streaming usage. (PR #318)
  - `+` Map `ChatOptions::reasoning_effort` to Ollama's top-level `think` body param: `Zero` -> `false`, `Minimal`/`Low` -> `"low"`, `Medium` -> `"medium"`, `High` -> `"high"`, `XHigh`/`Max` -> `"max"`, `Budget(_)` -> `true` (model default level); the param is omitted when unset. (PR #312)
  - `-` Emit every event-bearing field of an NDJSON line instead of only the first, so fields sharing a line (e.g., `thinking` + `content`), every tool call of a line, and every line of a web chunk are no longer dropped. Events are buffered in stream order and drained before polling the inner stream, and the queued `End` event preserves the final `done` line's events, `done_reason`, and usage captures. (PR #311)
- Cross-provider adapters:
  - `^` Move messages after tools in JSON payloads for better prompt cache utilization. (PR #262)
- `^` Dependencies - replace the unmaintained `paste` crate with `pastey`, which clears RUSTSEC-2024-0436 for `cargo audit` and `cargo deny` users. (PR #336)
- OpenTelemetry:
  - `-` Fix `otel` feature compilation, by covering the `CacheBreakpointNoEligibleContent` error variant in the `error.type` derivation (broken since v0.7.0-beta.18).
  - `-` Cover `Error::ClientBuildFail` in the `error.type` derivation, fixing `otel` compilation when `bedrock-sigv4` is enabled. (PR #310)
  - `+` Add optional OpenTelemetry GenAI semantic-convention instrumentation behind the new `otel` feature, off by default, using a pure `tracing` bridge with no extra dependencies.
    - Auto-instruments `exec_chat`, `exec_chat_stream`, and `exec_embed` as `gen_ai.*` spans, including operation, provider, request params, server address/port, usage tokens, finish reasons, response id/model, streaming time-to-first-chunk, and `error.type`. Prompt and response content capture is opt-in via `OTEL_INSTRUMENTATION_GENAI_CAPTURE_MESSAGE_CONTENT`. Adds opt-in `genai::otel` helpers for agent, workflow, and tool spans, plus the evaluation-result event. Export by wiring `tracing-opentelemetry` in the application. See `docs/otel.md` and `examples/c12-otel.rs`.

## 2026-06-06 [v0.6.5](https://github.com/jeremychone/rust-genai/compare/v0.6.4...v0.6.5)

- `-` fix: capture OpenAI stream usage tail (PR #242)

## 2026-06-01 [v0.6.4](https://github.com/jeremychone/rust-genai/compare/v0.6.3...v0.6.4)

- `+` NEW PROVIDER: MiniMax ([https://platform.minimax.io/](platform.minimax.io/)) with `MiniMax` or `minimax` prefixes, or `minimax::` namespace.
- `^` build - reqwest TLS is now selectable via cargo features: `rustls-tls` (default; rustls + aws-lc-rs + OS trust store) and `native-tls`. 
  - reqwest switches to `default-features = false` with all previously-implicit features pinned explicitly; the default (`rustls-tls`) uses the same crypto backend as before, so HTTPS keeps working out of the box. BYO crypto provider / custom CA / mTLS via `ClientBuilder::with_reqwest`. Enabling both backends at once fails fast with a `compile_error!` instead of silently picking one.
- `>` Refactored `Antrophic` adapter with `antropic_shared.rs` (internal)

## 2026-05-29 - [v0.6.3](https://github.com/jeremychone/rust-genai/compare/v0.6.2...v0.6.3)

- `^` use adaptive thinking for opus 4.7 (and above)

## 2026-05-27 - [v0.6.2](https://github.com/jeremychone/rust-genai/compare/v0.6.1...v0.6.2)

- `-` fix - openai_resp: tolerate response.completed events without `output` field (PR #236)
- `^` adapter/openai - Fix ReasoningEffort::Max mapping to 'max' keyword

## 2026-05-24 - [v0.6.1](https://github.com/jeremychone/rust-genai/compare/v0.6.0...v0.6.1)

- `^` openai shared adapter - remove OpenAI only guard on reasoning suffix
  - now all openai compatible adapters get the reasoning suffix resolved

## 2026-05-22 - [v0.6.0](https://github.com/jeremychone/rust-genai/compare/v0.5.3...v0.6.0)

- API changes:
  - `+` API NEW - `all_model_names(adapter_kind, provider_config)` - added `ProviderConfig` for model listing (endpoint/auth overrides)
  - `!` API CHANGE - `all_model_names()` - now live (with AuthResolver support)
  - `+` API NEW - New `ModelSpec` to define custom endpoint, model, ..
  - `+` API NEW - add openai resp stateful sessions — `previous_response_id`, `store`, `response_id` (PR #168)
  - `+` API NEW - Add `ContentPart::ReasoningContent` support
  - `+` API NEW - expose provider `stop_reason` in chat responses
  - `+` API NEW - add typed and normalized built-in tools, `ToolName`, `ToolConfig`, `WebSearch`, and related tool support
  - `+` API NEW - WebSearch builtin tool spport for Anthropic, OpenAI, Gemini
  - `^` API NEW - chat-level prompt cache `CacheControl` with openai prompt_cache_key Support
  - `^` API NEW - Add support for `ReasoningEffort::Max` (Anthropic) and `ReasoningEffort::XHigh` (OpenAI)
  - `^` openai - now support prompt_cache_key in `ChatOptions` (and `prompt_cache_retention` via `CacheControl`)
  - `!` openai_resp - gate `reasoning.encrypted_content` on `capture_reasoning_content`
  - `!` openai_resp - make `reasoning.summary` opt-in for `capture_reasoning_content`
  - `!` gemini - make `thinkingConfig/includeThoughts` opt-in for `capture_reasoning_content`
  - `!` groq - providers must be addressed via namespaced model (`groq::_model_name`)
  - `>` AuthData - add `None` variant
- New Providers:
    - AWS Bedrock (`bedrock_api` and `bedrock_sigv4` adapters)
    - `open_router`
    - `vertex` (with Gemini and Anthropic support)
    - `github_copilot` (GitHub Models API)
    - `opencode_go`
    - `baidu`
    - `aliyun`
    - `moonshot`
    - `aihubmix`
    - `ollama_cloud` (Ollama Cloud)
- Other additions & enhancements:
  - `!` zai - now use `zai_coding` for the plan based (not `coding` anymore)
  - `^` gemini - use provider-returned `call_id` for tool calls (PR #232)
  - `+` anthropic - add JSON schema support
  - `^` perf - enable HTTP optimizations, gzip, `TCP_NODELAY`, and HTTP/2 tuning
  - `^` ollama - implement native API support (BIG)
  - `^` openai - route GPT-5 models through the OpenAI Responses API
  - `^` openai - add request-level prompt cache support and use `instructions` for Responses API system prompts
  - `^` anthropic - add support for adaptive thinking
  - `^` anthropic - emit incremental `ToolCallChunk` events during streaming
- Others:
  - `^` docs - comprehensive update of LLM API reference, README, and migration guide for v0.6.0
  - `^` doc - sync llm api reference, spec rules, and tool spec
  - `+` tests - add yakbak Gemini streaming replay test
  - `+` tests - add yakbak HTTP record/replay integration test infrastructure
  - `>` ModelName - add `Static` and `Shared` inner support
  - `>` adapter - update `Adapter` trait with `DEFAULT_API_KEY_ENV_NAME` and update implementations
  - `>` openai - relayout adapter implementation and shared code
  - `>` examples - rename examples
  - `-` openai_resp - fix buffering of incomplete UTF-8 sequences across stream chunks
  - `-` openai - capture inline usage from `finish_reason` stream chunks
  - `-` anthropic - guard against null `tool_call` arguments in request serialization
  - `-` anthropic - implement missing prompt caching fixes, cache token capture and normalization, TTL support, and per-part cache control support
  - `-` gemini - support parallel tool calls in streaming adapter
  - `-` openai - fix streamer to emit delta content from `finish_reason` message
  - `-` gemini - fix JSON schema compatibility and usage-only stream tail handling
  - `-` openai - surface SSE error payloads in streaming
  - `-` openai - fix recursive issue on tool handling
  - `-` gemini - fix tool serialization to use `functionDeclarations` camelCase

## 2026-01-31 - [v0.5.3](https://github.com/jeremychone/rust-genai/compare/v0.5.2...v0.5.3)

- `^` error - add request payload / response body when to chat response fail
- `>` refactor captured_raw_body into client .exec_chat (prep for #137)
- `.` tracing - add traced to web-client for ai response (#132)
- `-` Fix incorrect empty output from MessageContent::joined_texts for ≥ 2 text parts (fixes #135) (#136) Co-authored-by: Ross MacLeod <rmm+github@z.odi.ac>
- `.` ChatRole - Add PartialEq / Eq (#131)

## 2026-01-27 - [v0.5.2](https://github.com/jeremychone/rust-genai/compare/v0.5.1...v0.5.2)

- `-` Does not capture body when json parse fail  (#128)
- `^` Anthropic - Add separate reasoning content and thought signature for anthropic messages api (#125)
- `-` fix - Ollama tool calls are silently swallowed in OpenAI adapter (streaming) (#124)
- `^` test - ollama - add tool tests
- `^` gemini - Include thoughts and capture thoughts are reasoning content (#121)

## 2026-01-17 - [v0.5.1](https://github.com/jeremychone/rust-genai/compare/v0.5.0...v0.5.1)

`!` `Error::WebStream` - added error field to preserve original error
`^` gemini - allow empty tool `thoughtSignature` for Gemini 3 (#115)
`-` webc - check HTTP status in `WebStream` before processing byte stream (#117)
`-` client - ensure extra headers are applied in `exec_chat` and `exec_chat_stream` (#116)
`-` openai_resp - fix assistant message content to use `output_text` (#119)

## 2026-01-09 - [v0.5.0](https://github.com/jeremychone/rust-genai/compare/v0.4.4...v0.5.0)

- `!` zai - change namespace strategy with (zai:: for default, and zai-codding:: for subscription, same Adapter)
- `+` New Adapter: bigmodel - add back bigmodel.cn and BigModel adapter (only via namespace)
- `+` MessageContent - Add from ContentPart and Binary
- `+` New Adatper: : Add MIMO model adapter (#105)
- `+` gemini adapter - impl thought signature - ThoughtSignature api update
- `^` anthropic - implemented new output_config.effort for opus-4-5 (matching ReasonningEffort)
- `^` gemini - for gemini-3, convert ReasoningEffort Low/High to the appropriate gemini thinkingLevel LOW/HIGH, fall back on budget if not gemini 3 or other effort
- `^` reasoning - add RasoningEffort::None
- `^` dependency - update to reqwest 0.13
- `^` MessageContent - add .binaries() and .into_binaries()
- `^` .size - implement .size in ContentPart and MessageContent
- `^` ContentPart - Binary from file (as base64)
- `^` binary - add constructors (from_base64, from_url, from_file)
- `-` pr-anthropic-tool-fix - #pr 114 - Anthropic ToolCalls with no parameters are not parsed correctly while streaming
- `-` Fix Gemini adapter to use responseJsonSchema (PR #111)
- `-` Fix Ollama reasoning streaming (Skip empty reasoning chunks in streaming)
- `-` Fix Fireworks default depending on streaming (#109)
- `-` Capture response body in ResponseFailedNotJson error (#103)
- `>` anthropic - Refactor streamer to use webc::EventSourceStream
- `>` adapter_openai - switched to custom webc::EventSourceStream based on WebStream
- `>` webc - remove 'reqwest-eventsource' dependency, all based in same WebStream (EventsourceStream wrapper)
- `>` ModelName - add namespace_is(..), namespace(), namespace_and_name()
- `>` binary - refactor openai to use into_url for the base64 url
- `>` content_part - refactor binary into own file

## 2025-11-14 - [v0.4.4](https://github.com/jeremychone/rust-genai/compare/v0.4.3...v0.4.4)

- `+` openai - adding support for gpt-5-pro (must be mapped to OpenaiResp adapter)
- `+` Add support for openai audio_type content part for voice agent support. ([PR #96](https://github.com/jeremychone/rust-genai/pull/96) thanks to [Vagmi Mudumbai](https://github.com/vagmi))
- `+` Add support for OpenAI `service_tier` parameter. ([PR #98](https://github.com/jeremychone/rust-genai/pull/98) thanks to [Himmelschmidt](https://github.com/Himmelschmidt))


## 2025-10-25 - [v0.4.3](https://github.com/jeremychone/rust-genai/compare/v0.4.2...v0.4.3)

- `!` Refactor ZHIPU adapter to ZAI with namespace-based endpoint routing (#95)
- `-` openai - stream tool - Fix streaming too issue (#91)
- `.` added ModelName partial eq implementations for string types (#94)
- `.` anthropic - update model name for haiku 4.5

## 2025-10-12 - [v0.4.2](https://github.com/jeremychone/rust-genai/compare/v0.4.1...v0.4.2)

- `.` test - make the common_test_chat_stop_sequences_ok more resilient
- `^` Anthropic - preserve the content order as it appears in the JSON array (#89)
- `.` Gemini - when no response, return error with finishReason and usageMetadata

## 2025-09-30 - [v0.4.1](https://github.com/jeremychone/rust-genai/compare/v0.4.0...v0.4.1)

- `^` anthropic - add reasoning support

## 2025-09-28 - [v0.4.0](https://github.com/jeremychone/rust-genai/compare/v0.3.5...v0.4.0)

Some **API Changes** - See [migration-v_0_3_to_0_4](doc/migration/migration-v_0_3_to_0_4.md)

- `+` openai - gpt-5-codex - Add support for gpt-5-codex via Responses OpenAIResp adapter 
- `!` StreamEnd - now have conent: Option<MessageContent> (but same public api)
- `!` ChatResponse - now .content: MessageContent (rather than Vec<MessageContent>). Same public interface.
- `^` chat_stream - Relax Unpin bound in from_inter_stream
- `^` chat/content_part - trim() in MIME checks, add into_binary(), and struct spacing; update work plan/history
- `!` ChatRequest::append/with_...(vec) functions  now take iterators
- `-` ChatRequests::combine_systems - keeping one empty line in between
- `-` ChatOptions - fix minimal reasoning effort (was matching to low)
- `+` openai - add verbosity parameter
- `!` ContentPart - from/new binary now have name last (since optional)
- `!` ContentPart - Now use ContentPart::Binary(Binary)
- `!` MessageContent - New structure (flatten multi-part)
- `.` gemini - update gemini-2.5-flash-lite model name
- `^` openai - add support for the -minimal suffix
- `.` test - openai - add gpt-5-mini when possible
- `.` openai - exclude the 'gpt-oss..' model to allow ollama fallback
- `>` test - refactoring to TestResult for better test error display
- `!` API CHAINGE - Now ContentPart::Binary
- `+` Added support for PDF (and file in general) for openai, anthropic, and gemini
- `^` fireworks - set the default max_tokens to 256k (won't fail if model lower)
- `.` openai streamer - check that tool_calls is not null to enter tool_calls (for together streaming)
- `.` openai streamer - add teogether for capture usage
- `*` openai streamer - make the content extraction more resilient (do not error or cannot x_take)
- `+` adapter - add together.ai adapter
- `+` adapter - add fireworks adapter
- `+` Add embeddings support (#83)
- `*` note about AuthData::RequestOverride being only for exec_chat_stream
- `.` c06-target-resolver - update model
- `!` Headers - change the API to set / override headers
- `.` groq - add models
- `-` gemini - fix -zero,low,... suffix issue
- `^` Anthropic - Add support for tool calls and thinking in the Anthropic streamer. (#80)
- `*` Add support for tool calls and thinking in the anthropic streamer.
- `.` ModelName / ... - add Hash, Eq, PartialEq
- `+` ChatOptions - Add extra headers to requests (#78)
- `+` Implement zhipu (ChatGLM) completions  (#76)
- `+` feat: add new model names to ZhipuAdapter (#77)
- `.` webc::error ResponseFailedStatus now takes headers: Box HeaderMap
- `-` fix: handle null tool calls in OpenAIRequestParts parser (#74)
- `-` fix: push empty content for sglang impl
- `-` fix: OpenAIAdapter to avoid pushing empty content after reasoning extraction (#72)
- `-` Fix OpenAIAdapter to avoid pushing empty content after reasoning extraction
- `-` trim strings too
- `!` MessageContent - Now use text() and into_text() (from text_as_str, text_into_string)
- `>` refactor capture_raw_body (from #68) - move it to ChatOptions to be able to override it by chat request
- `-` feat: support optionally capture raw response body (#68)
- `-` Extend OpenAI adapter to preserve request params (#71)
- `+` feat: support embeded tools like gemini's google search (#67)
- `-` fix: improve reasoning content extraction in OpenAIAdapter (#69)
- `-` Updated the reasoning content extraction logic to handle cases where reasoning may be present in multiple locations within the response. Enhanced error handling for the extraction process to ensure robustness.
- `-` feat: add web configuration support (#66)
- `-` Introduced web_config.rs for web-specific configurations, and updated related modules to integrate web configuration capabilities into the client builder.
- `-` gemini - fix streaming multi-content
- `!` api change - StreamEnd - Now text and tool calls content part of Vec
- `^` Anthropic - add support for ChatResponse multi content (not the stream yet)
- `^` openai - add support for ChatResponse multi content (not the stream yet)
- `!` API CHANGE - ChatResponse.tool_calls now return Vec ToolCall
- `^` ChatResponse - now implements texts(), into_texts(), first...
- `!` api change - ChatResponse.content now have content Vec MessageContent
- `-` gemini - fix wrong tool_response.content json parsing (#59)
- `-` gemini - fix: fixed partial message parsing in Gemini stream (#63)
- `.` gemini - now use x-goog-api-key header for auth
- `.` tests - serial for anthropic
- `!` nebius - remove the model name match for Adapter selection (needs to use namespace)
- `+` Model Namespace Support
- `+` add Nebius adapter (#56)
- `+` Add Tool Use Streaming Support (#58)

## 2025-05-26 - [v0.3.5](https://github.com/jeremychone/rust-genai/compare/v0.3.4...v0.3.5)

- `^` OpenAI Adapter - Update OpenAI adapter to check for tool calls if the LLM returns an empty content response ([PR #55](https://github.com/jeremychone/rust-genai/pull/55))

## 2025-05-24 - [v0.3.4](https://github.com/jeremychone/rust-genai/compare/v0.3.3...v0.3.4)

- `^` Anthropic - update the default max_tokens for the models, including claude-*-4
- `-` Anthropic - fix the way prompt_tokens and cache_..._tokens are computed to match the normalized OpenAI Way

## 2025-05-20 - [v0.3.3](https://github.com/jeremychone/rust-genai/compare/v0.3.2...v0.3.3)

- `-` gemini - fix cache computation (cachedContentTokenCount is included in promptTokenCount, as openai)
- `^` xai - Fix/normalize xAI grok-3-beta API issue that does not compute completion_tokens the OpenAI way when reasonning_tokens
- `.` test - updated xai test to use grok-3-mini-beta (and grok-3-beta for streaming)

## 2025-05-14 - [v0.3.2](https://github.com/jeremychone/rust-genai/compare/v0.3.1...v0.3.2)

- `^` error - implement proper display for error variants

## 2025-05-10 - [v0.3.1](https://github.com/jeremychone/rust-genai/compare/v0.3.0...v0.3.1)

- `^` gemini - usage - add capture/normalize cached tokens usage (need futher validation, but should work)
- `-` xai - fix streaming usage capture (now same as openai), and list models

## 2025-05-08 - [v0.3.0](https://github.com/jeremychone/rust-genai/compare/v0.2.4...v0.3.0)

- `+` gemini - reasoning effort - thinking budget - Added `ReasoningEffort::Budget(num)` variant. 
  -  Minor API Update - Now `ReasoningEffort` has a new vairant `Budget`
- `+` gemini - reasoning effort - added `-zero`, `-low`, `-medium`, and `-high` suffixes, and also mapped the other variants to the correct budget when present.
- `^` ModelIden - added `from_name(new_name`) and `from_option_name(Option name)`
- `!` ModelIden - Minor API Change - deprecation of `with_name_or_clone` (use `from_optional_name`)

## 2025-05-07 - [v0.2.4](https://github.com/jeremychone/rust-genai/compare/v0.2.3...v0.2.4)

- `^` openai usage - (change) Now details properties None when 0, and usage.compact_details() to set details to None when empty.
- `.` gemini - remove wrongly assign accepted_prediction_tokens

## 2025-04-26 - [v0.2.3](https://github.com/jeremychone/rust-genai/compare/v0.2.2...v0.2.3)

- `-` gemini - fix computation of completion_tokens/reasoning_tokens to match OpenAI API way

## 2025-04-19 - [v0.2.2](https://github.com/jeremychone/rust-genai/compare/v0.2.1...v0.2.2)

- `^` gemini 2.5* - Added support for completion_tokens_details.reasoning_tokens
- `.` xai - update model list with grok-3-..

## 2025-04-16 - [v0.2.1](https://github.com/jeremychone/rust-genai/compare/v0.2.0...v0.2.1)

- `-` fix openai adapter to accept `o4-mini`, my matching all model names starting `o1`, `o3` and `o4` to OpenAI Adapter. 

## 2025-04-16 - [v0.2.0](https://github.com/jeremychone/rust-genai/compare/v0.2.0-rc.5...v0.2.0)

- `.` Update version to `0.2.0`

## 2025-04-06 - [v0.2.0-rc.5](https://github.com/jeremychone/rust-genai/compare/v0.2.0-rc.2...v0.2.0-rc.5)

- `!` **API-CHANGE** - Now `client.resolve_service_target(model)` is ASYNC, so, `client.resolve_service_target(model).await`
- `^` `AuthResolver` - Now allow async resolver function/closure (Fn) as well as sync ones
- `^` `ServiceTargetResolver` - Now allow async resolver function/closure (Fn) as well as sync ones
- Now `edition = 2024`

## 2025-03-29 - [v0.2.0-rc.2](https://github.com/jeremychone/rust-genai/compare/v0.2.0-rc.1...v0.2.0-rc.2)

- `+` Add `ChatResponse.provider_model_iden` – This will be the model returned by the provider, or a clone of the one sent if the provider does not return it or if it doesn't match.

## 2025-03-09 - [v0.2.0-rc.1](https://github.com/jeremychone/rust-genai/compare/v0.1.23...v0.2.0-rc.1)

- `+` Anthropic - Support for `cache_control` at the message level
- **API-CHANGES**
  - `chat::MetaUsage` has been renamed to `chat::Usage`
  - `Usage.input_tokens` to `Usage.prompt_tokens` 
  - `Usage.prompt_tokens` to `Usage.completion_tokens`
  - `ChatMessage` now takes an additional property, `options: MessageOptions` with and optional `cache_control` (`CacheControl::Ephemeral`)
  	- This is for the now supported Anthropic caching scheme (which can save 90% on input tokens).
  	- Should be relative transparent when use `ChatMessage::user...` and such. 
  	- Unused on OpenAI APIs/Adapters as it supports it transparently.
  	- Google/Gemini caching is not supported at this point, as it is a totally different scheme (requiring a separate request).

## 2025-02-25 - [v0.1.23](https://github.com/jeremychone/rust-genai/compare/v0.1.22...v0.1.23)

- `-` Anthropic - ensure `claude-3-7-sonnet-latest` uses the 8k max_tokens (revert the logic, only '3-opus' and '3-haiku' get the 4k max_tokens)
  - NOTE: I wish Anthropic max_tokens were optional, and they would take the max by default.

## 2025-02-22 - [v0.1.22](https://github.com/jeremychone/rust-genai/compare/v0.1.21...v0.1.22)

- `+` Tool - Add support Gemini for tool calls and responses (thanks to - [@GustavoWidman](https://github.com/GustavoWidman) - [PR #41](https://github.com/jeremychone/rust-genai/pull/41))
- `*` reqwest - Use rustls-tls now (can add feature later if needed) 
- `.` tokio - narrow tokio features 


## 2025-02-04 - [v0.1.21](https://github.com/jeremychone/rust-genai/compare/v0.1.20...v0.1.21)

- `-` usage - make the details properties public

## 2025-02-03 - [v0.1.20](https://github.com/jeremychone/rust-genai/compare/v0.1.19...v0.1.20)

- `+` `reasoning_content` normalization
  - `deepseek-reasoner` (DeepSeekR1) from response `reasoning_content`
  - For #Ollama/@GroqInc with `ChatOptions` `normalize_reasoning_content: true`, `reasoning_content` will be populated from the `<string>` content.

- `^` `deepseek-reasoner` (DeepSeekR1) support for stream reasoning content.
  - With `ChatOptions` `capture_reasoning_content` to capture/concatenate reasoning chunk stream events.

- `+` **o3mini** with `reasoning_effort` low/medium/high, and `o3-mini-low` (medium/high) model aliases with corresponding reasoning effort.

- `!` API CHANGE (minor) - normalize to `usage.prompt_tokens` `usage.completion_tokens`
  - `usage.prompt_tokens` replaces `usage.input_tokens` and `usage.completion_tokens` replaces `usage.output_tokens`
  - Both `.input_tokens` and `.output_tokens` are still present in `MetaUsage` (though they do not get serialized to JSON)

- `+` Added support for `usage.prompt_tokens_details` and `usage.completion_tokens_details`


## 2025-01-27 - [v0.1.19](https://github.com/jeremychone/rust-genai/compare/v0.1.18...v0.1.19)

- `^` groq - add deepseek-r1-distill-llama-70b to default models

## 2025-01-21 - [v0.1.18](https://github.com/jeremychone/rust-genai/compare/v0.1.17...v0.1.18)

- `^` ollama - add deepseek support (by making deepseek.com model names fixed for now)
  - for now `deepseek-chat`, `deepseek-reasoning`
- `.` groq - Update groq model names
- `.` fix links to c03 examples (#37)
- `-` Fix AdapterKind::as_lower_str for deepseek

## 2025-01-06 - [v0.1.17](https://github.com/jeremychone/rust-genai/compare/v0.1.16...v0.1.17)

- `+` AI Provider - Added DeepSeek

## 2025-01-02 - [v0.1.16](https://github.com/jeremychone/rust-genai/compare/v0.1.15...v0.1.16)

- `.` MessageContent::text_into_string/str return None when Parts (to avoid leak)
- `^` Image support - Add Test, Image update, API Update (constructors, ImageSource variants with data)
- `+` Image Support - Initial (Thanks to [@AdamStrojek](https://github.com/AdamStrojek))
  - For OpenAI, Gemini, Anthropic. (Only OpenAI supports URL images, others require base64)

## 2024-12-08 - [v0.1.15](https://github.com/jeremychone/rust-genai/compare/v0.1.14...v0.1.15)

- `+` add back AdapterKind::default_key_env_name

## 2024-12-08 - `0.1.14`

- `+` adapter - xAI adapter
- `+` **ServiceTargetResolver** added (support for **custom endpoint**) (checkout [examples/c06-starget-resolver.rs](examples/c06-target-resolver.rs))
- `.` ollama - now use openai v1 api to list models
- `.` test - add test for Client::all_model_names
- `*` major internal refactor

## 2024-12-07 - `0.1.13`

- `.` ollama - removed workaround for multi-system lack of support (for old ollama)
- `+` add stop_sequences support cohere
- `+` stop_sequences - for openai, ollama, groq, gemini, cochere
- `+` stop_sequences - for anthropic (thanks [@semtexzv](https://github.com/semtexzv))

## 2024-11-18 - `0.1.12`

- `.` minor update on llms model names
- `^` ChatRole - impl Display
- `^` ChatReqeuust - added from_messages, and append_messages

## 2024-11-04 - `0.1.11`

- `^` anthropic - updated the default max_token to the max for given the model (i.e. 3-5 will be 8k)
- `+` tool - First pass at adding Function Calling for OpenAI and Anthropic (rel #24)
  - **NOTE**: The tool is still work in progress, but this should be a good first start. 
- `.` update version to 0.1.11-WIP

## 2024-10-05 - `0.1.10`

(minor release)

- `^` ChatRequest - add `ChatReqeust::from_user(...)`
- `.` openai - add o1-preview, o1-mini to openai list
- `.` update groq models (llama 3.2)
- `.` Added .github with Github Bug Report template (#26)
- `.` minor readme update to avoid browser issue to scroll down to video section


## 2024-09-18 - `0.1.9`

- `^` AdapterKind - expose default_key_env_name
- `.` openai - add 'o1-' model prefix to point to OpenAI Adapter
- `.` comments proofing (using genai with custom devai script)
- `.` #23 - add documentation
- `.` fix printer comment
- `.` updated to v0.1.9-wip

## 2024-09-06 - `0.1.8`

- `.` printer - now uses printer::Error (rather than box dyn) (rel #21)
- `+` **NEW** - **structured output** - for gemini & OpenAI
  - Behind the scene:
    - <a style="display: inline-block;transform: translateY(4px);"  href="https://www.youtube.com/watch?v=GdFsqLJ1_pE&list=PL7r-PXl6ZPcBcLsBdBABOFUuLziNyigqj"><img alt="Static Badge" src="https://img.shields.io/badge/YouTube-Video?style=flat&logo=youtube&color=%23ff0000"></a> Adding **Gemini** Structured Output (vid-0060)
    - <a style="display: inline-block;transform: translateY(4px);"  href="https://www.youtube.com/watch?v=FpoNbQMhAH8&list=PL7r-PXl6ZPcBcLsBdBABOFUuLziNyigqj"><img alt="Static Badge" src="https://img.shields.io/badge/YouTube-Video?style=flat&logo=youtube&color=%23ff0000"></a> Adding **OpenAI** Structured Output (vid-0059)
- `!` **soft deprecation (for now)** use `ChatResponseFormat::JsonMode` (was `ChatOptions::json_mode` flag) 
- `*` Make most public types `De/Serializable`
- `.` openai - fix chatgpt prefix. Update current model lists
- `.` add json test for anthropic
- `.` makes `webc::Error` public (relates to: #12)

## 2024-08-14 - `0.1.7`

- `+` Added ModelMapper scheme (client_builder::with_model_mapper_fn)
  - <a style="display: inline-block;transform: translateY(4px);"  href="https://www.youtube.com/watch?v=5Enfcwrl7pE&list=PL7r-PXl6ZPcBcLsBdBABOFUuLziNyigqj"><img alt="Static Badge" src="https://img.shields.io/badge/YouTube-Video?style=flat&logo=youtube&color=%23ff0000"></a> - genai ModelMapper code demo (v0.1.7)
- `!` **API CHANGE** Removed `AdapterKindResolver` (should use ModelMapper) (see [examples/c03-mapper.rs](examples/c03-mapper.rs))
- `!` **API CHANGE** Renamed `ModelInfo` to `ModelIden`
- `!` **API CHANGE** `AuthResolver` - Refactor AuthResolver Scheme/API (see [examples/c02-auth.rs](examples/c02-auth.rs))
- `!` **API CHANGE** completely remove `AdapterConfig` (see `AuthResolver`)
- `.` test groq - switch to llama3-groq-8b-8192-tool-use-preview for testing to have the test_chat_json work as expected
- `^` chore: make stream is send
- `.` test - `ChatOptions` - add tests for temperature
- `.` A typo in adapters for OpenAI makes the temperature chat option unusable.
- `.` unit test - first value_ext insert

## 2024-07-26 - `0.1.6`

- `+` ChatOption Add json mode for openai type models
- `.` groq - added the Llama 3.1 previews, and grog-..-tool-use.. to the groq model list names
- `!` now `chat::printer::print_chat_stream` (was `utils::print_chat_stream`)
- `!` Now `ChatOptions` (was `ChatRequestOptions`) ! Remove `client_builder.with_default_chat_request_options` (available with `client_builder.with_chat_options`)
- `.` readme - add youtube videos doc

## 2024-07-21 - `0.1.5`

- `!` **API CHANGE** now ClientBuilder::insert_adapter_config (was with_adapter_config)
- `.` code clean

## 2024-07-19 - `0.1.4`

- `!` **API CHANGE** - refactor Error 
  - With new `ModelInfo` 
  - Back to `genai::Error` (`adapter::Error` was wrongly exposing internal responsibility)
- `.` update tests and examples from 'gpt-3.5-turbo' to 'gpt-4o-mini'
- `-` Fix naming `ClientConfig::with_adapter_kind_resolver` (was wrongly `...auth_resolver`)
- `*` refactor code layout, internal Adapter calls to use ModelInfo 
- `+` Add ModelName and ModelInfo types for better efficient request/error context 
- `!` **API CHANGE** - now `Client::resolve_model_info(model)` (was `Client::resolve_adapter_kind(mode)`)
- `^` `ChatRequest` - add `ChatRequest::from_system`
- `.` updated provider supported list

## 2024-07-18 - `0.1.3`

- `^` **openai** - added `gpt-4o-mini` and switched all openai examples/tests to it
- `!` **API CHANGE** - New `MessageContent` type for `ChatMessage.content`, `ChatResponse.content`, and `StreamEnd.captured_content` (only ::Text variant for now).
  - This is in preparation for multimodal support
- `!` **API CHANGE** - (should be minor, as `Into` implemented) - `ChatMessage` now takes `MessageContent` with only `::Text(String)` variant for now.
- `!` **API CHANGE** - Error refactor - added `genai::adapter::Error` and `genai::resolver::Error`, and updated `genai::Error` with appropriate `Froms`
- `+` **Added token usage** for ALL adapters/providers - `ChatResponse.usage` and `ChatRequestOption` `.capture_usage`/`.capture_content` (for streaming) support for all Adapters (see note in Readme for Ollama for streaming)
- `!` **API CHANGE**: `ClientConfig::with_chat_request_options` (was `with_default_chat_request_options`)
- `!` **API CHANGE**: `PrintChatStreamOptions::from_print_events` (was `from_stream_events`)
- `^` `AdapterKind` - added `as_str` and `as_lower_str`
- `^` `ChatRequest` - added `.iter_systems()` and `.combine_systems()` (includes eventual `chat_req.system` as part of the system messages)
- `!` **API CHANGE**: `Client::all_model_names(..)` (was `Client::list_models(..)`)
- `^` **groq** - add gemma2-9b-it to the list of Groq models
- `!` **API CHANGE**: `genai::Client` (was `genai::client::Client`, same for `ClientBuilder` `ClientConfig`)
- `-` **groq** - remove groq whisper model from list_models as it is not a chat completion model
- `^` **ollama** - implement live list_models for ollama
- `!` Makes AdapterDispatcher crate only (should be internal only)

## 2024-07-08 - `0.1.2`

- `+` `ChatRequestOptions` - added `temperature`, `max_tokens`, `top_p` for all adapters (see readme for property mapping). 
- `!` `SyncAdapterKindResolverFn` - Change signature to return Result<Option<AdapterKind>> (rather than Result<AdapterKind>)
- `.` made public `client.resolve_adapter_kind(model)`
- `+` implement groq completions

## 2024-06-12 - `0.1.1`

- `-` gemini - proper stream message error handling

## 2024-06-11 - `0.1.0`

- `.` print_chat_stream - minor refactor to ensure flush

## 2024-06-10 - `0.0.14`

- `-` ollama - improve Ollama Adapter to support multi system messages
- `-` gemini - fix adapter to set "systemInstruction" (Supported in v1beta)

## 2024-06-10 - `0.0.13`

- `+` Added AdapterKindResolver
- `-` Adapter::list_models api impl and change
- `^` chat_printer - added PrintChatStreamOptions with print_events
