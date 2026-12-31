use crate::ModelIden;
use crate::ServiceTarget;
use crate::adapter::adapters::ollama::OllamaAdapter;
use crate::adapter::adapters::ollama_cloud::OllamaCloudAdapter;
use crate::adapter::{Adapter, AdapterKind, ServiceType};
use crate::chat::{ChatOptions, ChatOptionsSet, ChatRequest};
use crate::resolver::AuthData;
use serde_json::{Value, json};

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn test_ollama_extra_body_deep_merges_into_options() -> Result<()> {
	// -- Setup & Fixtures
	// Without `num_ctx`, the server chooses the context size itself, e.g. 4096.
	let options = ChatOptions::default()
		.with_max_tokens(1024)
		.with_extra_body(json!({"options": {"num_ctx": 32768}, "truncate": false, "keep_alive": "30m"}));

	for payload in [
		support_payload::<OllamaAdapter>(AdapterKind::Ollama, &options)?,
		support_payload::<OllamaCloudAdapter>(AdapterKind::OllamaCloud, &options)?,
	] {
		// -- Check
		assert_eq!(payload["options"], json!({"num_predict": 1024, "num_ctx": 32768}));
		assert_eq!(payload["truncate"], false);
		assert_eq!(payload["keep_alive"], "30m");
	}

	Ok(())
}

// region:    --- Support

fn support_payload<A: Adapter>(kind: AdapterKind, options: &ChatOptions) -> Result<Value> {
	let target = ServiceTarget {
		model: ModelIden::new(kind, "some-model"),
		auth: AuthData::from_single("test-key"),
		endpoint: A::default_endpoint(kind),
	};
	let options_set = ChatOptionsSet::default().with_chat_options(Some(options));
	let request = A::to_web_request_data(
		target,
		ServiceType::ChatStream,
		ChatRequest::from_user("Hello"),
		options_set,
	)?;

	Ok(request.payload)
}

// endregion: --- Support
