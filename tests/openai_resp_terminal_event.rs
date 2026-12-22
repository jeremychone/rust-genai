//! A streaming Responses answer must end with a terminal event. A stream cut before one,
//! or an unreadable `response.failed` frame, ends with an error instead of passing as a
//! complete reply. A `[DONE]` marker, sent by some compatible endpoints, and an unreadable
//! `response.completed` frame, which still says the answer ended, keep ending cleanly.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};

use futures::StreamExt;
use genai::adapter::AdapterKind;
use genai::chat::{ChatOptions, ChatRequest, ChatStreamEvent};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget};

const CREATED: &str = r#"{"type":"response.created","response":{"id":"resp1","status":"in_progress"}}"#;
const TEXT_DELTA: &str = r#"{"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"Hel"}"#;
const TOOL_CALL_ADDED: &str = r#"{"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","call_id":"call_1","name":"think","arguments":""}}"#;
const TOOL_CALL_DELTA: &str =
	r#"{"type":"response.function_call_arguments.delta","output_index":1,"delta":"{\"a\":1}"}"#;
const COMPLETED: &str = r#"{"type":"response.completed","response":{"id":"resp1","status":"completed","model":"gpt-5","output":[],"usage":{"input_tokens":1,"output_tokens":1}}}"#;

#[tokio::test]
async fn test_terminal_event_completed_ends_normally() {
	let outcome = run(&[CREATED, TEXT_DELTA, COMPLETED]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_stream_cut_before_terminal_event_is_an_error() {
	let outcome = run(&[CREATED, TEXT_DELTA]).await;

	assert_eq!(outcome.errors.len(), 1, "expected one error: {:?}", outcome.errors);
	assert!(
		outcome.errors.first().is_some_and(|error| error.contains("terminal event")),
		"unexpected error: {:?}",
		outcome.errors
	);
	assert!(!outcome.saw_end, "a cut stream must not end as a finished reply");
}

#[tokio::test]
async fn test_terminal_event_done_marker_ends_normally() {
	let outcome = run(&[CREATED, TEXT_DELTA, "[DONE]"]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_done_marker_after_completed_ends_normally() {
	let outcome = run(&[CREATED, TEXT_DELTA, COMPLETED, "[DONE]"]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_unreadable_failed_frame_is_an_error() {
	// `response.failed` without its `response` object.
	let outcome = run(&[CREATED, TEXT_DELTA, r#"{"type":"response.failed"}"#]).await;

	assert_eq!(outcome.errors.len(), 1, "expected one error: {:?}", outcome.errors);
	assert!(
		outcome.errors.first().is_some_and(|error| error.contains("missing field")),
		"unexpected error: {:?}",
		outcome.errors
	);
	assert!(!outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_unreadable_completed_frame_keeps_the_answer() {
	// `response.completed` without its `response` object: some compatible backends omit required fields.
	let outcome = run(&[CREATED, TEXT_DELTA, r#"{"type":"response.completed"}"#]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
	assert_eq!(outcome.text.as_deref(), Some("Hel"));
}

#[tokio::test]
async fn test_terminal_event_unreadable_completed_frame_keeps_streamed_tool_calls() {
	let outcome = run(&[CREATED, TOOL_CALL_ADDED, TOOL_CALL_DELTA, r#"{"type":"response.completed"}"#]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
	assert_eq!(outcome.tool_calls, 1);
}

#[tokio::test]
async fn test_terminal_event_done_marker_keeps_streamed_tool_calls() {
	let outcome = run(&[CREATED, TOOL_CALL_ADDED, TOOL_CALL_DELTA, "[DONE]"]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
	assert_eq!(outcome.tool_calls, 1);
}

#[tokio::test]
async fn test_terminal_event_connection_cut_mid_answer_is_reported_once() {
	// The server announces more bytes than it sends, then closes the connection.
	let body = sse(&[CREATED, TEXT_DELTA]);
	let port = serve_with_length("200 OK", body.len() + 500, body);
	let outcome = run_on_port(port).await;

	assert_eq!(outcome.errors.len(), 1, "expected one error: {:?}", outcome.errors);
	assert!(!outcome.saw_end, "a cut connection must not end as a finished reply");
}

#[tokio::test]
async fn test_terminal_event_http_error_is_reported_once() {
	let body = r#"{"error":{"message":"rate limited"}}"#.to_string();
	let outcome = run_with_status("429 Too Many Requests", body).await;

	assert_eq!(outcome.errors.len(), 1, "expected one error: {:?}", outcome.errors);
	assert!(!outcome.saw_end);
}

// region:    --- Support

fn serve(status: &str, body: String) -> u16 {
	serve_with_length(status, body.len(), body)
}

/// Like `serve`, but announces `content_length` bytes, so a shorter body is a connection cut mid-answer.
fn serve_with_length(status: &str, content_length: usize, body: String) -> u16 {
	let status = status.to_string();
	let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
	let port = listener.local_addr().expect("addr").port();
	std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().expect("accept");
		let mut buf = [0_u8; 8192];
		let _ = stream.read(&mut buf);
		let header = format!(
			"HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\nContent-Length: {content_length}\r\n\r\n"
		);
		stream.write_all(header.as_bytes()).expect("header");
		stream.write_all(body.as_bytes()).expect("body");
		let _ = stream.shutdown(Shutdown::Both);
	});
	port
}

fn sse(frames: &[&str]) -> String {
	frames.iter().map(|frame| format!("data: {frame}\n\n")).collect()
}

/// What the caller sees: whether the stream ended with an `End` event, and every error it returned.
struct Outcome {
	saw_end: bool,
	text: Option<String>,
	tool_calls: usize,
	errors: Vec<String>,
}

async fn run(frames: &[&str]) -> Outcome {
	run_with_status("200 OK", sse(frames)).await
}

async fn run_with_status(status: &str, body: String) -> Outcome {
	let port = serve(status, body);
	run_on_port(port).await
}

async fn run_on_port(port: u16) -> Outcome {
	let client = Client::builder().build().expect("client");
	let target = ServiceTarget {
		endpoint: Endpoint::from_owned(format!("http://127.0.0.1:{port}/v1/")),
		auth: AuthData::Key("test".to_string()),
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5"),
	};
	let options = ChatOptions::default().with_stream_accumulation(true);
	let mut outcome = Outcome {
		saw_end: false,
		text: None,
		tool_calls: 0,
		errors: Vec::new(),
	};
	let response = match client
		.exec_chat_stream(target, ChatRequest::from_user("hi"), Some(&options))
		.await
	{
		Ok(response) => response,
		Err(err) => {
			outcome.errors.push(err.to_string());
			return outcome;
		}
	};

	// Keep polling to the end: an error must be followed by nothing, not by a second error or an `End`.
	let mut stream = response.stream;
	while let Some(event) = stream.next().await {
		match event {
			Ok(ChatStreamEvent::End(end)) => {
				outcome.saw_end = true;
				outcome.text = end.captured_first_text().map(str::to_string);
				outcome.tool_calls = end.captured_tool_calls().map_or(0, |calls| calls.len());
			}
			Ok(_) => {}
			Err(err) => outcome.errors.push(err.to_string()),
		}
	}
	outcome
}

// endregion: --- Support
