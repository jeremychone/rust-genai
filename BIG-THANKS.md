# Big Thanks to

A huge thank you to all the contributors. The `genai` crate is so lucky, we only get 100% PR gold and 0% PR slop.

_If I forgot your PR, feel free to submit a PR_

## v0.8.0 (in Alpha release)

- [VimalDharshan](https://github.com/VimalDharshan)
  - [#422](https://github.com/jeremychone/rust-genai/pull/422) fix(openai_resp): end a stream with an error when it has no readable terminal event
  - [#421](https://github.com/jeremychone/rust-genai/pull/421) fix(opencode_go): send x-opencode-session header on chat requests
  - [#420](https://github.com/jeremychone/rust-genai/pull/420) feat(openai): allow keyless OpenAI-compatible endpoints with AuthData::None
- [sachinkrgarg](https://github.com/sachinkrgarg)
  - [#433](https://github.com/jeremychone/rust-genai/pull/433) feat(adapter): add Atlara OpenAI-compatible adapter
- [v3rysp3d](https://github.com/v3rysp3d)
  - [#427](https://github.com/jeremychone/rust-genai/pull/427) fix(bedrock): sign the port in the SigV4 host header
- [regimen9u](https://github.com/regimen9u)
  - [#423](https://github.com/jeremychone/rust-genai/pull/423) feat(adapter): add Impact Relay OpenAI-compatible adapter
- [1AbdullahButt](https://github.com/1AbdullahButt)
  - [#419](https://github.com/jeremychone/rust-genai/pull/419) fix(ollama): send each tool response as its own tool message
- [aldiyen](https://github.com/aldiyen)
  - [#416](https://github.com/jeremychone/rust-genai/pull/416) fix(anthropic): send each model the thinking opt-out it accepts for ReasoningEffort::Zero
- [ropoctl](https://github.com/ropoctl)
  - [#403](https://github.com/jeremychone/rust-genai/pull/403) feat(chat): separate stream accumulation from provider opt-ins, and retain response metadata automatically

## v0.7.7 

- [vdavid](https://github.com/vdavid)
  - [#408](https://github.com/jeremychone/rust-genai/pull/408) fix(webc): keep an SSE event when a `\r\n` is split across two chunks
  - [#407](https://github.com/jeremychone/rust-genai/pull/407) webc: mark a not-SSE body cut at 4 KiB as `[truncated]`, and report the boxed error in `Error::WebStream`
- [aldiyen](https://github.com/aldiyen)
  - [#414](https://github.com/jeremychone/rust-genai/pull/414) fix(vertex): strip the reasoning-effort suffix from the Claude rawPredict URL
- [wouterdebie](https://github.com/wouterdebie)
  - [#412](https://github.com/jeremychone/rust-genai/pull/412) fix(openai): honor a cache breakpoint on a tool result
- [danruif](https://github.com/danruif)
  - [#409](https://github.com/jeremychone/rust-genai/pull/409) feat(adapter): add Morse OpenAI-compatible adapter

## v0.7.6 

- [vdavid](https://github.com/vdavid)
  - [#406](https://github.com/jeremychone/rust-genai/pull/406) fix(webc): error on a streamed response whose body is not SSE
- [knowhycodata](https://github.com/knowhycodata)
  - [#405](https://github.com/jeremychone/rust-genai/pull/405) feat(adapter): add LLMTR OpenAI-compatible provider
- [vagmi](https://github.com/vagmi)
  - [#395](https://github.com/jeremychone/rust-genai/pull/395) fix(gemini): keep server-side tool parts and replay them in order with their own signatures when built-in tools are mixed with function calls
- [Mattbusel](https://github.com/Mattbusel)
  - #393 - fix(example): c14-cost-cap with better price compute


## v0.7.5

- [pcbeingused333](https://github.com/pcbeingused333)
  - [#389](https://github.com/jeremychone/rust-genai/pull/389) fix(bedrock): send tool_choice in Converse toolConfig
  - [#388](https://github.com/jeremychone/rust-genai/pull/388) fix(ollama_cloud): send reasoning_effort as think
  - [#386](https://github.com/jeremychone/rust-genai/pull/386) fix(openai): omit temperature/top_p/stop for reasoning models
  - [#385](https://github.com/jeremychone/rust-genai/pull/385) fix(cohere): send ChatOptions seed in the v1 chat payload
  - [#384](https://github.com/jeremychone/rust-genai/pull/384) fix(bedrock): omit temperature/topP for Anthropic models without sampling support
- [PSA-Team-source](https://github.com/PSA-Team-source)
  - [#379](https://github.com/jeremychone/rust-genai/pull/379) feat(adapter): add UberLLM OpenAI-compatible adapter

## v0.7.4

- [pcbeingused333](https://github.com/pcbeingused333)
  - [#380](https://github.com/jeremychone/rust-genai/pull/380) fix(model_name): deserialize what Serialize produces
  - [#381](https://github.com/jeremychone/rust-genai/pull/381) fix(embed): preserve client raw body capture with request options
- [ropoctl](https://github.com/ropoctl)
  - [#382](https://github.com/jeremychone/rust-genai/pull/382) fix(openai_resp, anthropic): capture reasoning on output_item.done/incomplete and unsigned thinking

## v0.7.3

- [pcbeingused333](https://github.com/pcbeingused333)
  - [#372](https://github.com/jeremychone/rust-genai/pull/372) fix(openai): keep streamed tool calls whose deltas omit index
  - [#371](https://github.com/jeremychone/rust-genai/pull/371) fix(anthropic): omit sampling params on models that reject them
  - [#370](https://github.com/jeremychone/rust-genai/pull/370) fix(openai_resp): do not send stop or seed, the Responses API rejects them
  - [#368](https://github.com/jeremychone/rust-genai/pull/368) fix(openai): decode base64 embeddings
  - [#366](https://github.com/jeremychone/rust-genai/pull/366) fix(vertex): send tool_choice, reasoning effort, response format and extra_body to Claude
  - [#365](https://github.com/jeremychone/rust-genai/pull/365) fix(anthropic): capture streamed thinking tokens as reasoning_tokens
  - [#364](https://github.com/jeremychone/rust-genai/pull/364) fix(gemini): capture streamed reasoning with capture_reasoning_content and keep every thought part
  - [#362](https://github.com/jeremychone/rust-genai/pull/362) fix(ollama): send a JSON-schema response format as Ollama's format param
  - [#357](https://github.com/jeremychone/rust-genai/pull/357) fix(bedrock): count cache tokens in prompt_tokens
  - [#356](https://github.com/jeremychone/rust-genai/pull/356) fix(cohere): list the current chat models in all_model_names
- [vagmi](https://github.com/vagmi)
  - [#359](https://github.com/jeremychone/rust-genai/pull/359) fix(bedrock): support Anthropic adaptive thinking and parallel tool calls in Converse
- [vdavid](https://github.com/vdavid)
  - [#360](https://github.com/jeremychone/rust-genai/pull/360) fix(openai): keep OpenRouter's streamed reasoning_details
- [wouterdebie](https://github.com/wouterdebie)
  - [#373](https://github.com/jeremychone/rust-genai/pull/373) gemini - a thinking level and the stand-in thought signature for Gemini 4 and later, not only Gemini 3
- [ropoctl](https://github.com/ropoctl)
  - [#374](https://github.com/jeremychone/rust-genai/pull/374) test: replay provider regressions merged after #348
- [nicho810](https://github.com/nicho810)
  - [#375](https://github.com/jeremychone/rust-genai/pull/375) + Add cheapaimodel OpenAI-compatible adapter

## v0.7.1..v0.7.2

- [pcbeingused333](https://github.com/pcbeingused333)
  - [#354](https://github.com/jeremychone/rust-genai/pull/354) fix(chat): map refusals and context-window stops
  - [#353](https://github.com/jeremychone/rust-genai/pull/353) fix(vertex): replace retired Gemini models in the model list
  - [#352](https://github.com/jeremychone/rust-genai/pull/352) fix(vertex): stream Claude through streamRawPredict
  - [#351](https://github.com/jeremychone/rust-genai/pull/351) fix(cohere): send chat history entries with the message field
- [ropoctl](https://github.com/ropoctl)
  - [#343](https://github.com/jeremychone/rust-genai/pull/343) fix(anthropic): resolve default max_tokens for Claude Opus 4.6, 4.7, and 4.8
  - [#344](https://github.com/jeremychone/rust-genai/pull/344) fix(openai_resp): capture non-streaming reasoning and deduplicate mirrored thought signatures
  - [#345](https://github.com/jeremychone/rust-genai/pull/345) fix(gemini): forward seed and extra_body options and omit empty reasoning_content
  - [#346](https://github.com/jeremychone/rust-genai/pull/346) fix(client): apply RequestOverride and default/extra headers in exec_embed
- [mrhy7176](https://github.com/mrhy7176)
  - [#355](https://github.com/jeremychone/rust-genai/pull/355) feat(adapter): add CloudGPU OpenAI-compatible adapter
- [heydryft](https://github.com/heydryft)
  - [#350](https://github.com/jeremychone/rust-genai/pull/350) feat(adapter): add Runcrate OpenAI-compatible adapter
- [Mattbusel](https://github.com/Mattbusel)
  - [#347](https://github.com/jeremychone/rust-genai/pull/347) fix(openai): keep every piece of a stream chunk
- [wouterdebie](https://github.com/wouterdebie)
  - [#342](https://github.com/jeremychone/rust-genai/pull/342) fix(anthropic): keep a stream's redacted thinking, and send thinking blocks back in their order

## v0.7.0

- [ropoctl](https://github.com/ropoctl)
  - [#289](https://github.com/jeremychone/rust-genai/pull/289) feat(client): ClientBuilder::append_provider_config for per-adapter endpoint/auth
  - [#288](https://github.com/jeremychone/rust-genai/pull/288) fix(client): apply ServiceTargetResolver when resolving adapter config
  - [#287](https://github.com/jeremychone/rust-genai/pull/287) error: `Error::status()` accessor
  - [#286](https://github.com/jeremychone/rust-genai/pull/286) adapter: `AdapterKind::all()` to enumerate the built-in adapters
  - [#285](https://github.com/jeremychone/rust-genai/pull/285) fix(chat): default `ChatOptions.stop_sequences` for partial deserialization
  - [#275](https://github.com/jeremychone/rust-genai/pull/275) fix(anthropic): preserve signed thinking across tool turns
  - [#266](https://github.com/jeremychone/rust-genai/pull/266) feat(openai_resp): freeform custom tools with grammar-constrained input
  - [#263](https://github.com/jeremychone/rust-genai/pull/263) feat(schema): sanitize JSON Schema per adapter
  - [#257](https://github.com/jeremychone/rust-genai/pull/257) feat(gemini): forward JSON Schema raw via responseJsonSchema / parametersJsonSchema
  - [#255](https://github.com/jeremychone/rust-genai/pull/255) anthropic: merge extra request body fields
  - [#254](https://github.com/jeremychone/rust-genai/pull/254) anthropic: pass custom content parts through
- [coaoac](https://github.com/coaoac)
  - [#329](https://github.com/jeremychone/rust-genai/pull/329) fix(anthropic): Haiku 5 supports effort and adaptive thinking
  - [#268](https://github.com/jeremychone/rust-genai/pull/268) fix(anthropic): correct reasoning routing for current model names
  - [#247](https://github.com/jeremychone/rust-genai/pull/247) feat(anthropic): support fine-grained tool streaming (eager_input_streaming)
  - [#253](https://github.com/jeremychone/rust-genai/pull/253) fix: ReasoningEffort::Zero (rename from ::None) disables reasoning on Anthropic (#251)
- [wouterdebie](https://github.com/wouterdebie)
  - [#340](https://github.com/jeremychone/rust-genai/pull/340) fix(anthropic): keep a streamed tool call cut off by max_tokens
  - [#339](https://github.com/jeremychone/rust-genai/pull/339) fix(openai_resp): keep a stream's tool calls when the response is incomplete
  - [#336](https://github.com/jeremychone/rust-genai/pull/336) deps: replace paste with pastey
  - [#335](https://github.com/jeremychone/rust-genai/pull/335) fix(gemini): send function call ids back with the call and its response
  - [#334](https://github.com/jeremychone/rust-genai/pull/334) cargo: make reqwest system-proxy a genai feature (on by default)
  - [#333](https://github.com/jeremychone/rust-genai/pull/333) fix(openai_resp): send function tool strict only when set
- [vagmi](https://github.com/vagmi)
  - [#328](https://github.com/jeremychone/rust-genai/pull/328) feat(adapter): add Mistral AI with thinking-content replay and random_seed mapping
  - [#326](https://github.com/jeremychone/rust-genai/pull/326) fix(bedrock): preserve streaming usage and reasoning blocks, detect publishers, refine reasoning mappings and document names
  - [#316](https://github.com/jeremychone/rust-genai/pull/316) fix(gemini): send all previous thought signatures on multi-turn tool calls
  - [#293](https://github.com/jeremychone/rust-genai/pull/293) feat(adapter): Gemini Interactions API adapter (`gemini_ix::`)
  - [#290](https://github.com/jeremychone/rust-genai/pull/290) feat(chat): stream frame observation via ChatFrameSink
  - [#284](https://github.com/jeremychone/rust-genai/pull/284) fix(gemini): count built-in tool prompt tokens and allow mixed tools
- [bricef](https://github.com/bricef)
  - [#303](https://github.com/jeremychone/rust-genai/pull/303) fix(anthropic): map output_tokens_details.thinking_tokens to completion_tokens_details.reasoning_tokens
  - [#302](https://github.com/jeremychone/rust-genai/pull/302) fix(gemini): keep a thoughtSignature next to the part it arrived on
  - [#301](https://github.com/jeremychone/rust-genai/pull/301) fix(openai): capture OpenRouter's reasoning_details and echo them on assistant messages
- [emecii](https://github.com/emecii)
  - [#307](https://github.com/jeremychone/rust-genai/pull/307) fix(chat): preserve per-call thought signatures
  - [#297](https://github.com/jeremychone/rust-genai/pull/297) fix(bedrock): preserve frame events after start
  - [#296](https://github.com/jeremychone/rust-genai/pull/296) fix(openai_resp): propagate streaming error events
- [dmfs](https://github.com/dmfs)
  - [#318](https://github.com/jeremychone/rust-genai/pull/318) ollama: map `prompt_eval_cached_count` to cached-token usage
  - [#312](https://github.com/jeremychone/rust-genai/pull/312) feat(ollama): map ReasoningEffort to the think body param
  - [#311](https://github.com/jeremychone/rust-genai/pull/311) fix(ollama): emit every event of an ndjson line instead of dropping the extras
- [lambdabetaeta](https://github.com/lambdabetaeta)
  - [#249](https://github.com/jeremychone/rust-genai/pull/249) fix: reuse Client WebClient for model listing
  - [#250](https://github.com/jeremychone/rust-genai/pull/250) fix: support adaptive thinking for Claude Sonnet 5
- [J-F-Liu](https://github.com/J-F-Liu) 
  - [#262](https://github.com/jeremychone/rust-genai/pull/262) move messages after tools in JSON payloads for better prompt cache utilization
  - [#264](https://github.com/jeremychone/rust-genai/pull/264) add error handling for tool-call input JSON parsing in AnthropicStreamer
- [VikashLoomba](https://github.com/VikashLoomba)
  - [#280](https://github.com/jeremychone/rust-genai/pull/280) feat(webc): expose response headers on streaming HTTP errors
  - [#278](https://github.com/jeremychone/rust-genai/pull/278) fix(otel): cover `CacheBreakpointNoEligibleContent` in `error.type` derivation
- [wdwind](https://github.com/wdwind)
  - [#310](https://github.com/jeremychone/rust-genai/pull/310) feat(bedrock_sigv4): select the AWS profile per client via `AuthData`
  - [#308](https://github.com/jeremychone/rust-genai/pull/308) fix(bedrock): refresh SigV4 credentials before expiry, accept `AWS_BEARER_TOKEN_BEDROCK`, and sign for the region the request URL targets
- [Jackkakaya](https://github.com/Jackkakaya)
  - [#321](https://github.com/jeremychone/rust-genai/pull/321) feat(chat): add independent streaming header and body read timeouts
  - [#258](https://github.com/jeremychone/rust-genai/pull/258) fix(anthropic): capture streaming cache tokens from `message_delta` fallback
- [kawayiYokami](https://github.com/kawayiYokami)
  - [#332](https://github.com/jeremychone/rust-genai/pull/332) fix(openai_resp): use the completed arguments from output_item.done for streaming function_call
- [emnlmn](https://github.com/emnlmn)
  - [#331](https://github.com/jeremychone/rust-genai/pull/331) fix(openai): send max_completion_tokens for gpt-6 chat completions
- [Thibaultjaigu](https://github.com/Thibaultjaigu)
  - [#317](https://github.com/jeremychone/rust-genai/pull/317) feat(adapter): add Requesty OpenAI-compatible adapter
- [DennyHo0917](https://github.com/DennyHo0917)
  - [#323](https://github.com/jeremychone/rust-genai/pull/323) feat(adapter): add API Route OpenAI-compatible adapter
- [Alb-O](https://github.com/Alb-O)
  - [#243](https://github.com/jeremychone/rust-genai/pull/243) derive PartialEq/Eq for Usage and nested structs
- [holovskyi](https://github.com/holovskyi) 
  - [#245](https://github.com/jeremychone/rust-genai/pull/245) fix(anthropic): propagate mid-stream error events
- [anagrius](https://github.com/anagrius)
  - [#244](https://github.com/jeremychone/rust-genai/pull/244) feat(otel): optional OpenTelemetry GenAI instrumentation (feature `otel`)
- [binyangzhu000-sudo](https://github.com/binyangzhu000-sudo)
  - [#259](https://github.com/jeremychone/rust-genai/pull/259) add Atlas Cloud OpenAI-compatible adapter
- [blocksdevpro](https://github.com/blocksdevpro)
  - [#271](https://github.com/jeremychone/rust-genai/pull/271) map Anthropic ping events to `ChatStreamEvent::Heartbeat`
- [CristiC0](https://github.com/CristiC0)
  - [#279](https://github.com/jeremychone/rust-genai/pull/279) fix(anthropic): align stream usage capture with new Anthropic API behaviour


## v0.6.0..0.6.x

- [ropoctl](https://github.com/ropoctl)
  - [#237](https://github.com/jeremychone/rust-genai/pull/237) anthropic adaptive thinking for Opus 4.7+
  - [#236](https://github.com/jeremychone/rust-genai/pull/236) openai_resp tolerate response.completed without output field
- [coaoac](https://github.com/coaoac)
  - [#239](https://github.com/jeremychone/rust-genai/pull/239) selectable reqwest TLS backends with rustls default
- [kawayiYokam](https://github.com/kawayiYokami)
  - [#242](https://github.com/jeremychone/rust-genai/pull/242) fix: capture OpenAI stream usage tail

## v0.6.0

- [ropoctl](https://github.com/ropoctl)
  - [#227](https://github.com/jeremychone/rust-genai/pull/227) OpenAI Responses encrypted reasoning round-trip
  - [#220](https://github.com/jeremychone/rust-genai/pull/220) gemini yakbak tool_stream cassette and replay test
  - [#212](https://github.com/jeremychone/rust-genai/pull/212) client bind a Client to one adapter
  - [#211](https://github.com/jeremychone/rust-genai/pull/211) fix capture reasoning without effort
  - [#205](https://github.com/jeremychone/rust-genai/pull/205) use BTreeMap for deterministic tool-call ordering in openai_resp streamer
  - [#200](https://github.com/jeremychone/rust-genai/pull/200) add 'strict' option for OpenAI strict function calling
  - [#192](https://github.com/jeremychone/rust-genai/pull/192) gate `reasoning.encrypted_content` on `capture_reasoning_content`
  - [#191](https://github.com/jeremychone/rust-genai/pull/191) make `reasoning.summary` opt-in for `capture_reasoning_content`
  - [#190](https://github.com/jeremychone/rust-genai/pull/190) make Gemini `thinkingConfig/includeThoughts` opt-in for `capture_reasoning_content`
  - [#188](https://github.com/jeremychone/rust-genai/pull/188) add yakbak Gemini streaming replay test
  - [#182](https://github.com/jeremychone/rust-genai/pull/182) add yakbak HTTP record/replay integration test infrastructure
  - [#145](https://github.com/jeremychone/rust-genai/pull/145) ToolName and ToolConfig serde round-trip fix
- [chaizhenhua](https://github.com/chaizhenhua)
  - [#223](https://github.com/jeremychone/rust-genai/pull/223) normalize Gemini schema and tool calling
  - [#199](https://github.com/jeremychone/rust-genai/pull/199) fix(openai-streamer) emit ToolCallChunk with finish_reason
  - [#195](https://github.com/jeremychone/rust-genai/pull/195) Anthropic incremental ToolCallChunk streaming
  - [#187](https://github.com/jeremychone/rust-genai/pull/187) buffer incomplete UTF-8 sequences across stream chunks
  - [#186](https://github.com/jeremychone/rust-genai/pull/186) capture inline usage from OpenAI finish_reason stream chunks
  - [#185](https://github.com/jeremychone/rust-genai/pull/185) Anthropic null tool_call arguments serialization fix
  - [#173](https://github.com/jeremychone/rust-genai/pull/173) Gemini parallel streaming tool calls fix
  - [#162](https://github.com/jeremychone/rust-genai/pull/162) Gemini JSON Schema compatibility simplification
  - [#161](https://github.com/jeremychone/rust-genai/pull/161) Gemini usage-only stream tail fix
  - [#160](https://github.com/jeremychone/rust-genai/pull/160) expose provider stop_reason in chat responses
  - [#159](https://github.com/jeremychone/rust-genai/pull/159) OpenAI SSE error payload surfacing in streaming
- [xiao-e-yun](https://github.com/xiao-e-yun) 
  - [#230](https://github.com/jeremychone/rust-genai/pull/230) add OpenRouter adapter support
  - [#219](https://github.com/jeremychone/rust-genai/pull/219) refactor gemini adapter reasoning effort support
- [RouHim](https://github.com/RouHim) 
  - [#228](https://github.com/jeremychone/rust-genai/pull/228) add AIHubMix adapter support
  - [#214](https://github.com/jeremychone/rust-genai/pull/214) add OpenCodeGo adapter support
  - [#204](https://github.com/jeremychone/rust-genai/pull/204) refactor(ollama) extract shared functions
  - [#198](https://github.com/jeremychone/rust-genai/pull/198) add GitHub Copilot (GitHub Models API) adapter
- [fortunto2](https://github.com/fortunto2) 
  - [#177](https://github.com/jeremychone/rust-genai/pull/177) HTTP optimizations, gzip, TCP_NODELAY, and HTTP/2 tuning
  - [#168](https://github.com/jeremychone/rust-genai/pull/168) stateful sessions support
  - [#169](https://github.com/jeremychone/rust-genai/pull/169) OpenAIResp `instructions` system prompt support
  - [#167](https://github.com/jeremychone/rust-genai/pull/167) GPT-5 Responses API compatibility fixes
  - [#163](https://github.com/jeremychone/rust-genai/pull/163) Gemini function calling protocol fixes
- [clayrosenthal](https://github.com/clayrosenthal) - [#215](https://github.com/jeremychone/rust-genai/pull/215) add support for bedrock inference
- [narcilee7](https://github.com/narcilee7) - [#221](https://github.com/jeremychone/rust-genai/pull/221) add Moonshot AI adapter
- [zhangzhenhu](https://github.com/zhangzhenhu) - [#216](https://github.com/jeremychone/rust-genai/pull/216) add chat extra_body passthrough
- [BinaryMuse](https://github.com/BinaryMuse) 
  - [#156](https://github.com/jeremychone/rust-genai/pull/156) thread auth resolver through `all_model_names()`
  - [#154](https://github.com/jeremychone/rust-genai/pull/154) add `reasoning_content` content part
- [aldiyen](https://github.com/aldiyen) 
  - [#194](https://github.com/jeremychone/rust-genai/pull/194) add JSON schema support in Anthropic adapter
  - [#184](https://github.com/jeremychone/rust-genai/pull/184) add Google Vertex adapter with Gemini and Anthropic support
- [Borber](https://github.com/Borber) 
  - [#166](https://github.com/jeremychone/rust-genai/pull/166) OpenAI prompt cache options in ChatOptions
  - [#165](https://github.com/jeremychone/rust-genai/pull/165) add xhigh reasoning effort mapping
  - [#164](https://github.com/jeremychone/rust-genai/pull/164) keep delta content co-located with finish_reason in openai-streamer
- [vagmi](https://github.com/vagmi) 
  - [#232](https://github.com/jeremychone/rust-genai/pull/232) use Gemini returned `call_id` for function calling
  - [#218](https://github.com/jeremychone/rust-genai/pull/218) simplify Gemini streamer
  - [#141](https://github.com/jeremychone/rust-genai/pull/141) add streaming support for the OpenAI Responses API
  - [#125](https://github.com/jeremychone/rust-genai/pull/125) add separate reasoning content and thought signature for Anthropic messages API
  - [#121](https://github.com/jeremychone/rust-genai/pull/121) include thoughts and capture thoughts as reasoning content
- [vintcessun](https://github.com/vintcessun) 
  -  [#146](https://github.com/jeremychone/rust-genai/pull/146) Gemini image generation and binary response parsing
  - [#144](https://github.com/jeremychone/rust-genai/pull/144) Ollama native API support
  - [#142](https://github.com/jeremychone/rust-genai/pull/142) Gemini tool serialization camelCase fix
- [Himmelschmidt](https://github.com/Himmelschmidt) 
  - [#111](https://github.com/jeremychone/rust-genai/pull/111) Gemini `responseJsonSchema` support
  - [#103](https://github.com/jeremychone/rust-genai/pull/103) capture response body in ResponseFailedNotJson error
- [wangxuwei](https://github.com/wangxuwei) 
  - [#222](https://github.com/jeremychone/rust-genai/pull/222) add support for baidu provider
  - [#143](https://github.com/jeremychone/rust-genai/pull/143) add aliyun provider
- [Dridus](https://github.com/Dridus) - [#136](https://github.com/jeremychone/rust-genai/pull/136) fix `MessageContent::joined_texts` for multiple text parts
- [holovskyi](https://github.com/holovskyi) -  [#130](https://github.com/jeremychone/rust-genai/pull/130) Anthropic prompt caching fixes
- [BinaryMuse](https://github.com/BinaryMuse) - [#126](https://github.com/jeremychone/rust-genai/pull/126) add `ModelSpec` for additional model call details
- [anagrius](https://github.com/anagrius) - [#119](https://github.com/jeremychone/rust-genai/pull/119) use output_text for openai_resp assistant content
- [vlmutolo](https://github.com/vlmutolo) - [#115](https://github.com/jeremychone/rust-genai/pull/115) inject skip_thought_signature_validator into Gemini 3 tool call thoughtSignature
- [mengdehong](https://github.com/mengdehong) - [#108](https://github.com/jeremychone/rust-genai/pull/108) Ollama reasoning streaming fix
- [Akagi201](https://github.com/Akagi201) - [#105](https://github.com/jeremychone/rust-genai/pull/105) add MIMO model adapter

## v0.5.1

- [anagrius](https://github.com/anagrius) for [#119](https://github.com/jeremychone/rust-genai/pull/119) openai_resp assistant content fix
- [BinaryMuse](https://github.com/BinaryMuse) for [#117](https://github.com/jeremychone/rust-genai/pull/117) WebStream status check and [#116](https://github.com/jeremychone/rust-genai/pull/116) extra headers fix
- [vlmutolo](https://github.com/vlmutolo) for [#115](https://github.com/jeremychone/rust-genai/pull/115) Gemini 3 tool thoughtSignature fix

## v0.5.x

- [BinaryMuse](https://github.com/BinaryMuse) for [#114](https://github.com/jeremychone/rust-genai/pull/114) Anthropic ToolCalls streaming fix
- [Himmelschmidt](https://github.com/Himmelschmidt)
  - [#111](https://github.com/jeremychone/rust-genai/pull/111) Gemini `responseJsonSchema` support
  - [#103](https://github.com/jeremychone/rust-genai/pull/103) error body capture, and Gemini Thought signatures
- [malyavi-nochum](https://github.com/malyavi-nochum) for [#109](https://github.com/jeremychone/rust-genai/pull/109) Fireworks default streaming fix
- [mengdehong](https://github.com/mengdehong) for [#108](https://github.com/jeremychone/rust-genai/pull/108) Ollama reasoning streaming fix
- [Akagi201](https://github.com/Akagi201) for [#105](https://github.com/jeremychone/rust-genai/pull/105) MIMO model adapter

## v0.1.x .. v0.4.x

- [Vagmi Mudumbai](https://github.com/vagmi) for [#96](https://github.com/jeremychone/rust-genai/pull/96) openai audio_type
- [Himmelschmidt](https://github.com/Himmelschmidt) for [#98](https://github.com/jeremychone/rust-genai/pull/98) openai service_tier
- [Bart Carroll](https://github.com/bartCarroll) for [#91](https://github.com/jeremychone/rust-genai/pull/91) Fixed streaming tool calls for openai models
- [Rui Andrada](https://github.com/shingonoide) for [#95](https://github.com/jeremychone/rust-genai/pull/95) refactoring ZHIPU adapter to ZAI
- [Adrien](https://github.com/XciD) Extra headers in requests, seed for chat requests, and fixes (with [Julien Chaumond](https://github.com/julien-c) for extra headers)
- [Andrew Rademacher](https://github.com/AndrewRademacher) for PDF support, Anthropic streamer
- [Jesus Santander](https://github.com/jsantanders) Embedding support [PR #83](https://github.com/jeremychone/rust-genai/pull/83)
- [4t145](https://github.com/4t145) for raw body capture [PR #68](https://github.com/jeremychone/rust-genai/pull/68)
- [Vagmi Mudumbai](https://github.com/vagmi) exec_chat bug fix [PR #86](https://github.com/jeremychone/rust-genai/pull/86)
- [Maximilian Goisser](https://github.com/hobofan) Fix OpenAI adapter to use ServiceTarget
- [ClanceyLu](https://github.com/ClanceyLu) for tool use streaming support, web configuration support, and fixes
- [@SilasMarvin](https://github.com/SilasMarvin) for fixing content/tools issues with some Ollama models [PR #55](https://github.com/jeremychone/rust-genai/pull/55)
- [@una-spirito](https://github.com/luna-spirito) for Gemini `ReasoningEffort::Budget` support
- [@jBernavaPrah](https://github.com/jBernavaPrah) for adding tracing (it was long overdue). [PR #45](https://github.com/jeremychone/rust-genai/pull/45)
- [@GustavoWidman](https://github.com/GustavoWidman) for the initial Gemini tool/function support! [PR #41](https://github.com/jeremychone/rust-genai/pull/41)
- [@AdamStrojek](https://github.com/AdamStrojek) for initial image support [PR #36](https://github.com/jeremychone/rust-genai/pull/36)
- [@semtexzv](https://github.com/semtexzv) for `stop_sequences` Anthropic support [PR #34](https://github.com/jeremychone/rust-genai/pull/34)
- [@omarshehab221](https://github.com/omarshehab221) for de/serialize on structs [PR #19](https://github.com/jeremychone/rust-genai/pull/19)
- [@tusharmath](https://github.com/tusharmath) for making webc::Error [PR #12](https://github.com/jeremychone/rust-genai/pull/12)
- [@giangndm](https://github.com/giangndm) for making stream Send [PR #10](https://github.com/jeremychone/rust-genai/pull/10)
- [@stargazing-dino](https://github.com/stargazing-dino) for [PR #2](https://github.com/jeremychone/rust-genai/pull/2), implement Groq completions
