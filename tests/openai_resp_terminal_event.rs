//! A streaming Responses answer must end with a terminal event. A stream cut before one,
//! or a terminal frame that cannot be read, ends with an error instead of passing as a
//! complete reply. A `[DONE]` marker, sent by some compatible endpoints, still ends cleanly.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};

use futures::StreamExt;
use genai::adapter::AdapterKind;
use genai::chat::{ChatOptions, ChatRequest, ChatStreamEvent};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget};

fn serve(body: String) -> u16 {
	let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
	let port = listener.local_addr().expect("addr").port();
	std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().expect("accept");
		let mut buf = [0_u8; 8192];
		let _ = stream.read(&mut buf);
		let header = format!(
			"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
			body.len()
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

const CREATED: &str = r#"{"type":"response.created","response":{"id":"resp1","status":"in_progress"}}"#;
const TEXT_DELTA: &str = r#"{"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"Hel"}"#;
const COMPLETED: &str = r#"{"type":"response.completed","response":{"id":"resp1","status":"completed","model":"gpt-5","output":[],"usage":{"input_tokens":1,"output_tokens":1}}}"#;

/// What the caller sees: whether the stream ended with an `End` event, and the error if it failed.
struct Outcome {
	saw_end: bool,
	error: Option<String>,
}

async fn run(frames: &[&str]) -> Outcome {
	let port = serve(sse(frames));
	let client = Client::builder().build().expect("client");
	let target = ServiceTarget {
		endpoint: Endpoint::from_owned(format!("http://127.0.0.1:{port}/v1/")),
		auth: AuthData::Key("test".to_string()),
		model: ModelIden::new(AdapterKind::OpenAIResp, "gpt-5"),
	};
	let options = ChatOptions::default().with_stream_accumulation(true);
	let response = client
		.exec_chat_stream(target, ChatRequest::from_user("hi"), Some(&options))
		.await
		.expect("stream");

	let mut stream = response.stream;
	let mut outcome = Outcome {
		saw_end: false,
		error: None,
	};
	while let Some(event) = stream.next().await {
		match event {
			Ok(ChatStreamEvent::End(_)) => outcome.saw_end = true,
			Ok(_) => {}
			Err(err) => {
				outcome.error = Some(err.to_string());
				break;
			}
		}
	}
	outcome
}

#[tokio::test]
async fn test_terminal_event_completed_ends_normally() {
	let outcome = run(&[CREATED, TEXT_DELTA, COMPLETED]).await;

	assert!(outcome.error.is_none(), "unexpected error: {:?}", outcome.error);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_stream_cut_before_terminal_event_is_an_error() {
	let outcome = run(&[CREATED, TEXT_DELTA]).await;

	let error = outcome.error.expect("a cut stream must fail");
	assert!(error.contains("terminal event"), "unexpected error: {error}");
	assert!(!outcome.saw_end, "a cut stream must not end as a finished reply");
}

#[tokio::test]
async fn test_terminal_event_done_marker_ends_normally() {
	let outcome = run(&[CREATED, TEXT_DELTA, "[DONE]"]).await;

	assert!(outcome.error.is_none(), "unexpected error: {:?}", outcome.error);
	assert!(outcome.saw_end);
}

#[tokio::test]
async fn test_terminal_event_unreadable_completed_frame_is_an_error() {
	// `response.completed` without its `response` object.
	let outcome = run(&[CREATED, TEXT_DELTA, r#"{"type":"response.completed"}"#]).await;

	let error = outcome.error.expect("an unreadable terminal frame must fail");
	assert!(error.contains("response"), "unexpected error: {error}");
	assert!(
		!error.contains("terminal event"),
		"must name the unreadable frame, not a cut stream: {error}"
	);
	assert!(!outcome.saw_end);
}
