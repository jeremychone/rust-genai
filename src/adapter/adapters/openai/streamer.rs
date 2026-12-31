use super::OpenAIAdapter;
use crate::adapter::AdapterKind;
use crate::adapter::adapters::support::{StreamerCapturedData, StreamerOptions, new_frame_tap};
use crate::adapter::inter_stream::{InterStreamEnd, InterStreamEvent, InterStreamThoughtBlock};
use crate::chat::{ChatOptionsSet, CustomPart, StopReason, ToolCall, Usage};
use crate::webc::{Event, EventSourceStream};
use crate::{Error, ModelIden, Result};
use serde_json::Value;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::pin::Pin;
use std::task::{Context, Poll};
use value_ext::JsonValueExt;

fn take_stream_error(message_data: &mut Value, model_iden: &ModelIden) -> Option<Error> {
	let error_body = message_data.x_take::<Value>("error").ok()?;
	Some(Error::ChatResponse {
		model_iden: model_iden.clone(),
		body: error_body,
	})
}

fn take_finish_reason_usage(message_data: &mut Value, adapter_kind: AdapterKind, capture_usage: bool) -> Option<Usage> {
	if !capture_usage {
		return None;
	}

	let path = match adapter_kind {
		AdapterKind::Groq => "/x_groq/usage",
		_ => "usage",
	};

	take_usage(message_data, path, adapter_kind)
}

fn take_usage(message_data: &mut Value, path: &str, adapter_kind: AdapterKind) -> Option<Usage> {
	message_data
		.x_take::<Value>(path)
		.ok()
		.and_then(|value| into_non_empty_usage(adapter_kind, value))
}

fn into_non_empty_usage(adapter_kind: AdapterKind, usage_value: Value) -> Option<Usage> {
	let usage = OpenAIAdapter::into_usage(adapter_kind, usage_value);
	(usage_has_token_counts(&usage) || usage.error.is_some()).then_some(usage)
}

fn usage_has_token_counts(usage: &Usage) -> bool {
	usage.prompt_tokens.is_some()
		|| usage.completion_tokens.is_some()
		|| usage.total_tokens.is_some()
		|| usage.prompt_tokens_details.is_some()
		|| usage.completion_tokens_details.is_some()
		|| usage.error.is_some()
}

fn capture_usage_tail(
	captured_usage: &mut Option<Usage>,
	message_data: &mut Value,
	adapter_kind: AdapterKind,
	capture_usage: bool,
) {
	if !capture_usage || matches!(adapter_kind, AdapterKind::Groq) {
		return;
	}

	if captured_usage.as_ref().is_some_and(usage_has_token_counts) {
		return;
	}

	if let Some(usage) = take_usage(message_data, "usage", adapter_kind) {
		*captured_usage = Some(usage);
	}
}

/// Upper bound on the slot a streamed tool call can take: the slot must fit the `u32` key of
/// `OpenAIStreamer::tool_calls`. That map is sparse, so a large `index` allocates nothing.
const MAX_TOOL_CALL_SLOT: usize = u32::MAX as usize;

/// Slot of each streamed tool call. OpenAI sends an `index` with every delta, but some
/// OpenAI-compatible servers (e.g. Gemini's) omit it. Without one, a delta with an `id` goes to
/// the slot that `id` already has, or starts the next slot; a delta with neither `index` nor `id`
/// continues the last used slot, or starts the next one when it carries a function name.
///
/// Limitation: when a provider omits both `index` and `id`, a delta that repeats the function
/// name starts a new call.
#[derive(Debug, Default)]
struct ToolCallSlots {
	/// First slot not used yet.
	next: usize,
	/// Slot of the latest routed delta, where a delta without `index` and `id` continues.
	last_slot: Option<usize>,
	/// Slot of each `id` seen, so an `id` that comes back continues its own call.
	slot_by_id: HashMap<String, usize>,
}

impl ToolCallSlots {
	/// Returns `None` when the delta cannot be routed safely (slot out of bounds).
	fn slot(&mut self, index: Option<usize>, id: Option<&str>, has_name: bool) -> Option<usize> {
		let id = id.filter(|id| !id.is_empty());
		let slot = match (index, id) {
			(Some(index), _) => index,
			(None, Some(id)) => self.slot_by_id.get(id).copied().unwrap_or(self.next),
			(None, None) => match self.last_slot {
				Some(last_slot) if !has_name => last_slot,
				_ => self.next,
			},
		};
		if slot > MAX_TOOL_CALL_SLOT {
			return None;
		}
		if let Some(id) = id {
			self.slot_by_id.entry(id.to_string()).or_insert(slot);
		}
		self.next = self.next.max(slot.saturating_add(1));
		self.last_slot = Some(slot);
		Some(slot)
	}
}

pub struct OpenAIStreamer {
	inner: EventSourceStream,
	options: StreamerOptions,

	// -- Set by the poll_next
	/// Flag to prevent polling the EventSource after a MessageStop event
	done: bool,
	captured_data: StreamerCapturedData,
	/// Events read from a message but not returned yet, since one chunk can carry several.
	pending_events: VecDeque<InterStreamEvent>,
	/// Routes each tool call delta to its slot, for providers that omit `index`.
	tool_call_slots: ToolCallSlots,
	/// OpenRouter's streamed `reasoning_details`, merged back into whole blocks.
	reasoning_details: Vec<Value>,
	/// Tool calls by the stream's `index`. The stream sets it, so a map keeps a large or sparse one
	/// from allocating or inventing slots for calls that never came.
	tool_calls: BTreeMap<u32, ToolCall>,
}

impl OpenAIStreamer {
	pub fn new(inner: EventSourceStream, model_iden: ModelIden, options_set: ChatOptionsSet<'_, '_>) -> Self {
		let frame_tap = new_frame_tap(&model_iden, &options_set);

		Self {
			inner: inner.with_frame_tap(frame_tap),
			done: false,
			options: StreamerOptions::new(model_iden, options_set),
			captured_data: Default::default(),
			pending_events: VecDeque::new(),
			tool_call_slots: ToolCallSlots::default(),
			reasoning_details: Vec::new(),
			tool_calls: BTreeMap::new(),
		}
	}

	/// Clones the frame tap (if any), so `ChatStream` can fire the terminal sink hooks.
	pub fn frame_tap(&self) -> Option<crate::webc::FrameTap> {
		self.inner.frame_tap()
	}

	/// Captures a single tool call into `tool_calls`, merging with existing if needed.
	/// Returns the (possibly merged) tool call for use in events.
	fn capture_tool_call(&mut self, index: u32, call_id: String, fn_name: String, arguments: String) -> ToolCall {
		let tool_call = ToolCall {
			call_id: call_id.clone(),
			fn_name: fn_name.clone(),
			fn_arguments: Value::String(arguments.clone()),
			thought_signatures: None,
		};

		if !self.options.capture_tool_calls {
			return tool_call;
		}

		match self.tool_calls.entry(index) {
			Entry::Occupied(mut existing) => {
				let existing_call = existing.get_mut();
				// Merge with existing: accumulate arguments as strings
				if let Some(existing_args) = existing_call.fn_arguments.as_str() {
					let accumulated = format!("{existing_args}{arguments}");
					existing_call.fn_arguments = Value::String(accumulated);
				}
				// Update call_id and fn_name on first chunk that has them
				if !fn_name.is_empty() {
					existing_call.call_id = call_id;
					existing_call.fn_name = fn_name;
				}
				existing_call.clone()
			}
			Entry::Vacant(slot) => slot.insert(tool_call).clone(),
		}
	}

	/// Queues a `ReasoningChunk` and then a `Chunk` for the delta's reasoning and content,
	/// capturing both when the chat options allow it.
	fn queue_delta_text(&mut self, choice: &mut Value) {
		let (content, chunk_reasoning) = take_delta_content(choice);
		// Some providers (e.g., Ollama) emit reasoning in `delta.reasoning` and send empty content.
		let reasoning_content = chunk_reasoning
			.or_else(|| choice.x_take::<Option<String>>("/delta/reasoning_content").ok().flatten())
			.or_else(|| choice.x_take::<Option<String>>("/delta/reasoning").ok().flatten());

		if let Some(reasoning_content) = reasoning_content
			&& !reasoning_content.is_empty()
		{
			if self.options.capture_reasoning_content {
				match self.captured_data.reasoning_content {
					Some(ref mut c) => c.push_str(&reasoning_content),
					None => self.captured_data.reasoning_content = Some(reasoning_content.clone()),
				}
			}
			self.pending_events
				.push_back(InterStreamEvent::ReasoningChunk(reasoning_content));
		}

		if let Some(content) = content
			&& !content.is_empty()
		{
			if self.options.capture_content {
				match self.captured_data.content {
					Some(ref mut c) => c.push_str(&content),
					None => self.captured_data.content = Some(content.clone()),
				}
			}
			self.pending_events.push_back(InterStreamEvent::Chunk(content));
		}
	}

	/// Captures every entry of a `delta.tool_calls` array and queues a `ToolCallChunk` for each.
	fn queue_delta_tool_calls(&mut self, delta_tool_calls: Value) {
		let Value::Array(delta_tool_calls) = delta_tool_calls else {
			return;
		};

		for mut tool_call_obj in delta_tool_calls {
			let id = tool_call_obj.x_take::<String>("id").ok();
			let index = tool_call_obj.x_take::<u32>("index").ok().map(|index| index as usize);
			if let Ok(mut function) = tool_call_obj.x_take::<Value>("function") {
				let has_name = function
					.get("name")
					.and_then(Value::as_str)
					.is_some_and(|name| !name.is_empty());
				let Some(index) = self.tool_call_slots.slot(index, id.as_deref(), has_name) else {
					tracing::warn!("Dropping a streamed tool call delta whose slot does not fit a u32");
					continue;
				};
				let call_id = id.unwrap_or_else(|| format!("call_{index}"));
				let fn_name = function.x_take::<String>("name").unwrap_or_default();
				let arguments = function.x_take::<String>("arguments").unwrap_or_default();

				// `slot` caps the index at `MAX_TOOL_CALL_SLOT`, so it always fits a `u32`.
				let tool_call = self.capture_tool_call(index as u32, call_id, fn_name, arguments);
				self.pending_events.push_back(InterStreamEvent::ToolCallChunk(tool_call));
			}
		}
	}

	fn finish(&mut self) -> InterStreamEnd {
		self.done = true;

		let captured_usage = if self.options.capture_usage {
			self.captured_data.usage.take()
		} else {
			None
		};

		// NOTE: here we attempt to parse the `fn_arguments` if it is string, because it means that it was accumulated
		let tool_calls = std::mem::take(&mut self.tool_calls);
		let captured_tool_calls = if !tool_calls.is_empty() {
			let tools_calls: Vec<ToolCall> = tool_calls
				.into_values()
				.map(|tool_call| {
					let ToolCall {
						call_id,
						fn_name,
						fn_arguments,
						..
					} = tool_call;
					// parse fn_arguments if needed
					let fn_arguments = match fn_arguments {
						Value::String(fn_arguments_string) => {
							// NOTE: Here we are resilient for now, if we cannot parse, just return the original String
							match serde_json::from_str::<Value>(&fn_arguments_string) {
								Ok(fn_arguments) => fn_arguments,
								Err(_) => Value::String(fn_arguments_string),
							}
						}
						_ => fn_arguments,
					};

					ToolCall {
						call_id,
						fn_name,
						fn_arguments,
						thought_signatures: None,
					}
				})
				.collect();
			Some(tools_calls)
		} else {
			None
		};

		// OpenRouter's reasoning blocks lead the content as `Custom` parts, as in a
		// non-streamed answer, so the next request sends them back as `reasoning_details`.
		let reasoning_details = std::mem::take(&mut self.reasoning_details);
		let captured_thought_blocks = (!reasoning_details.is_empty()).then(|| {
			reasoning_details
				.into_iter()
				.map(|data| {
					InterStreamThoughtBlock::Custom(CustomPart {
						model_iden: Some(self.options.model_iden.clone()),
						data,
					})
				})
				.collect()
		});

		InterStreamEnd {
			captured_usage,
			captured_stop_reason: self.captured_data.stop_reason.take().map(StopReason::from),
			captured_text_content: self.captured_data.content.take(),
			captured_reasoning_content: self.captured_data.reasoning_content.take(),
			captured_tool_calls,
			captured_thought_signatures: None,
			captured_thought_blocks,
			captured_response_id: None,
		}
	}
}

impl futures::Stream for OpenAIStreamer {
	type Item = Result<InterStreamEvent>;

	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
		if self.done {
			// The last poll was definitely the end, so end the stream.
			// This will prevent triggering a stream ended error
			return Poll::Ready(None);
		}
		if let Some(event) = self.pending_events.pop_front() {
			return Poll::Ready(Some(Ok(event)));
		}
		while let Poll::Ready(event) = Pin::new(&mut self.inner).poll_next(cx) {
			match event {
				Some(Ok(Event::Open)) => return Poll::Ready(Some(Ok(InterStreamEvent::Start))),
				Some(Ok(Event::Message(message))) => {
					if message.data == "[DONE]" {
						return Poll::Ready(Some(Ok(InterStreamEvent::End(self.finish()))));
					}

					// -- Other Content Messages
					// Parse to get the choice
					let mut message_data: Value = serde_json::from_str(&message.data).map_err(|serde_error| {
						self.done = true;
						Error::StreamParse {
							model_iden: self.options.model_iden.clone(),
							serde_error,
						}
					})?;

					if let Some(error) = take_stream_error(&mut message_data, &self.options.model_iden) {
						self.done = true;
						return Poll::Ready(Some(Err(error)));
					}

					let first_choice: Option<Value> = message_data.x_take("/choices/0").ok();

					let adapter_kind = self.options.model_iden.adapter_kind;

					// If we have a first choice, then it's a normal message
					if let Some(mut first_choice) = first_choice {
						// -- Delta content
						// One chunk can carry several pieces (reasoning and content, or more than one
						// `delta.tool_calls` entry). Queue an event for each, in that order.
						self.queue_delta_text(&mut first_choice);
						if self.options.capture_reasoning_content
							&& let Ok(details) = first_choice.x_take::<Value>("/delta/reasoning_details")
						{
							merge_reasoning_details(&mut self.reasoning_details, details);
						}
						if let Ok(delta_tool_calls) = first_choice.x_take::<Value>("/delta/tool_calls") {
							self.queue_delta_tool_calls(delta_tool_calls);
						}

						// -- Finish Reason
						// If finish_reason exists, it's the end of this choice.
						// Since we support only a single choice, we can proceed,
						// as there might be other messages, and the last one contains data: `[DONE]`
						// NOTE: Some providers (e.g., mistral, Ollama) send content or tool_calls in the same
						//       message as finish_reason, so the delta above is read first.
						// NOTE: xAI has no `finish_reason` when not finished, so, need to just account for both null/absent
						if let Ok(Some(finish_reason)) = first_choice.x_take::<Option<String>>("finish_reason") {
							self.captured_data.stop_reason = Some(finish_reason);

							if let Some(usage) =
								take_finish_reason_usage(&mut message_data, adapter_kind, self.options.capture_usage)
							{
								self.captured_data.usage = Some(usage);
							}
						} else if self.pending_events.is_empty() {
							// Role-only deltas and keep-alives do not emit a stream event.
							tracing::debug!("EMPTY CHOICE CONTENT");
						}

						if let Some(event) = self.pending_events.pop_front() {
							return Poll::Ready(Some(Ok(event)));
						}
						continue;
					}
					// -- Usage message
					else {
						// OpenAI-compatible streams can send a final `choices: []` chunk with usage.
						let capture_usage = self.options.capture_usage;
						capture_usage_tail(
							&mut self.captured_data.usage,
							&mut message_data,
							adapter_kind,
							capture_usage,
						);
					}
				}
				Some(Err(err)) => {
					self.done = true;
					tracing::error!("Error: {}", err);
					return Poll::Ready(Some(Err(Error::WebStream {
						model_iden: self.options.model_iden.clone(),
						cause: err.to_string(),
						error: err,
					})));
				}
				// Some compatible servers close after the usage frame without [DONE].
				// Wait for EOF to keep trailing usage, and never complete a truncated choice.
				None if self.captured_data.stop_reason.is_some() => {
					return Poll::Ready(Some(Ok(InterStreamEvent::End(self.finish()))));
				}
				None => {
					return Poll::Ready(None);
				}
			}
		}
		Poll::Pending
	}
}

/// Take `delta.content`, which is a string on most providers but an array of typed
/// chunks on Mistral's reasoning models:
/// `[{"type":"thinking","thinking":[{"type":"text","text":"…"}]}]` or `[{"type":"text","text":"…"}]`.
/// Returns `(text, reasoning)`.
fn take_delta_content(choice: &mut Value) -> (Option<String>, Option<String>) {
	match choice.x_take::<Value>("/delta/content") {
		Ok(Value::String(text)) => (Some(text), None),
		Ok(Value::Array(chunks)) => super::adapter_shared::split_content_chunks(&chunks),
		_ => (None, None),
	}
}

/// Folds one streamed `delta.reasoning_details` array into the blocks gathered so far.
///
/// OpenRouter streams a `reasoning.text` or `reasoning.summary` block in fragments, with a text
/// block's `signature` on a last, text-less piece. A fragment extends the last block when it has
/// the same type, unless that block is signed (the signature closes the block it signs, so two
/// signed thinking blocks stay apart) or the fragment's content has a different `index`. The same
/// `index` says nothing, since some providers send `index: 0` on every piece. Any other piece
/// (`reasoning.encrypted`) is a whole block.
fn merge_reasoning_details(blocks: &mut Vec<Value>, delta: Value) {
	let Value::Array(pieces) = delta else {
		return;
	};
	for piece in pieces {
		let Value::Object(piece) = piece else {
			continue;
		};
		let appended_key = match piece.get("type").and_then(Value::as_str) {
			Some("reasoning.text") => "text",
			Some("reasoning.summary") => "summary",
			_ => {
				blocks.push(Value::Object(piece));
				continue;
			}
		};
		// A piece with no content (a signature) always belongs to the block before it.
		let new_index = |block: &Value| {
			is_set(piece.get(appended_key))
				&& is_set(block.get("index"))
				&& is_set(piece.get("index"))
				&& block.get("index") != piece.get("index")
		};
		let Some(Value::Object(block)) = blocks.last_mut().filter(|block| {
			block.get("type") == piece.get("type") && !is_set(block.get("signature")) && !new_index(block)
		}) else {
			blocks.push(Value::Object(piece));
			continue;
		};
		for (key, value) in piece {
			if key == appended_key
				&& let (Some(Value::String(gathered)), Value::String(more)) = (block.get_mut(&key), &value)
			{
				gathered.push_str(more);
			} else if !is_set(block.get(&key)) {
				block.insert(key, value);
			}
		}
	}
}

/// Whether a field holds something other than `null` or `""`.
fn is_set(value: Option<&Value>) -> bool {
	value.is_some_and(|value| !value.is_null() && value.as_str() != Some(""))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::adapter::AdapterKind;

	fn test_model() -> ModelIden {
		ModelIden::new(AdapterKind::OpenAI, "test-model")
	}

	/// Mistral streams reasoning as `thinking` chunk arrays and the answer as plain
	/// strings (frames trimmed from a live `mistral-large-4` stream).
	#[test]
	fn test_take_delta_content_reads_mistral_thinking_and_text() {
		let mut thinking = serde_json::json!({
			"index": 0,
			"delta": {"content": [{"type": "thinking", "thinking": [{"type": "text", "text": " if"}]}]}
		});
		assert_eq!(take_delta_content(&mut thinking), (None, Some(" if".to_string())));

		let mut text = serde_json::json!({"index": 0, "delta": {"content": "No"}, "finish_reason": "stop"});
		assert_eq!(take_delta_content(&mut text), (Some("No".to_string()), None));

		let mut chunked_text = serde_json::json!({"delta": {"content": [{"type": "text", "text": "No"}]}});
		assert_eq!(take_delta_content(&mut chunked_text), (Some("No".to_string()), None));

		let mut empty = serde_json::json!({"delta": {"role": "assistant"}});
		assert_eq!(take_delta_content(&mut empty), (None, None));
	}

	fn merged(deltas: Vec<Value>) -> Vec<Value> {
		let mut blocks = Vec::new();
		for delta in deltas {
			merge_reasoning_details(&mut blocks, delta);
		}
		blocks
	}

	/// OpenRouter streams unsigned reasoning one token per piece, all at `index: 0`
	/// (frames trimmed from a live `nvidia/nemotron-3.5-lightning:free` stream).
	#[test]
	fn test_merge_reasoning_details_joins_text_pieces() {
		let blocks = merged(vec![
			serde_json::json!([{"type": "reasoning.text", "text": "The", "format": "unknown", "index": 0}]),
			serde_json::json!([{"type": "reasoning.text", "text": " user", "format": "unknown", "index": 0}]),
			serde_json::json!([{"type": "reasoning.text", "text": " asks", "format": "unknown", "index": 0}]),
		]);
		assert_eq!(
			blocks,
			[serde_json::json!({"type": "reasoning.text", "text": "The user asks", "format": "unknown", "index": 0})]
		);
	}

	/// A signature closes the text block it signs, so two signed Claude thinking blocks stay
	/// apart even when both use `index: 0`, and an encrypted block is never merged.
	#[test]
	fn test_merge_reasoning_details_keeps_signed_blocks_apart() {
		let text = |text: &str| serde_json::json!([{"type": "reasoning.text", "text": text, "signature": null, "format": "anthropic-claude-v1", "index": 0}]);
		let signature = |signature: &str| serde_json::json!([{"type": "reasoning.text", "signature": signature, "format": "anthropic-claude-v1", "index": 0}]);
		let blocks = merged(vec![
			text("Read "),
			text("the file."),
			signature("sig-1"),
			text("Then check."),
			signature("sig-2"),
			serde_json::json!([
				{"type": "reasoning.encrypted", "data": "opaque-1", "index": 1},
				{"type": "reasoning.encrypted", "data": "opaque-2", "index": 1}
			]),
		]);
		assert_eq!(
			blocks,
			[
				serde_json::json!({"type": "reasoning.text", "text": "Read the file.", "signature": "sig-1", "format": "anthropic-claude-v1", "index": 0}),
				serde_json::json!({"type": "reasoning.text", "text": "Then check.", "signature": "sig-2", "format": "anthropic-claude-v1", "index": 0}),
				serde_json::json!({"type": "reasoning.encrypted", "data": "opaque-1", "index": 1}),
				serde_json::json!({"type": "reasoning.encrypted", "data": "opaque-2", "index": 1}),
			]
		);
	}

	#[test]
	fn test_merge_reasoning_details_joins_summary_pieces() {
		let blocks = merged(vec![
			serde_json::json!([{"type": "reasoning.summary", "summary": "Check ", "format": "openai-responses-v1", "index": 0}]),
			serde_json::json!([{"type": "reasoning.summary", "summary": "Paris.", "index": 0}]),
			serde_json::json!("not an array"),
			serde_json::json!([{"type": "reasoning.encrypted", "data": "opaque", "format": "openai-responses-v1", "index": 0}]),
		]);
		assert_eq!(
			blocks,
			[
				serde_json::json!({"type": "reasoning.summary", "summary": "Check Paris.", "format": "openai-responses-v1", "index": 0}),
				serde_json::json!({"type": "reasoning.encrypted", "data": "opaque", "format": "openai-responses-v1", "index": 0}),
			]
		);
	}

	/// A different `index` opens a new block even without a signature, so a multi-part summary
	/// stays in parts, as in a non-streamed answer.
	#[test]
	fn test_merge_reasoning_details_splits_unsigned_blocks_on_a_new_index() {
		let blocks = merged(vec![
			serde_json::json!([{"type": "reasoning.summary", "summary": "First ", "index": 0}]),
			serde_json::json!([{"type": "reasoning.summary", "summary": "part.", "index": 0}]),
			serde_json::json!([{"type": "reasoning.summary", "summary": "Second part.", "index": 1}]),
			serde_json::json!([{"type": "reasoning.text", "text": "No index, "}]),
			serde_json::json!([{"type": "reasoning.text", "text": "so one block."}]),
		]);
		assert_eq!(
			blocks,
			[
				serde_json::json!({"type": "reasoning.summary", "summary": "First part.", "index": 0}),
				serde_json::json!({"type": "reasoning.summary", "summary": "Second part.", "index": 1}),
				serde_json::json!({"type": "reasoning.text", "text": "No index, so one block."}),
			]
		);
	}

	/// A signature-only piece belongs to the block before it whatever its `index` says: split off,
	/// it would leave the signed text without its signature.
	#[test]
	fn test_merge_reasoning_details_keeps_a_signature_on_its_block_across_indexes() {
		let blocks = merged(vec![
			serde_json::json!([{"type": "reasoning.text", "text": "Read the file.", "index": 0}]),
			serde_json::json!([{"type": "reasoning.text", "text": "", "signature": "sig-1", "index": 1}]),
		]);
		assert_eq!(
			blocks,
			[serde_json::json!({"type": "reasoning.text", "text": "Read the file.", "signature": "sig-1", "index": 0})]
		);
	}

	#[test]
	fn test_take_stream_error_reads_openai_error_payload() {
		let mut message_data = serde_json::json!({
			"error": {
				"message": "Error in input stream",
				"type": "server_error",
			}
		});

		let err = take_stream_error(&mut message_data, &test_model()).expect("expected stream error");
		match err {
			Error::ChatResponse { body, .. } => {
				assert_eq!(body["message"], "Error in input stream");
				assert_eq!(body["type"], "server_error");
			}
			other => panic!("unexpected error variant: {other:?}"),
		}
	}

	#[test]
	fn test_take_stream_error_none_when_error_key_missing() {
		let mut message_data = serde_json::json!({
			"choices": [{"delta": {"content": "hi"}}]
		});
		assert!(take_stream_error(&mut message_data, &test_model()).is_none());
	}

	#[test]
	fn test_take_finish_reason_usage_reads_inline_openai_usage() {
		let mut message_data = serde_json::json!({
			"usage": {
				"prompt_tokens": 11,
				"completion_tokens": 3,
				"total_tokens": 14
			}
		});

		let usage =
			take_finish_reason_usage(&mut message_data, AdapterKind::OpenAI, true).expect("usage should be captured");

		assert_eq!(usage.prompt_tokens, Some(11));
		assert_eq!(usage.completion_tokens, Some(3));
		assert_eq!(usage.total_tokens, Some(14));
		assert!(message_data.get("usage").is_some_and(Value::is_null));
	}

	#[test]
	fn test_take_finish_reason_usage_saturates_xai_completion_tokens() {
		let mut message_data = serde_json::json!({
			"usage": {
				"completion_tokens": i32::MAX,
				"total_tokens": 1000,
				"completion_tokens_details": {"reasoning_tokens": 1}
			}
		});

		let usage =
			take_finish_reason_usage(&mut message_data, AdapterKind::Xai, true).expect("usage should be captured");

		assert_eq!(usage.completion_tokens, Some(i32::MAX));
		assert_eq!(usage.total_tokens, Some(1000));
	}

	#[test]
	fn test_take_finish_reason_usage_ignores_null_deepseek_usage() {
		let mut message_data = serde_json::json!({
			"usage": null
		});

		let usage = take_finish_reason_usage(&mut message_data, AdapterKind::DeepSeek, true);

		assert!(usage.is_none());
		assert!(message_data.get("usage").is_some_and(Value::is_null));
	}

	#[test]
	fn test_take_finish_reason_usage_keeps_malformed_usage_with_error() {
		let mut message_data = serde_json::json!({
			"usage": {
				"prompt_tokens": 11,
				"completion_tokens": "oops"
			}
		});

		let usage = take_finish_reason_usage(&mut message_data, AdapterKind::OpenAI, true)
			.expect("malformed usage must still be reported");

		assert_eq!(usage.prompt_tokens, Some(11));
		assert_eq!(usage.completion_tokens, None);
		let error = usage.error.as_ref().expect("usage error expected");
		assert_eq!(
			error.error,
			crate::chat::UsageParseError::InvalidTokenCount {
				field: "completion_tokens".to_string()
			}
		);
		assert_eq!(error.raw_usage["completion_tokens"], "oops");
	}

	#[test]
	fn test_capture_usage_tail_keeps_usage_that_only_has_an_error() {
		let mut captured_usage: Option<Usage> = Some(Usage {
			error: Some(crate::chat::UsageError {
				raw_usage: Box::new(serde_json::json!({"prompt_tokens": "bad"})),
				error: crate::chat::UsageParseError::InvalidTokenCount {
					field: "prompt_tokens".to_string(),
				},
			}),
			..Default::default()
		});
		let mut message_data = serde_json::json!({
			"usage": {"prompt_tokens": 259, "completion_tokens": 16, "total_tokens": 275}
		});

		capture_usage_tail(&mut captured_usage, &mut message_data, AdapterKind::DeepSeek, true);

		let usage = captured_usage.expect("existing usage should not be replaced");
		assert!(
			usage.error.is_some(),
			"a later usage tail must not drop the reported error"
		);
	}

	#[test]
	fn test_capture_usage_tail_replaces_empty_deepseek_usage() {
		let mut captured_usage = Some(Usage::default());
		let mut message_data = serde_json::json!({
			"usage": {
				"prompt_tokens": 259,
				"completion_tokens": 16,
				"total_tokens": 275
			}
		});

		capture_usage_tail(&mut captured_usage, &mut message_data, AdapterKind::DeepSeek, true);

		let usage = captured_usage.expect("tail usage should be captured");
		assert_eq!(usage.prompt_tokens, Some(259));
		assert_eq!(usage.completion_tokens, Some(16));
		assert_eq!(usage.total_tokens, Some(275));
	}

	#[test]
	fn test_take_finish_reason_usage_respects_capture_flag() {
		let mut message_data = serde_json::json!({
			"usage": {
				"prompt_tokens": 11,
				"completion_tokens": 3,
				"total_tokens": 14
			}
		});

		let usage = take_finish_reason_usage(&mut message_data, AdapterKind::OpenAI, false);

		assert!(usage.is_none());
		assert_eq!(message_data["usage"]["prompt_tokens"], 11);
	}

	#[test]
	fn test_tool_call_slots_keep_explicit_indexes() {
		let mut slots = ToolCallSlots::default();
		assert_eq!(slots.slot(Some(0), Some("a"), true), Some(0));
		assert_eq!(slots.slot(Some(0), None, false), Some(0));
		assert_eq!(slots.slot(Some(1), Some("b"), true), Some(1));
	}

	#[test]
	fn test_tool_call_slots_without_index_follow_the_id() {
		let mut slots = ToolCallSlots::default();
		// Two parallel calls; the second one's arguments arrive in two deltas, one repeating its id.
		assert_eq!(slots.slot(None, Some("a"), true), Some(0));
		assert_eq!(slots.slot(None, Some("b"), true), Some(1));
		assert_eq!(slots.slot(None, Some("b"), false), Some(1));
		assert_eq!(slots.slot(None, None, false), Some(1));
		assert_eq!(slots.slot(None, Some("c"), true), Some(2));
	}

	#[test]
	fn test_tool_call_slots_interleaved_ids_without_index_continue_their_call() {
		let mut slots = ToolCallSlots::default();
		assert_eq!(slots.slot(None, Some("a"), true), Some(0));
		assert_eq!(slots.slot(None, Some("b"), true), Some(1));
		assert_eq!(slots.slot(None, Some("a"), false), Some(0));
	}

	#[test]
	fn test_tool_call_slots_continue_the_last_used_slot_not_the_highest() {
		let mut slots = ToolCallSlots::default();
		assert_eq!(slots.slot(Some(0), None, true), Some(0));
		assert_eq!(slots.slot(Some(1), None, true), Some(1));
		assert_eq!(slots.slot(Some(0), None, false), Some(0));
		assert_eq!(slots.slot(None, None, false), Some(0));
	}

	#[test]
	fn test_tool_call_slots_reject_an_oversized_index() {
		let mut slots = ToolCallSlots::default();
		assert_eq!(slots.slot(Some(usize::MAX), None, true), None);
		assert_eq!(slots.slot(Some(MAX_TOOL_CALL_SLOT + 1), None, true), None);
		assert_eq!(
			slots.slot(Some(MAX_TOOL_CALL_SLOT), None, true),
			Some(MAX_TOOL_CALL_SLOT)
		);
		// A rejected delta leaves the routing state untouched.
		let mut slots = ToolCallSlots::default();
		assert_eq!(slots.slot(Some(usize::MAX), Some("a"), true), None);
		assert_eq!(slots.slot(None, Some("b"), true), Some(0));
	}

	#[test]
	fn test_tool_call_slots_without_index_or_id_follow_the_function_name() {
		let mut slots = ToolCallSlots::default();
		assert_eq!(slots.slot(None, None, true), Some(0));
		assert_eq!(slots.slot(None, None, false), Some(0));
		// Documented limitation: a repeated name without an id starts a new call.
		assert_eq!(slots.slot(None, None, true), Some(1));
	}
}
