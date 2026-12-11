mod support;

use crate::support::{Check, TestResult, common_tests};
use genai::adapter::AdapterKind;
use genai::chat::ReasoningEffort;
use genai::resolver::AuthData;
use serial_test::serial;

const MODEL: &str = "claude-haiku-5-5";
const MODEL_THINKING: &str = "claude-haiku-5-5";
const MODEL_NS: &str = "anthropic::claude-sonnet-5-5";

// region:    --- Chat

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_simple_ok() -> TestResult<()> {
	common_tests::common_test_chat_simple_ok(MODEL, None).await
}

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_reasoning_ok() -> TestResult<()> {
	// NOTE: Does not test REASONING_USAGE as Anthropic does not report it
	common_tests::common_test_chat_reasoning_ok(MODEL_THINKING, ReasoningEffort::XHigh, Some(Check::REASONING_CONTENT))
		.await
}

/// Haiku 5.5 thinks by default; `Zero` sends `thinking.type: disabled`.
#[tokio::test]
#[serial(anthropic)]
async fn test_chat_reasoning_zero_disabled_ok() -> TestResult<()> {
	common_tests::common_test_chat_reasoning_ok(MODEL_THINKING, ReasoningEffort::Zero, None).await
}

/// Sonnet 5.5 rejects `disabled`; `Zero` sends `thinking.type: between_tools`.
#[tokio::test]
#[serial(anthropic)]
async fn test_chat_reasoning_zero_between_tools_ok() -> TestResult<()> {
	common_tests::common_test_chat_reasoning_ok(MODEL_NS, ReasoningEffort::Zero, None).await
}

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_namespaced_ok() -> TestResult<()> {
	common_tests::common_test_chat_simple_ok(MODEL_NS, None).await
}

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_multi_system_ok() -> TestResult<()> {
	common_tests::common_test_chat_multi_system_ok(MODEL).await
}

// jc-2026-10-07: Mostly deprecated (with new 5.x models)
// #[tokio::test]
// #[serial(anthropic)]
// async fn test_chat_temperature_ok() -> TestResult<()> {
// 	common_tests::common_test_chat_temperature_ok(MODEL).await
// }

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_stop_sequences_ok() -> TestResult<()> {
	common_tests::common_test_chat_stop_sequences_ok(MODEL).await
}

/// TODO: Fix/Workaround - This test for "claude-3-7-sonnet-latest" (works for other models)
/// NOTE: This doe snot work anymore
// #[tokio::test]
// #[serial(anthropic)]
// async fn test_chat_json_mode_ok() -> TestResult<()> {
// 	common_tests::common_test_chat_json_mode_ok(MODEL_THINKING, Some(Check::USAGE)).await
// }

// endregion: --- Chat

// region:    --- Chat Explicit Cache

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_cache_explicit_user_ok() -> TestResult<()> {
	common_tests::common_test_chat_cache_explicit_user_ok(MODEL).await
}

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_cache_explicit_system_ok() -> TestResult<()> {
	common_tests::common_test_chat_cache_explicit_system_ok(MODEL).await
}

/// Test for 1-hour TTL cache (only supported on Claude 4.5 models)
#[tokio::test]
#[serial(anthropic)]
async fn test_chat_cache_explicit_1h_ttl_ok() -> TestResult<()> {
	common_tests::common_test_chat_cache_explicit_1h_ttl_ok(MODEL_THINKING).await
}

/// Streaming test for 1-hour TTL cache (only supported on Claude 4.5 models)
#[tokio::test]
#[serial(anthropic)]
async fn test_chat_stream_cache_explicit_1h_ttl_ok() -> TestResult<()> {
	common_tests::common_test_chat_stream_cache_explicit_1h_ttl_ok(MODEL_THINKING).await
}

// endregion: --- Chat Explicit Cache

// region:    --- Chat Stream Tests

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_stream_simple_ok() -> TestResult<()> {
	common_tests::common_test_chat_stream_simple_ok(MODEL, None).await
}

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_stream_capture_content_ok() -> TestResult<()> {
	common_tests::common_test_chat_stream_capture_content_ok(MODEL).await
}

#[tokio::test]
async fn test_chat_stream_frame_sink_ok() -> TestResult<()> {
	common_tests::common_test_chat_stream_frame_sink_ok(MODEL).await
}

#[tokio::test]
#[serial(anthropic)]
async fn test_chat_stream_capture_all_ok() -> TestResult<()> {
	// Anthropic does not seem to support reasoning for testing
	common_tests::common_test_chat_stream_capture_all_ok(MODEL, None).await
}
// endregion: --- Chat Stream Tests

// region:    --- Binary Tests

// NOTE: For now disable these tests as they failed. Needs to be resolved.

// Anthropic does not support image URL
// #[tokio::test]
// async fn test_chat_image_url_ok() -> TestResult<()> {
// 	common_tests::common_test_chat_image_url_ok(MODEL).await
// }

#[tokio::test]
async fn test_chat_binary_image_b64_ok() -> TestResult<()> {
	common_tests::common_test_chat_image_b64_ok(MODEL).await
}

#[tokio::test]
async fn test_chat_binary_pdf_b64_ok() -> TestResult<()> {
	common_tests::common_test_chat_pdf_b64_ok(MODEL).await
}

#[tokio::test]
async fn test_chat_binary_image_file_ok() -> TestResult<()> {
	common_tests::common_test_chat_image_file_ok(MODEL).await
}

#[tokio::test]
async fn test_chat_binary_multi_b64_ok() -> TestResult<()> {
	common_tests::common_test_chat_multi_binary_b64_ok(MODEL).await
}

// endregion: --- Binary Tests

// region:    --- Tool Tests

#[tokio::test]
#[serial(anthropic)]
async fn test_tool_simple_ok() -> TestResult<()> {
	common_tests::common_test_tool_simple_ok(MODEL).await
}

#[tokio::test]
// #[serial(anthropic)]
async fn test_tool_full_flow_ok() -> TestResult<()> {
	common_tests::common_test_tool_full_flow_ok(MODEL).await
}

// endregion: --- Tool Tests

// region:    --- Resolver Tests

#[tokio::test]
#[serial(anthropic)]
async fn test_resolver_auth_ok() -> TestResult<()> {
	common_tests::common_test_resolver_auth_ok(MODEL, AuthData::from_env("ANTHROPIC_API_KEY")).await
}

// endregion: --- Resolver Tests

// region:    --- List

#[tokio::test]
async fn test_list_models() -> TestResult<()> {
	common_tests::common_test_list_models(AdapterKind::Anthropic, "claude-opus-4-6").await
}

// endregion: --- List
