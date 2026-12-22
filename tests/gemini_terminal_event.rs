//! A streaming Gemini answer must end with a `finishReason` chunk. A stream cut before one ends
//! with an error instead of passing as a complete reply, and no `End` follows an error.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};

use futures::StreamExt;
use genai::adapter::AdapterKind;
use genai::chat::{ChatRequest, ChatStreamEvent};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget};

/// Serves one response. A `content_length` longer than the body is a connection cut mid-answer.
fn serve(status: &str, content_length: usize, body: String) -> u16 {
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

const TEXT: &str = r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"Hel"}]},"index":0}]}"#;
const LAST_TEXT: &str =
	r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"lo"}]},"finishReason":"STOP","index":0}]}"#;
const FINISH_ONLY: &str = r#"{"candidates":[{"finishReason":"STOP","index":0}]}"#;
const ERROR_PAYLOAD: &str = r#"{"error":{"code":500,"message":"internal","status":"INTERNAL"}}"#;

/// What the caller sees: whether the stream ended with an `End` event, and every error it returned.
struct Outcome {
	saw_end: bool,
	errors: Vec<String>,
}

async fn run(frames: &[&str]) -> Outcome {
	let body = sse(frames);
	run_on_port(serve("200 OK", body.len(), body)).await
}

async fn run_on_port(port: u16) -> Outcome {
	let client = Client::builder().build().expect("client");
	let target = ServiceTarget {
		endpoint: Endpoint::from_owned(format!("http://127.0.0.1:{port}/v1beta/")),
		auth: AuthData::Key("test".to_string()),
		model: ModelIden::new(AdapterKind::Gemini, "gemini-2.5-flash"),
	};
	let mut outcome = Outcome {
		saw_end: false,
		errors: Vec::new(),
	};
	let response = match client.exec_chat_stream(target, ChatRequest::from_user("hi"), None).await {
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
			Ok(ChatStreamEvent::End(_)) => outcome.saw_end = true,
			Ok(_) => {}
			Err(err) => outcome.errors.push(err.to_string()),
		}
	}
	outcome
}

fn assert_single_error(outcome: &Outcome) {
	assert_eq!(outcome.errors.len(), 1, "expected one error: {:?}", outcome.errors);
	assert!(!outcome.saw_end, "a failed stream must not end as a finished reply");
}

#[tokio::test]
async fn test_terminal_event_finish_reason_ends_normally() {
	let outcome = run(&[TEXT, LAST_TEXT]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_finish_reason_without_content_ends_normally() {
	let outcome = run(&[TEXT, FINISH_ONLY]).await;

	assert!(outcome.errors.is_empty(), "unexpected errors: {:?}", outcome.errors);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_stream_cut_before_finish_reason_is_an_error() {
	let outcome = run(&[TEXT]).await;

	assert_single_error(&outcome);
	assert!(
		outcome.errors[0].contains("finishReason"),
		"unexpected error: {:?}",
		outcome.errors
	);
}

#[tokio::test]
async fn test_terminal_event_connection_cut_mid_answer_is_reported_once() {
	// The server announces more bytes than it sends, then closes the connection.
	let body = sse(&[TEXT]);
	let outcome = run_on_port(serve("200 OK", body.len() + 500, body)).await;

	assert_single_error(&outcome);
}

#[tokio::test]
async fn test_terminal_event_http_error_is_reported_once() {
	let body = r#"{"error":{"message":"rate limited"}}"#.to_string();
	let outcome = run_on_port(serve("429 Too Many Requests", body.len(), body)).await;

	assert_single_error(&outcome);
}

#[tokio::test]
async fn test_terminal_event_error_payload_is_reported_once() {
	let outcome = run(&[TEXT, ERROR_PAYLOAD]).await;

	assert_single_error(&outcome);
}

#[tokio::test]
async fn test_terminal_event_unreadable_frame_is_reported_once() {
	let outcome = run(&[TEXT, "{not json", LAST_TEXT]).await;

	assert_single_error(&outcome);
}
