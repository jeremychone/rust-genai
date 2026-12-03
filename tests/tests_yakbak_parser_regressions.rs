//! Yakbak replay coverage for provider response parsing regressions.

mod support;

use futures::StreamExt;
use genai::Error;
use genai::chat::{ChatMessage, ChatOptions, ChatRequest, ChatStreamEvent, ContentPart, StopReason, ToolResponse};
use serde_json::json;
use support::yakbak::{REPLAY_CHUNK_SIZE, replay_client};
use support::{TestResult, extract_stream_end};

// #340: retain a tool call when max_tokens ends an open Anthropic block.
#[tokio::test]
async fn anthropic_max_tokens_retains_partial_tool_call() -> TestResult<()> {
	let (client, _server) = replay_client("anthropic", "max_tokens_tool_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"anthropic::claude-opus-5",
			ChatRequest::from_user("Write a summary"),
			Some(&options),
		)
		.await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	let calls = end.captured_tool_calls().ok_or("partial Anthropic tool call")?;
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].call_id, "toolu_fixture");
	assert_eq!(calls[0].fn_arguments, json!("{\"summary\":\"The American Rev"));
	assert!(matches!(end.captured_stop_reason, Some(StopReason::MaxTokens(_))));
	Ok(())
}

// #339: retain partial Responses tool arguments at response.incomplete.
#[tokio::test]
async fn responses_incomplete_retains_partial_tool_call() -> TestResult<()> {
	let (client, _server) = replay_client("openai_resp", "incomplete_tool_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"openai_resp::gpt-6-luna",
			ChatRequest::from_user("Write a summary"),
			Some(&options),
		)
		.await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	let calls = end.captured_tool_calls().ok_or("partial Responses tool call")?;
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].fn_arguments, json!("{\"summary\":\"The American Rev"));
	assert!(matches!(end.captured_stop_reason, Some(StopReason::MaxTokens(_))));
	Ok(())
}

// #332: completed arguments override a partial delta.
#[tokio::test]
async fn responses_done_arguments_override_partial_delta() -> TestResult<()> {
	let (client, _server) = replay_client("openai_resp", "arguments_on_done_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"openai_resp::gpt-6-luna",
			ChatRequest::from_user("Weather"),
			Some(&options),
		)
		.await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	let calls = end.captured_tool_calls().ok_or("Responses tool call")?;
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].fn_arguments, json!({"city":"Paris"}));
	Ok(())
}

// #344: keep the nonstream reasoning summary and a single tool call.
#[tokio::test]
async fn responses_nonstream_keeps_reasoning_and_one_tool_call() -> TestResult<()> {
	let (client, _server) = replay_client("openai_resp", "nonstream_reasoning_regression").await?;
	let response = client
		.exec_chat("openai_resp::gpt-6-luna", ChatRequest::from_user("Weather"), None)
		.await?;
	let calls = response.tool_calls();
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].call_id, "call_once");
	assert_eq!(calls[0].fn_arguments, json!({"city":"Paris"}));
	assert_eq!(response.reasoning_content.as_deref(), Some("Check Paris."));
	Ok(())
}

// #301: preserve OpenRouter reasoning_details in provider order.
#[tokio::test]
async fn openrouter_preserves_reasoning_details_order() -> TestResult<()> {
	let (client, _server) = replay_client("open_router", "reasoning_details_regression").await?;
	let response = client
		.exec_chat(
			"open_router::anthropic/claude-sonnet-4",
			ChatRequest::from_user("Read first"),
			None,
		)
		.await?;
	let parts = response.content.parts();
	let ContentPart::Custom(first) = &parts[0] else {
		return Err("missing first reasoning detail".into());
	};
	let ContentPart::Custom(second) = &parts[1] else {
		return Err("missing second reasoning detail".into());
	};
	assert_eq!(first.data()["signature"], "fixture-signature");
	assert_eq!(second.data()["data"], "fixture-opaque");
	assert_eq!(response.tool_calls().len(), 1);
	Ok(())
}

// #301 follow-up: a streamed answer keeps its reasoning_details, one per signed block, and
// the next request sends them back.
#[tokio::test]
async fn openrouter_stream_keeps_reasoning_details_for_the_next_turn() -> TestResult<()> {
	let (client, server) = replay_client("open_router", "reasoning_details_stream_regression").await?;
	let model = "open_router::anthropic/claude-sonnet-4";
	let options = ChatOptions::default().with_stream_accumulation(true);
	let request = ChatRequest::from_user("Read first");
	let res = client.exec_chat_stream(model, request.clone(), Some(&options)).await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	let content = end.captured_content.ok_or("OpenRouter assistant content")?;
	let details: Vec<_> = content
		.parts()
		.iter()
		.filter_map(|part| part.as_custom().map(|custom| custom.data().clone()))
		.collect();
	let expected = json!([
		{"type": "reasoning.text", "text": "Read first.", "format": "anthropic-claude-v1", "index": 0, "signature": "fixture-signature-1"},
		{"type": "reasoning.text", "text": "Now the runbook.", "format": "anthropic-claude-v1", "index": 0, "signature": "fixture-signature-2"}
	]);
	assert_eq!(json!(details), expected);

	let continuation = request
		.append_message(ChatMessage::assistant(content))
		.append_message(ToolResponse::new("call_read", "Restart the service."));
	client.exec_chat(model, continuation, None).await?;
	let requests = server.replay_requests().await;
	assert_eq!(requests[1]["messages"][1]["reasoning_details"], expected);
	Ok(())
}

// A stream's tool call indexes can have gaps: each call keeps its own arguments, and a gap
// adds no calls of its own, and a huge index allocates nothing.
#[tokio::test]
async fn openrouter_stream_keeps_tool_calls_with_sparse_indexes_apart() -> TestResult<()> {
	let (client, _server) = replay_client("open_router", "tool_call_sparse_index_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"open_router::fixture-model",
			ChatRequest::from_user("Read first"),
			Some(&options),
		)
		.await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	let calls = end.captured_tool_calls().ok_or("OpenRouter tool calls")?;
	let calls: Vec<_> = calls
		.iter()
		.map(|call| (call.call_id.as_str(), call.fn_name.as_str(), call.fn_arguments.clone()))
		.collect();
	assert_eq!(
		calls,
		[
			("call_two", "read_file", json!({"path": "/runbook"})),
			("call_seven", "list_dir", json!({})),
			("call_max", "stat_file", json!({})),
		]
	);
	Ok(())
}

// A gateway that ignores `stream: true` answers one JSON completion with a 200: the stream ends
// with an error carrying the status, content type, and body, not quietly without an `End`.
#[tokio::test]
async fn openai_stream_answered_with_plain_json_ends_with_the_body() -> TestResult<()> {
	let (client, _server) = replay_client("openai", "stream_not_sse_regression").await?;
	let res = client
		.exec_chat_stream("gpt-4o-mini", ChatRequest::from_user("hi"), None)
		.await?;
	let events: Vec<_> = res.stream.collect().await;
	assert!(
		!events.iter().any(|event| matches!(event, Ok(ChatStreamEvent::End(_)))),
		"a body that is not SSE has no end"
	);
	let error = events
		.into_iter()
		.find_map(|event| event.err())
		.ok_or("the stream should end with an error")?;
	let Error::WebStream { error, .. } = error else {
		return Err(format!("expected Error::WebStream, got: {error}").into());
	};
	let Some(Error::StreamResponseNotSse {
		status,
		content_type,
		body,
	}) = error.downcast_ref::<Error>()
	else {
		return Err(format!("expected Error::StreamResponseNotSse, got: {error}").into());
	};
	assert_eq!(status.as_u16(), 200);
	assert_eq!(content_type, "application/json");
	assert!(body.contains(r#""object":"chat.completion""#), "body: {body}");
	Ok(())
}

// #302: keep each Gemini signature next to the part it arrived on.
#[tokio::test]
async fn gemini_nonstream_keeps_signature_on_function_call() -> TestResult<()> {
	let (client, _server) = replay_client("gemini", "nonstream_signature_regression").await?;
	let response = client
		.exec_chat("gemini-3-flash", ChatRequest::from_user("Weather"), None)
		.await?;
	let calls = response.tool_calls();
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].call_id, "call_gemini_fixture");
	assert_eq!(
		calls[0].thought_signatures.as_deref(),
		Some(["fixture-signature".to_string()].as_slice())
	);
	let parts = response.content.parts();
	assert!(matches!(&parts[0], ContentPart::ThoughtSignature(s) if s == "fixture-text-signature"));
	assert!(matches!(&parts[1], ContentPart::Text(s) if s == "Checking Cairo."));
	assert!(matches!(&parts[2], ContentPart::ThoughtSignature(s) if s == "fixture-signature"));
	assert!(matches!(&parts[3], ContentPart::ToolCall(_)));
	assert!(matches!(&parts[4], ContentPart::Text(s) if s == "Done."));
	Ok(())
}

// #335: the provider call ID must return on both the call and its response.
#[tokio::test]
async fn gemini_stream_keeps_provider_function_call_id() -> TestResult<()> {
	let (client, server) = replay_client("gemini", "function_call_id_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let request = ChatRequest::from_user("Weather");
	let res = client
		.exec_chat_stream("gemini-3-flash", request.clone(), Some(&options))
		.await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	let calls = end.captured_tool_calls().ok_or("Gemini function call")?;
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].call_id, "call_gemini_fixture");
	let call_id = calls[0].call_id.clone();
	let content = end.captured_content.ok_or("Gemini assistant content")?;
	let continuation = request
		.append_message(ChatMessage::assistant(content))
		.append_message(ToolResponse::new(call_id, "Sunny"));
	client.exec_chat("gemini-3-flash", continuation, None).await?;
	let requests = server.replay_requests().await;
	let parts = requests[1]["contents"][1]["parts"].as_array().ok_or("assistant parts")?;
	assert!(parts.iter().any(|part| part["functionCall"]["id"] == "call_gemini_fixture"));
	let parts = requests[1]["contents"][2]["parts"].as_array().ok_or("tool response parts")?;
	assert!(parts.iter().any(|part| part["functionResponse"]["id"] == "call_gemini_fixture"));
	Ok(())
}

// #328: Mistral thinking chunks remain separate from answer text.
#[tokio::test]
async fn mistral_stream_separates_thinking_and_answer() -> TestResult<()> {
	let (client, _server) = replay_client("mistral", "thinking_chunks_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"mistral::mistral-large-4",
			ChatRequest::from_user("17 x 23?"),
			Some(&options),
		)
		.await?;
	let extract = extract_stream_end(res.stream).await?;
	assert_eq!(extract.reasoning_content.as_deref(), Some("17 x 23 = 391."));
	assert_eq!(extract.content.as_deref(), Some("391"));
	Ok(())
}

// Responses stream keeps reasoning summary from `output_item.done` (when no reasoning delta
// events were emitted) and preserves `thought_signatures` across `response.incomplete`.
#[tokio::test]
async fn responses_stream_captures_done_reasoning_and_incomplete_signatures() -> TestResult<()> {
	let (client, _server) = replay_client("openai_resp", "stream_reasoning_done_and_incomplete_regression").await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"openai_resp::gpt-6-luna",
			ChatRequest::from_user("Write a summary"),
			Some(&options),
		)
		.await?;
	let end = extract_stream_end(res.stream).await?.stream_end;
	assert_eq!(end.captured_reasoning_content.as_deref(), Some("Check Paris."));
	assert_eq!(
		end.captured_thought_signatures().as_deref(),
		Some(["fixture-opaque-reasoning"].as_slice())
	);
	let calls = end.captured_tool_calls().ok_or("partial Responses tool call")?;
	assert_eq!(calls.len(), 1);
	assert_eq!(
		calls[0].thought_signatures.as_deref(),
		Some(["fixture-opaque-reasoning".to_string()].as_slice())
	);
	assert!(matches!(end.captured_stop_reason, Some(StopReason::MaxTokens(_))));
	Ok(())
}

// Anthropic non-stream response with an unsigned thinking block (e.g. Anthropic-compatible
// backends that omit `signature`) still parses and preserves `reasoning_content` for tool use.
#[tokio::test]
async fn anthropic_nonstream_unsigned_thinking_preserves_reasoning_for_tool_use() -> TestResult<()> {
	let (client, _server) = replay_client("anthropic", "unsigned_thinking_nonstream_regression").await?;
	let response = client
		.exec_chat("anthropic::claude-opus-5", ChatRequest::from_user("Weather"), None)
		.await?;
	assert_eq!(response.reasoning_content.as_deref(), Some("Plan the weather lookup."));
	assert!(response.content.thought_signatures().is_empty());
	let assistant = response
		.into_assistant_message_for_tool_use()
		.ok_or("assistant tool-use message")?;
	assert!(assistant.content.contains_reasoning_content());
	assert!(
		assistant
			.content
			.parts()
			.iter()
			.any(|p| p.as_reasoning_content() == Some("Plan the weather lookup."))
	);
	Ok(())
}

// #408: a `\r\n` split across two chunks doesn't end the event early. The cassette uses CRLF
// and a long thinking signature pads it so the first replay chunk ends between the `\r` and
// `\n` after `event: content_block_delta`, which used to drop the " from" delta.
#[tokio::test]
async fn anthropic_stream_keeps_delta_when_crlf_splits_across_chunks() -> TestResult<()> {
	let scenario = "crlf_chunk_split_regression";
	let cassette = std::fs::read(format!("tests/data/yakbak/anthropic/{scenario}/response_000.txt"))?;
	assert!(
		cassette[..REPLAY_CHUNK_SIZE].ends_with(b"event: content_block_delta\r")
			&& cassette[REPLAY_CHUNK_SIZE] == b'\n',
		"the cassette must split `\\r\\n` at the replay chunk boundary"
	);

	let (client, _server) = replay_client("anthropic", scenario).await?;
	let options = ChatOptions::default().with_stream_accumulation(true);
	let res = client
		.exec_chat_stream(
			"anthropic::claude-haiku-4-5",
			ChatRequest::from_user("Hello"),
			Some(&options),
		)
		.await?;
	let end = extract_stream_end(res.stream).await?;
	assert_eq!(end.content.as_deref(), Some("Hello from the other side."));
	Ok(())
}
