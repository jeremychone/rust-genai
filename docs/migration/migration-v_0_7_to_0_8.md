# Migration Guide: v0.7.x to v0.8.0

[PR #403](https://github.com/jeremychone/rust-genai/pull/403) removes four `ChatOptions` capture fields and setters. Update builder calls and struct literals.

## Non-exhaustive public types

`AdapterKind` and `ChatResponse` are now marked `#[non_exhaustive]`. This is a source-breaking change for downstream crates:

- `AdapterKind` matches must include a wildcard (`_`) arm.

- `ChatResponse` can no longer be constructed with a struct literal. Use `ChatResponse::new(model_iden, provider_model_iden)`, which initializes the other fields to their defaults, then assign public fields such as `content` and `usage` as needed.

- `Error` is now non-exhaustive, so matches in downstream crates must include a wildcard arm to handle future error variants.

## stream_accumulation and new include_... (away from capture_)

- `stream_accumulation` is now used to tell the response to capture data during streaming

- Now, during normal execution (not streaming), data is captured if the provider sends it.

- To explicitly ask a provider to send something back, use `include_...`

So,

- Use `with_stream_accumulation(true)` rather than `with_capture_content(true)`, `with_capture_tool_calls(true)`, or `with_capture_reasoning_content(true)`
  - You can pass an enum as well

- Also use `with_include_reasoning(true)` if the provider requires an explicit request for reasoning.

- Remove `with_capture_usage(true)`. Usage is recorded whenever the provider sends it.

  - Use `with_include_usage(true)` if the provider requires an explicit request for usage, as OpenAI Chat Completions does.

Accumulation is off by default. `true` collects text, reasoning, thought signatures, and tool calls in `StreamEnd` without changing live events; an explicit per-call `false` overrides the client default. The `include_*` options request data without enabling accumulation. `with_capture_raw_body(...)` is unchanged.

## Response metadata

`StreamEnd` records usage, stop reason, and response ID whenever supplied. HTTP response headers are captured independently of accumulation, with no opt-out. Use `Headers::get("x-request-id")` for case-insensitive lookup, and redact sensitive headers before logging or persisting results.

In struct literals, add `response_headers: None` to `ChatResponse` and `captured_response_headers: None` to `StreamEnd` when no headers are available. Older serialized responses still deserialize.

For constructing responses, especially in mocks, use `ChatResponse::new(model_iden, provider_model_iden)` to initialize defaults, then assign `content` and `usage` as needed.

## Bedrock reasoning effort and output limits

These changes apply to Converse and ConverseStream with both API-key and SigV4 authentication.

- **Reasoning effort:** A model ID such as `bedrock_api::us.anthropic.claude-opus-5-5-xhigh` now sends `us.anthropic.claude-opus-5-5` to Bedrock. Effort resolves in this order: per-call option, client default, then model-name suffix. Numeric suffixes are not budget shorthand.

- **Output limits:** If `max_tokens` is unset, `amazon.*` and OpenAI models on Bedrock now use the model's default output limit instead of the adapter's previous 5,000- and 16,384-token defaults, respectively. The model default may be lower than its maximum. Anthropic model-specific defaults are unchanged.

- **Preserving the previous limits:** Set `ChatOptions::with_max_tokens(5_000)` for `amazon.*` models or `ChatOptions::with_max_tokens(16_384)` for OpenAI models, where supported. Per-call options override client defaults. Nova still omits `maxTokens`, `temperature`, and `topP` at high reasoning effort, including when that effort comes from a suffix.

## OpenAI Responses stream termination

A Responses stream that closes without a terminal event now ends with `Error::StreamParse` ("stream ended before a terminal event ...") instead of a normal `End`, so a cut answer no longer looks complete. An unreadable `response.failed` frame ends with an error too.

- `[DONE]`, sent by some Responses-compatible endpoints, still ends cleanly.
- An unreadable `response.completed` or `response.incomplete` frame still keeps the text and streamed tool calls gathered so far and ends cleanly.
- A transport or HTTP error now ends the stream, so a later poll no longer adds a second, misleading terminal-event error.

Handle the error where a streamed answer may be cut off.

## Reasoning off on Anthropic and Bedrock

`ReasoningEffort::Zero` now sends each Claude model the `thinking` opt-out it accepts, instead of a `disabled` value that some models reject with a 400. This applies to the Anthropic adapter and to Converse on Bedrock.

- Opus 5, Sonnet 5 and Haiku 5.5 take `{"type": "disabled"}`.
- Sonnet 5.5 takes `{"type": "between_tools"}`, so it still thinks between tool calls.
- Opus 5.5, Fable and Mythos, and any release newer than each family's newest table entry, omit `thinking` and send `output_config.effort: "low"`; they cannot turn thinking off, and `low` is their cheapest level.

Use any non-`Zero` effort to keep reasoning on.
