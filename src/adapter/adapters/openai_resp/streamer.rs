use super::{RespResponse, extract_resp_reasoning_texts};
use crate::adapter::adapters::support::{StreamerCapturedData, StreamerOptions, new_frame_tap};
use crate::adapter::inter_stream::{InterStreamEnd, InterStreamEvent};
use crate::chat::{ChatOptionsSet, ContentPart, StopReason, ToolCall};
use crate::webc::{Event, EventSourceStream};
use crate::{Error, ModelIden, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::pin::Pin;
use std::task::{Context, Poll};
use value_ext::JsonValueExt;

pub struct OpenAIRespStreamer {
	inner: EventSourceStream,
	options: StreamerOptions,

	// -- Set by the poll_next
	/// Flag to prevent polling the EventSource after a MessageStop event
	done: bool,
	/// Set when the stream said it ended without a readable terminal event: a `[DONE]` frame (sent by some
	/// Responses-compatible endpoints) or a `response.completed` / `response.incomplete` frame that failed to parse.
	saw_end_marker: bool,
	captured_data: StreamerCapturedData,

	in_progress_tool_calls: BTreeMap<usize, ToolCall>,
	custom_tool_call_indexes: BTreeSet<usize>,
	streamed_reasoning_indexes: BTreeSet<usize>,
	text_phases: BTreeMap<usize, bool>,
	pending_text_deltas: BTreeMap<usize, Vec<String>>,
	// Keep wire arrival order for legacy capture until we know whether the turn contains commentary.
	captured_text_deltas: Vec<(usize, usize, String)>,
	pending_events: VecDeque<InterStreamEvent>,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "type")]
enum RespStreamEvent {
	#[serde(rename = "response.created")]
	ResponseCreated {
		#[serde(default)]
		_response: Value,
	},

	#[serde(rename = "response.output_item.added")]
	OutputItemAdded { output_index: usize, item: Value },

	#[serde(rename = "response.output_item.done")]
	OutputItemDone {
		#[serde(default)]
		output_index: usize,
		item: Value,
	},

	#[serde(rename = "response.content_part.added")]
	ContentPartAdded {
		#[serde(default)]
		_output_index: usize,
		#[serde(default)]
		_content_index: usize,
		#[serde(default)]
		_part: Value,
	},

	#[serde(rename = "response.output_text.delta")]
	OutputTextDelta {
		#[serde(default)]
		output_index: usize,
		#[serde(default)]
		content_index: usize,
		delta: String,
	},

	#[serde(rename = "response.reasoning_text.delta")]
	ReasoningTextDelta {
		#[serde(default)]
		output_index: usize,
		#[serde(default)]
		_content_index: usize,
		delta: String,
	},

	// Responses API emits distilled reasoning *summaries* under a
	// separate event family when the request opts into
	// `reasoning.summary = "detailed"`. These are not identical to
	// the raw reasoning-text stream; they're a provider-side summary
	// of the reasoning. Treat them the same way at the adapter layer
	// — append into `captured_data.reasoning_content` — so callers
	// get a single normalized stream regardless of which family the
	// provider chose to emit. Without this handler the summary
	// events fell through to `Unknown` and the reasoning_content
	// field came back empty despite a correct request.
	#[serde(rename = "response.reasoning_summary_text.delta")]
	ReasoningSummaryTextDelta {
		#[serde(default)]
		output_index: usize,
		#[serde(default)]
		_summary_index: usize,
		delta: String,
	},

	#[serde(rename = "response.function_call_arguments.delta")]
	FunctionCallArgumentsDelta {
		#[serde(default)]
		output_index: usize,
		delta: String,
	},

	#[serde(rename = "response.custom_tool_call_input.delta")]
	CustomToolCallInputDelta {
		#[serde(default)]
		output_index: usize,
		delta: String,
	},

	#[serde(rename = "response.completed")]
	ResponseCompleted { response: RespResponse },

	#[serde(rename = "response.failed")]
	ResponseFailed { response: RespResponse },

	#[serde(rename = "response.incomplete")]
	ResponseIncomplete { response: RespResponse },

	#[serde(rename = "error")]
	Error,

	#[serde(other)]
	Unknown,
}

impl OpenAIRespStreamer {
	pub fn new(inner: EventSourceStream, model_iden: ModelIden, options_set: ChatOptionsSet<'_, '_>) -> Self {
		let frame_tap = new_frame_tap(&model_iden, &options_set);

		Self {
			inner: inner.with_frame_tap(frame_tap),
			done: false,
			saw_end_marker: false,
			options: StreamerOptions::new(model_iden, options_set),
			captured_data: Default::default(),
			in_progress_tool_calls: BTreeMap::new(),
			custom_tool_call_indexes: BTreeSet::new(),
			streamed_reasoning_indexes: BTreeSet::new(),
			text_phases: BTreeMap::new(),
			pending_text_deltas: BTreeMap::new(),
			captured_text_deltas: Vec::new(),
			pending_events: VecDeque::new(),
		}
	}

	/// Clones the frame tap (if any), so `ChatStream` can fire the terminal sink hooks.
	pub fn frame_tap(&self) -> Option<crate::webc::FrameTap> {
		self.inner.frame_tap()
	}

	/// Moves the tool calls streamed so far into `captured_data` (when capturing them),
	/// parsing function call arguments that are JSON. Falls back to the function calls
	/// listed in the terminal response's `output` when none were streamed.
	fn capture_tool_calls(&mut self, output: &[Value]) -> Vec<usize> {
		let mut tool_calls = Vec::new();
		let mut tool_indexes = Vec::new();
		for (index, mut tc) in std::mem::take(&mut self.in_progress_tool_calls) {
			// Parse arguments if they are strings
			if !self.custom_tool_call_indexes.contains(&index)
				&& let Some(args_str) = tc.fn_arguments.as_str()
				&& let Ok(args_val) = serde_json::from_str(args_str)
			{
				tc.fn_arguments = args_val;
			}
			tool_calls.push(tc);
			tool_indexes.push(index);
		}

		// Fallback: if no tool calls were captured incrementally
		// (e.g., the server sent only the terminal response without
		// preceding OutputItemAdded / FunctionCallArgumentsDelta
		// events), extract them from the response.output payload.
		if tool_calls.is_empty() {
			for (index, item) in output.iter().enumerate() {
				let item_type = item.x_get_str("type").ok();
				if matches!(item_type, Some("function_call" | "custom_tool_call")) {
					let call_id = item.x_get_str("call_id").unwrap_or_default().to_string();
					let fn_name = item.x_get_str("name").unwrap_or_default().to_string();
					let args_str = if item_type == Some("custom_tool_call") {
						item.x_get_str("input").unwrap_or_default()
					} else {
						item.x_get_str("arguments").unwrap_or_default()
					};
					let fn_arguments = if item_type == Some("custom_tool_call") {
						Value::String(args_str.to_string())
					} else {
						serde_json::from_str(args_str).unwrap_or_else(|_| Value::String(args_str.to_string()))
					};

					tool_calls.push(ToolCall {
						call_id,
						fn_name,
						fn_arguments,
						thought_signatures: None,
					});
					tool_indexes.push(index);
				}
			}
		}

		if self.options.capture_tool_calls && !tool_calls.is_empty() {
			self.captured_data.tool_calls = Some(tool_calls);
		}
		tool_indexes
	}

	/// Fallback extraction of encrypted reasoning blobs (`thought_signatures`) and
	/// reasoning summary/content text from the terminal response's `output` items
	/// when they were not already captured from incremental stream events.
	fn capture_reasoning_output(&mut self, output: &[Value]) {
		if !self.options.capture_reasoning_content {
			return;
		}

		// Extract encrypted reasoning content from output items
		// (OpenAI equivalent of Gemini thought signatures).
		// Only used as a fallback — `output_item.done` is the
		// primary source. Some backends don't echo `output` in
		// `response.completed` (it comes back empty), but for
		// backends that do, this picks up anything missed.
		if self.captured_data.thought_signatures.is_none() {
			let mut thought_sigs: Vec<String> = Vec::new();
			for item in output {
				if item.x_get_str("type").ok() == Some("reasoning")
					&& let Ok(encrypted) = item.x_get_str("encrypted_content")
					&& !encrypted.is_empty()
				{
					thought_sigs.push(encrypted.to_string());
				}
			}
			if !thought_sigs.is_empty() {
				self.captured_data.thought_signatures = Some(thought_sigs);
			}
		}

		if self.captured_data.reasoning_content.is_none() {
			let mut reasoning_parts: Vec<String> = Vec::new();
			for item in output {
				reasoning_parts.extend(extract_resp_reasoning_texts(item));
			}
			if !reasoning_parts.is_empty() {
				self.captured_data.reasoning_content = Some(reasoning_parts.join("\n"));
			}
		}
	}

	fn resolve_text_phase(&mut self, output_index: usize, is_commentary: bool) {
		let is_commentary = *self.text_phases.entry(output_index).or_insert(is_commentary);
		if let Some(deltas) = self.pending_text_deltas.remove(&output_index) {
			self.pending_events.extend(deltas.into_iter().map(|delta| text_event(delta, is_commentary)));
		}
	}

	fn capture_ordered_content(&mut self, tool_indexes: Vec<usize>) -> Option<Vec<ContentPart>> {
		let deltas = std::mem::take(&mut self.captured_text_deltas);
		let is_commentary = |index: &usize| self.text_phases.get(index) == Some(&true);
		if !deltas.iter().any(|(index, _, _)| is_commentary(index)) {
			if !deltas.is_empty() {
				self.captured_data.content = Some(deltas.into_iter().map(|(_, _, delta)| delta).collect());
			}
			return None;
		}

		let mut text_parts = BTreeMap::<(usize, usize), String>::new();
		for (output_index, content_index, delta) in deltas {
			text_parts.entry((output_index, content_index)).or_default().push_str(&delta);
		}
		let mut parts: Vec<_> = text_parts
			.into_iter()
			.map(|((index, _), text)| {
				let part = if is_commentary(&index) {
					ContentPart::Commentary(text)
				} else {
					ContentPart::Text(text)
				};
				(index, part)
			})
			.collect();
		if let Some(tool_calls) = self.captured_data.tool_calls.take() {
			parts.extend(tool_indexes.into_iter().zip(tool_calls.into_iter().map(ContentPart::ToolCall)));
		}
		parts.sort_by_key(|(index, _)| *index);
		Some(parts.into_iter().map(|(_, part)| part).collect())
	}

	fn finish(&mut self, output: &[Value], response_id: Option<String>) -> Poll<Option<Result<InterStreamEvent>>> {
		self.done = true;
		while let Some((&index, _)) = self.pending_text_deltas.first_key_value() {
			let is_commentary = output.get(index).and_then(message_phase).unwrap_or(false);
			self.resolve_text_phase(index, is_commentary);
		}

		let tool_indexes = self.capture_tool_calls(output);
		self.capture_reasoning_output(output);
		let ordered_content = self.capture_ordered_content(tool_indexes);
		let end = self.take_end(response_id);
		self.pending_events.push_back(match ordered_content {
			Some(parts) => InterStreamEvent::EndWithOrderedContent(end, parts),
			None => InterStreamEvent::End(end),
		});
		Poll::Ready(self.pending_events.pop_front().map(Ok))
	}

	fn take_end(&mut self, response_id: Option<String>) -> InterStreamEnd {
		InterStreamEnd {
			captured_usage: self.captured_data.usage.take(),
			captured_stop_reason: self.captured_data.stop_reason.take().map(StopReason::from),
			captured_text_content: self.captured_data.content.take(),
			captured_reasoning_content: self.captured_data.reasoning_content.take(),
			captured_tool_calls: self.captured_data.tool_calls.take(),
			captured_thought_signatures: self.captured_data.thought_signatures.take(),
			captured_thought_blocks: None,
			captured_response_id: response_id,
		}
	}
}

impl futures::Stream for OpenAIRespStreamer {
	type Item = Result<InterStreamEvent>;

	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
		if let Some(event) = self.pending_events.pop_front() {
			return Poll::Ready(Some(Ok(event)));
		}
		if self.done {
			return Poll::Ready(None);
		}

		while let Poll::Ready(event) = Pin::new(&mut self.inner).poll_next(cx) {
			match event {
				Some(Ok(Event::Open)) => return Poll::Ready(Some(Ok(InterStreamEvent::Start))),
				Some(Ok(Event::Message(message))) => {
					let stream_event: RespStreamEvent = match serde_json::from_str(&message.data) {
						Ok(stream_event) => stream_event,
						Err(serde_error) => {
							if message.data.trim() == "[DONE]" {
								self.saw_end_marker = true;
								continue;
							}
							match terminal_frame_type(&message.data) {
								// An unreadable failure must not pass as a clean finish.
								Some(TerminalFrame::Failed) => {
									self.done = true;
									return Poll::Ready(Some(Err(Error::StreamParse {
										model_iden: self.options.model_iden.clone(),
										serde_error,
									})));
								}
								// The frame says the answer ended, so the text and tool calls gathered are kept (some compatible
								// backends leave required fields out of it).
								Some(TerminalFrame::Completed | TerminalFrame::Incomplete) => {
									self.saw_end_marker = true;
								}
								None => {}
							}
							// If we are in debug, we might want to know about this
							tracing::warn!(
								"OpenAIRespStreamer - fail to parse event (skipping). Cause: {serde_error}. Data: {}",
								message.data
							);
							continue;
						}
					};

					match stream_event {
						RespStreamEvent::ResponseCreated { .. } => {
							// For now, we don't need to do anything with the response object here
							continue;
						}

						RespStreamEvent::OutputItemAdded { output_index, item } => {
							let item_type = item.x_get_str("type").ok();
							if let Some(is_commentary) = message_phase(&item) {
								self.resolve_text_phase(output_index, is_commentary);
								if let Some(event) = self.pending_events.pop_front() {
									return Poll::Ready(Some(Ok(event)));
								}
							}
							if matches!(item_type, Some("function_call" | "custom_tool_call")) {
								if item_type == Some("custom_tool_call") {
									self.custom_tool_call_indexes.insert(output_index);
								}

								let tool_call = tool_call_from_item(&item, String::new());

								self.in_progress_tool_calls.insert(output_index, tool_call);
							}
							continue;
						}

						RespStreamEvent::OutputItemDone { output_index, item } => {
							let item_type = item.x_get_str("type").ok();
							if item_type == Some("message") {
								self.resolve_text_phase(output_index, message_phase(&item).unwrap_or(false));
								if let Some(event) = self.pending_events.pop_front() {
									return Poll::Ready(Some(Ok(event)));
								}
							}
							// Capture encrypted reasoning blobs from `type: "reasoning"`
							// items as they finalise. Some Responses-API-shaped proxies
							// don't include `response.output` in the terminal
							// `response.completed` event — they emit reasoning items only
							// via this stream of `output_item.done` events. Reading them
							// here keeps the prefix cache round-trip working regardless
							// of whether the backend echoes `output` at the end.
							if self.options.capture_reasoning_content && item_type == Some("reasoning") {
								if let Ok(encrypted) = item.x_get_str("encrypted_content")
									&& !encrypted.is_empty()
								{
									self.captured_data
										.thought_signatures
										.get_or_insert_with(Vec::new)
										.push(encrypted.to_string());
								}
								if !self.streamed_reasoning_indexes.contains(&output_index) {
									let texts = extract_resp_reasoning_texts(&item);
									if !texts.is_empty() {
										self.streamed_reasoning_indexes.insert(output_index);
										let joined = texts.join("\n");
										match self.captured_data.reasoning_content {
											Some(ref mut existing) if !existing.is_empty() => {
												existing.push('\n');
												existing.push_str(&joined);
											}
											_ => self.captured_data.reasoning_content = Some(joined),
										}
									}
								}
							}
							// For a function_call, the complete arguments live on `done`. `arguments.delta`
							// may be truncated or arrive before `output_item.added`; a non-empty `arguments` on `done` wins.
							if item_type == Some("function_call")
								&& let Ok(arguments) = item.x_get_str("arguments")
								&& !arguments.is_empty()
							{
								if let Some(tool_call) = self.in_progress_tool_calls.get_mut(&output_index) {
									tool_call.fn_arguments = Value::String(arguments.to_string());
								} else {
									self.in_progress_tool_calls
										.insert(output_index, tool_call_from_item(&item, arguments.to_string()));
								}
							}
							if item_type == Some("custom_tool_call") {
								let input = item.x_get_str("input").unwrap_or_default().to_string();
								self.custom_tool_call_indexes.insert(output_index);
								self.in_progress_tool_calls
									.insert(output_index, tool_call_from_item(&item, input));
							}
							continue;
						}

						RespStreamEvent::ContentPartAdded { .. } => {
							// We can ignore this as deltas will follow
							continue;
						}

						RespStreamEvent::OutputTextDelta {
							output_index,
							content_index,
							delta,
						} => {
							if self.options.capture_content {
								self.captured_text_deltas.push((output_index, content_index, delta.clone()));
							}
							if let Some(&is_commentary) = self.text_phases.get(&output_index) {
								return Poll::Ready(Some(Ok(text_event(delta, is_commentary))));
							}
							self.pending_text_deltas.entry(output_index).or_default().push(delta);
							continue;
						}

						RespStreamEvent::ReasoningTextDelta {
							output_index, delta, ..
						} => {
							self.streamed_reasoning_indexes.insert(output_index);
							if self.options.capture_reasoning_content {
								self.captured_data
									.reasoning_content
									.get_or_insert_with(String::new)
									.push_str(&delta);
							}
							return Poll::Ready(Some(Ok(InterStreamEvent::ReasoningChunk(delta))));
						}

						RespStreamEvent::ReasoningSummaryTextDelta {
							output_index, delta, ..
						} => {
							self.streamed_reasoning_indexes.insert(output_index);
							if self.options.capture_reasoning_content {
								self.captured_data.reasoning_content.get_or_insert_default().push_str(&delta);
							}
							return Poll::Ready(Some(Ok(InterStreamEvent::ReasoningChunk(delta))));
						}

						RespStreamEvent::FunctionCallArgumentsDelta { output_index, delta } => {
							if let Some(tool_call) = self.in_progress_tool_calls.get_mut(&output_index) {
								if let Value::String(args) = &mut tool_call.fn_arguments {
									args.push_str(&delta);
								}

								let tool_call_to_send = tool_call.clone();
								return Poll::Ready(Some(Ok(InterStreamEvent::ToolCallChunk(tool_call_to_send))));
							}
							continue;
						}

						RespStreamEvent::CustomToolCallInputDelta { output_index, delta } => {
							if let Some(tool_call) = self.in_progress_tool_calls.get_mut(&output_index) {
								if let Value::String(input) = &mut tool_call.fn_arguments {
									input.push_str(&delta);
								}
								return Poll::Ready(Some(Ok(InterStreamEvent::ToolCallChunk(tool_call.clone()))));
							}
							continue;
						}

						RespStreamEvent::ResponseCompleted { response } => {
							self.captured_data.stop_reason = Some(response.stop_reason_raw());

							if self.options.capture_usage {
								self.captured_data.usage = response.usage.map(Into::into);
							}

							return self.finish(&response.output, Some(response.id));
						}

						RespStreamEvent::ResponseFailed { response } => {
							self.done = true;
							let error_msg = response
								.error
								.as_ref()
								.and_then(|e| e.x_get_str("message").ok())
								.unwrap_or("OpenAI Response Failed");

							return Poll::Ready(Some(Err(Error::StreamParse {
								model_iden: self.options.model_iden.clone(),
								serde_error: serde::de::Error::custom(error_msg),
							})));
						}

						RespStreamEvent::ResponseIncomplete { response } => {
							self.captured_data.stop_reason = Some(response.stop_reason_raw());
							// A response cut short (e.g., by `max_output_tokens`) keeps the tool
							// calls it streamed, a truncated call with its arguments as far as
							// they got (left as a string when they do not parse).
							self.captured_data.usage = response.usage.map(Into::into);
							return self.finish(&response.output, Some(response.id));
						}

						RespStreamEvent::Error => {
							self.done = true;
							// Unlike response.failed, this event carries the error fields
							// directly. Preserve the whole payload for callers.
							let body =
								serde_json::from_str(&message.data).map_err(|serde_error| Error::StreamParse {
									model_iden: self.options.model_iden.clone(),
									serde_error,
								})?;
							return Poll::Ready(Some(Err(Error::ChatResponse {
								model_iden: self.options.model_iden.clone(),
								body,
							})));
						}

						RespStreamEvent::Unknown => {
							continue;
						}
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
				None => {
					if !self.done {
						self.done = true;
						// The stream closed with no terminal event, so the answer may be cut. Only an end marker excuses it.
						if !self.saw_end_marker {
							return Poll::Ready(Some(Err(Error::StreamParse {
								model_iden: self.options.model_iden.clone(),
								serde_error: serde::de::Error::custom(
									"stream ended before a terminal event (response.completed, response.failed, response.incomplete or error)",
								),
							})));
						}
						// No terminal frame to read the output from, so keep the tool calls that streamed.
						return self.finish(&[], None);
					}
					return Poll::Ready(None);
				}
			}
		}

		Poll::Pending
	}
}

// region:    --- Support

fn message_phase(item: &Value) -> Option<bool> {
	if item.get("type")?.as_str()? != "message" {
		return None;
	}
	match item.get("phase")?.as_str()? {
		"commentary" => Some(true),
		"final_answer" => Some(false),
		_ => None,
	}
}

fn text_event(delta: String, is_commentary: bool) -> InterStreamEvent {
	if is_commentary {
		InterStreamEvent::CommentaryChunk(delta)
	} else {
		InterStreamEvent::Chunk(delta)
	}
}

enum TerminalFrame {
	Completed,
	Failed,
	Incomplete,
}

/// The `type` of a raw frame, when it is one of the events that end a Responses stream.
fn terminal_frame_type(data: &str) -> Option<TerminalFrame> {
	let value: Value = serde_json::from_str(data).ok()?;
	match value.get("type")?.as_str()? {
		"response.completed" => Some(TerminalFrame::Completed),
		"response.failed" => Some(TerminalFrame::Failed),
		"response.incomplete" => Some(TerminalFrame::Incomplete),
		_ => None,
	}
}

fn tool_call_from_item(item: &Value, arguments: String) -> ToolCall {
	ToolCall {
		call_id: item.x_get_str("call_id").unwrap_or_default().to_string(),
		fn_name: item.x_get_str("name").unwrap_or_default().to_string(),
		fn_arguments: Value::String(arguments),
		thought_signatures: None,
	}
}

// endregion: --- Support

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

	use super::*;

	#[test]
	fn recognizes_custom_tool_input_delta_events() -> Result<()> {
		// -- Setup & Fixtures
		let json_val = serde_json::json!({
			"type": "response.custom_tool_call_input.delta",
			"output_index": 3,
			"delta": "*** Begin Patch\n",
		});

		// -- Exec
		let event: RespStreamEvent = serde_json::from_value(json_val)?;

		// -- Check
		assert!(matches!(
			event,
			RespStreamEvent::CustomToolCallInputDelta { output_index: 3, delta }
				if delta == "*** Begin Patch\n"
		));
		Ok(())
	}

	#[test]
	fn incomplete_event_carries_the_reason_the_response_was_cut_short() -> Result<()> {
		// -- Setup & Fixtures
		let json_val = serde_json::json!({
			"type": "response.incomplete",
			"response": {
				"id": "resp_1",
				"status": "incomplete",
				"incomplete_details": {"reason": "content_filter"},
				"model": "gpt-5",
				"output": []
			}
		});

		// -- Exec
		let event: RespStreamEvent = serde_json::from_value(json_val)?;

		// -- Check
		let RespStreamEvent::ResponseIncomplete { response } = event else {
			panic!("should be a response.incomplete event");
		};
		assert!(matches!(
			StopReason::from(response.stop_reason_raw()),
			StopReason::ContentFilter(_)
		));
		Ok(())
	}
}
