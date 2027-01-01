use super::{DeepSeekAdapter, InferAdapter, MistralAdapter, OllamaAdapter, OllamaCloudAdapter};
use crate::adapter::AdapterDispatcher;
use crate::adapter::{Adapter, AdapterKind, ServiceType};
use crate::chat::{
	ChatMessage, ChatOptions, ChatOptionsSet, ChatRequest, ContentPart, MessageContent, ReasoningEffort,
};
use crate::embed::{EmbedOptionsSet, EmbedRequest};
use crate::resolver::{AuthData, Endpoint};
use crate::{ModelIden, ServiceTarget};
use serde_json::Value;
use value_ext::JsonValueExt;

type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn test_adapter_adapters_pass_through_max_tokens_fallback() -> Result<()> {
	use super::OpenAIAdapter;
	use crate::impl_pass_through_adapter;

	// -- Setup & Fixtures
	struct TokenLimitAdapter;
	impl_pass_through_adapter!(
		name: TokenLimitAdapter,
		kind: AdapterKind::DeepSeek,
		key_env: None,
		endpoint: "https://example.com/v1/",
		delegate: OpenAIAdapter,
		default_max_tokens: 1024,
	);

	struct ThinkingTokenLimitAdapter;
	impl_pass_through_adapter!(
		name: ThinkingTokenLimitAdapter,
		kind: AdapterKind::DeepSeek,
		key_env: None,
		endpoint: "https://example.com/v1/",
		delegate: OpenAIAdapter,
		managed_body_thinking: true,
		default_max_tokens: 2048,
	);

	let target = || ServiceTarget {
		model: ModelIden::new(AdapterKind::DeepSeek, "deepseek-v4-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://example.com/v1/"),
	};
	let thinking = ChatOptions::default().with_reasoning_effort(ReasoningEffort::High);
	let explicit = thinking.clone().with_max_tokens(256);
	let client = ChatOptions::default().with_max_tokens(512);
	let client_options = ChatOptionsSet::default().with_client_options(Some(&client));

	// -- Exec
	let fallback = TokenLimitAdapter::to_web_request_data(
		target(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;
	let override_req = TokenLimitAdapter::to_web_request_data(
		target(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		client_options.clone().with_chat_options(Some(&explicit)),
	)?;
	let client_req = TokenLimitAdapter::to_web_request_data(
		target(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		client_options,
	)?;
	let deepseek_fallback = DeepSeekAdapter::to_web_request_data(
		target(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;
	let no_fallback = MistralAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::Mistral, "mistral-large-4"),
			..target()
		},
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;
	let thinking_fallback = ThinkingTokenLimitAdapter::to_web_request_data(
		target(),
		ServiceType::ChatStream,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default().with_chat_options(Some(&thinking)),
	)?;

	// -- Check
	assert_eq!(fallback.payload.x_get::<u32>("max_tokens")?, 1024);
	assert_eq!(override_req.payload.x_get::<u32>("max_tokens")?, 256);
	assert_eq!(client_req.payload.x_get::<u32>("max_tokens")?, 512);
	assert_eq!(deepseek_fallback.payload.x_get::<u32>("max_tokens")?, 364_000);
	assert!(no_fallback.payload.get("max_tokens").is_none());
	assert!(no_fallback.payload.get("max_completion_tokens").is_none());
	assert!(override_req.payload.get("thinking").is_none());
	assert_eq!(thinking_fallback.payload.x_get::<u32>("max_tokens")?, 2048);
	let thinking = thinking_fallback.payload.x_get::<Value>("thinking")?;
	assert_eq!(thinking.x_get::<String>("type")?, "enabled");

	Ok(())
}

#[test]
fn test_adapter_adapters_pass_through_default_max_tokens_anthropic() -> Result<()> {
	use super::{AnthropicAdapter, MiniMaxAdapter};
	use crate::impl_pass_through_adapter;

	// -- Setup & Fixtures
	struct TokenLimitAdapter;
	impl_pass_through_adapter!(
		name: TokenLimitAdapter,
		kind: AdapterKind::MiniMax,
		key_env: None,
		endpoint: "https://example.com/v1/",
		delegate: AnthropicAdapter,
		unsupported: [embeddings],
		default_max_tokens: 1024,
	);

	let target = || ServiceTarget {
		model: ModelIden::new(AdapterKind::MiniMax, "claude-3-haiku-20240307"),
		auth: AuthData::from_single("test-key"),
		endpoint: Endpoint::from_static("https://example.com/v1/"),
	};
	let client = ChatOptions::default().with_max_tokens(512);
	let per_call = ChatOptions::default().with_max_tokens(2048);
	let extra_body = per_call.clone().with_extra_body(serde_json::json!({"max_tokens": 4096}));

	// -- Exec & Check
	for (client_options, chat_options, expected) in [
		(None, None, 1024),
		(Some(&client), None, 512),
		(Some(&client), Some(&per_call), 2048),
		(Some(&client), Some(&extra_body), 4096),
	] {
		let request = TokenLimitAdapter::to_web_request_data(
			target(),
			ServiceType::ChatStream,
			ChatRequest::from_user("hello"),
			ChatOptionsSet::default()
				.with_client_options(client_options)
				.with_chat_options(chat_options),
		)?;
		assert_eq!(request.payload.x_get::<u32>("max_tokens")?, expected);
		assert!(request.payload.x_get::<bool>("stream")?);
	}

	// -- Exec
	let no_fallback = MiniMaxAdapter::to_web_request_data(
		target(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;
	// -- Check
	assert_eq!(no_fallback.payload.x_get::<u32>("max_tokens")?, 4096);

	Ok(())
}

#[test]
fn test_api_route_dispatch_preserves_model_and_uses_gateway_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let model_names = ["gpt-6.1-sol", "claude-fable-5-1", "vendor/model-id"];

	// -- Exec & Check
	for model_name in model_names {
		let namespaced = format!("api_route::{model_name}");
		let kind = AdapterKind::from_model(&namespaced)?;
		assert_eq!(kind, AdapterKind::ApiRoute);
		assert_eq!(kind.default_key_env_name(), Some("API_ROUTE_API_KEY"));
		let request = AdapterDispatcher::to_web_request_data(
			ServiceTarget {
				model: ModelIden::new(kind, namespaced),
				auth: AuthData::from_single("test-route-key"),
				endpoint: AdapterDispatcher::default_endpoint(kind),
			},
			ServiceType::Chat,
			ChatRequest::from_user("hello"),
			ChatOptionsSet::default(),
		)?;
		assert_eq!(request.url, "https://global.api-route.com/v1/chat/completions");
		assert_eq!(request.payload.x_get::<String>("model")?, model_name);
		assert!(
			request.headers.iter().any(|(name, value)| {
				name.eq_ignore_ascii_case("authorization") && value == "Bearer test-route-key"
			})
		);
	}
	// Unqualified model IDs keep their existing native-provider routing.
	assert_eq!(AdapterKind::from_model("claude-fable-5-1")?, AdapterKind::Anthropic);
	Ok(())
}

#[test]
fn test_heabsy_dispatch_preserves_model_and_uses_heabsy_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("heabsy::qwen38")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "heabsy::qwen38"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Heabsy);
	assert_eq!(kind.default_key_env_name(), Some("HEABSY_API_KEY"));
	assert_eq!(request.url, "https://api.heabsy.com/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "qwen38");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// Heabsy does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::Heabsy,
			..
		})
	));
	Ok(())
}

#[test]
fn test_runcrate_dispatch_preserves_model_and_uses_runcrate_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("runcrate::deepseek-ai/DeepSeek-V4.1-Flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "runcrate::deepseek-ai/DeepSeek-V4.1-Flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;
	let embed =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default())?;

	// -- Check
	assert_eq!(kind, AdapterKind::Runcrate);
	assert_eq!(kind.default_key_env_name(), Some("RUNCRATE_API_KEY"));
	assert_eq!(request.url, "https://api.runcrate.ai/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek-ai/DeepSeek-V4.1-Flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	assert_eq!(embed.url, "https://api.runcrate.ai/v1/embeddings");
	Ok(())
}

#[test]
fn test_cloudgpu_dispatch_preserves_model_and_uses_cloudgpu_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("cloudgpu::deepseek-v4.1-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "cloudgpu::deepseek-v4.1-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::CloudGpu);
	assert_eq!(kind.default_key_env_name(), Some("CLOUDGPU_API_KEY"));
	assert_eq!(request.url, "https://cloudgpu.app/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek-v4.1-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// CloudGPU does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::CloudGpu,
			..
		})
	));
	Ok(())
}

#[test]
fn test_cheapaimodel_dispatch_preserves_model_and_uses_cheapaimodel_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("cheapaimodel::deepseek-v4-1-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "cheapaimodel::deepseek-v4-1-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Cheapaimodel);
	assert_eq!(kind.default_key_env_name(), Some("CHEAPAIMODEL_API_KEY"));
	assert_eq!(request.url, "https://api.cheapaimodel.ai/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek-v4-1-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// cheapaimodel does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::Cheapaimodel,
			..
		})
	));
	Ok(())
}

#[test]
fn test_standardcompute_dispatch_preserves_model_and_uses_standardcompute_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("standardcompute::deepseek/deepseek-v4-pro")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "standardcompute::deepseek/deepseek-v4-pro"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::StandardCompute);
	assert_eq!(kind.default_key_env_name(), Some("STANDARDCOMPUTE_API_KEY"));
	assert_eq!(request.url, "https://api.stdcmpt.com/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek/deepseek-v4-pro");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// Standard Compute does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::StandardCompute,
			..
		})
	));
	Ok(())
}

#[test]
fn test_uberllm_dispatch_preserves_model_and_uses_uberllm_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("uberllm::deepseek/deepseek-v4-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "uberllm::deepseek/deepseek-v4-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::UberLlm);
	assert_eq!(kind.default_key_env_name(), Some("UBERLLM_API_KEY"));
	assert_eq!(request.url, "https://api.uberllm.dev/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek/deepseek-v4-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// UberLLM does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::UberLlm,
			..
		})
	));
	Ok(())
}

#[test]
fn test_llmtr_dispatch_preserves_model_and_uses_llmtr_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("llmtr::qwen/qwen3.8-27b-free")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "llmtr::qwen/qwen3.8-27b-free"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Llmtr);
	assert_eq!(kind.default_key_env_name(), Some("LLMTR_API_KEY"));
	assert_eq!(request.url, "https://llmtr.com/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "qwen/qwen3.8-27b-free");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	Ok(())
}

#[test]
fn test_morse_dispatch_preserves_model_and_uses_morse_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("morse::deepseek/deepseek-v4.1-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "morse::deepseek/deepseek-v4.1-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Morse);
	assert_eq!(kind.default_key_env_name(), Some("MORSE_API_KEY"));
	assert_eq!(request.url, "https://inference.trymorse.ai/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek/deepseek-v4.1-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	Ok(())
}

#[test]
fn test_impact_relay_dispatch_preserves_model_and_uses_impact_relay_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("impact_relay::qwen3.8-27b-free")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "impact_relay::qwen3.8-27b-free"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::ImpactRelay);
	assert_eq!(kind.default_key_env_name(), Some("IMPACT_RELAY_API_KEY"));
	assert_eq!(request.url, "https://api.impact-relay.com/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "qwen3.8-27b-free");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	Ok(())
}

#[test]
fn test_cheaper_inference_dispatch_uses_own_key_and_strips_namespace() -> Result<()> {
	// -- Setup & Fixtures
	let model = "cheaper_inference::gpt-5.4-mini";
	let kind = AdapterKind::from_model(model)?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, model),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Check
	assert_eq!(kind, AdapterKind::CheaperInference);
	assert_eq!(kind.default_key_env_name(), Some("CHEAPER_INFERENCE_API_KEY"));

	// -- Exec & Check
	for service in [ServiceType::Chat, ServiceType::ChatStream] {
		let request = AdapterDispatcher::to_web_request_data(
			target.clone(),
			service,
			ChatRequest::from_user("hello"),
			ChatOptionsSet::default(),
		)?;
		assert_eq!(request.url, "https://api.cheaperinference.com/v1/chat/completions");
		assert_eq!(request.payload.x_get::<String>("model")?, "gpt-5.4-mini");
		assert_eq!(
			request.payload.x_get::<bool>("stream")?,
			matches!(service, ServiceType::ChatStream)
		);
		let has_bearer = request
			.headers
			.iter()
			.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
		assert!(has_bearer);
	}
	Ok(())
}

#[test]
fn test_cheaper_inference_dispatch_embeddings() -> Result<()> {
	// -- Setup & Fixtures
	let model = "cheaper_inference::text-embedding-3-small";
	let kind = AdapterKind::from_model(model)?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, model),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let embed =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default())?;

	// -- Check
	assert_eq!(kind, AdapterKind::CheaperInference);
	assert_eq!(embed.url, "https://api.cheaperinference.com/v1/embeddings");
	assert_eq!(embed.payload.x_get::<String>("model")?, "text-embedding-3-small");
	Ok(())
}

#[test]
fn test_atlara_dispatch_preserves_model_and_uses_atlara_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("atlara::DeepSeek-V4.1-Flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "atlara::DeepSeek-V4.1-Flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Atlara);
	assert_eq!(kind.default_key_env_name(), Some("ATLARA_API_KEY"));
	assert_eq!(request.url, "https://api.atlara.ai/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "DeepSeek-V4.1-Flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	Ok(())
}

#[test]
fn test_iteracompute_dispatch_preserves_model_and_uses_iteracompute_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("iteracompute::deepseek/deepseek-v4.1-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "iteracompute::deepseek/deepseek-v4.1-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::IteraCompute);
	assert_eq!(kind.default_key_env_name(), Some("ITERACOMPUTE_API_KEY"));
	assert_eq!(request.url, "https://api.iteracompute.com/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek/deepseek-v4.1-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// IteraCompute does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::IteraCompute,
			..
		})
	));
	Ok(())
}

#[test]
fn test_kunavo_namespace_preserves_model_ids_and_uses_its_own_key() -> Result<()> {
	// -- Setup & Fixtures
	let cases = [("claude-haiku-4-5", ServiceType::Chat), ("gpt-5-5", ServiceType::ChatStream)];

	// -- Exec & Check
	assert_eq!(AdapterKind::from_model("claude-haiku-4-5")?, AdapterKind::Anthropic);
	assert_eq!(AdapterKind::from_model("gpt-5-5")?, AdapterKind::OpenAIResp);
	let auth = AdapterDispatcher::default_auth(AdapterKind::Kunavo);
	assert!(matches!(auth, AuthData::FromEnv(name) if name == "KUNAVO_API_KEY"));

	// -- Exec & Check
	for (model_name, service) in cases {
		let namespaced = format!("kunavo::{model_name}");
		let kind = AdapterKind::from_model(&namespaced)?;
		assert_eq!(kind, AdapterKind::Kunavo);
		let target = ServiceTarget {
			model: ModelIden::new(kind, namespaced),
			auth: AuthData::from_single("test-key"),
			endpoint: AdapterDispatcher::default_endpoint(kind),
		};
		let request = AdapterDispatcher::to_web_request_data(
			target.clone(),
			service,
			ChatRequest::from_user("hello"),
			ChatOptionsSet::default(),
		)?;
		assert_eq!(request.url, "https://api.kunavo.com/v1/chat/completions");
		assert_eq!(request.payload.x_get::<String>("model")?, model_name);
		assert_eq!(
			request.payload.x_get::<bool>("stream")?,
			matches!(service, ServiceType::ChatStream)
		);
		assert!(
			request
				.headers
				.iter()
				.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key")
		);
		assert!(matches!(
			AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default()),
			Err(crate::Error::AdapterNotSupported {
				adapter_kind: AdapterKind::Kunavo,
				..
			})
		));
	}
	Ok(())
}

#[test]
fn test_hopscotch_dispatch_preserves_model_and_uses_hopscotch_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("hopscotch::z-ai/glm-5.3")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "hopscotch::z-ai/glm-5.3"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Hopscotch);
	assert_eq!(kind.default_key_env_name(), Some("HOPSCOTCH_API_KEY"));
	assert_eq!(request.url, "https://api.hopscotchlabs.ai/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "z-ai/glm-5.3");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	Ok(())
}

#[test]
fn test_hopscotch_dispatch_embeddings() -> Result<()> {
	// -- Setup & Fixtures
	let model = "hopscotch::cohere/embed-english-v3.0";
	let kind = AdapterKind::from_model(model)?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, model),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let embed =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default())?;

	// -- Check
	assert_eq!(kind, AdapterKind::Hopscotch);
	assert_eq!(embed.url, "https://api.hopscotchlabs.ai/v1/embeddings");
	assert_eq!(embed.payload.x_get::<String>("model")?, "cohere/embed-english-v3.0");
	Ok(())
}

#[test]
fn test_aigrow_dispatch_preserves_model_and_uses_aigrow_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("aigrow::claude-sonnet-5.5")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "aigrow::claude-sonnet-5.5"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Aigrow);
	assert_eq!(kind.default_key_env_name(), Some("AIGROW_API_KEY"));
	assert_eq!(request.url, "https://aigrow.gg/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "claude-sonnet-5.5");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// AIGROW does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::Aigrow,
			..
		})
	));
	Ok(())
}

#[test]
fn test_scrokroad_dispatch_preserves_model_and_uses_scrokroad_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("scrokroad::deepseek-v4.1-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "scrokroad::deepseek-v4.1-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Scrokroad);
	assert_eq!(kind.default_key_env_name(), Some("SCROKROAD_API_KEY"));
	assert_eq!(request.url, "https://api.scrokroad.com/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek-v4.1-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// Scrokroad does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::Scrokroad,
			..
		})
	));
	Ok(())
}

#[test]
fn test_atmorouter_dispatch_preserves_model_and_uses_atmorouter_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("atmorouter::zai/glm-5.4")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "atmorouter::zai/glm-5.4"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::AtmoRouter);
	assert_eq!(kind.default_key_env_name(), Some("ATMOROUTER_API_KEY"));
	assert_eq!(request.url, "https://atmorouter.dev/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "zai/glm-5.4");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// AtmoRouter does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::AtmoRouter,
			..
		})
	));
	Ok(())
}

#[test]
fn test_flatkey_dispatch_preserves_model_and_uses_flatkey_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("flatkey::deepseek-v4-1-flash-1214")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "flatkey::deepseek-v4-1-flash-1214"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Flatkey);
	assert_eq!(kind.default_key_env_name(), Some("FLATKEY_API_KEY"));
	assert_eq!(request.url, "https://router.flatkey.ai/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek-v4-1-flash-1214");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// Flatkey does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::Flatkey,
			..
		})
	));
	Ok(())
}

#[test]
fn test_bf16_dispatch_preserves_model_and_uses_bf16_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("bf16::deepseek/deepseek-v4.1-flash-uncensored")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "bf16::deepseek/deepseek-v4.1-flash-uncensored"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target.clone(),
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::Bf16);
	assert_eq!(kind.as_str(), "Bf16");
	assert_eq!(kind.as_lower_str(), "bf16");
	assert_eq!(kind.default_key_env_name(), Some("BF16_API_KEY"));
	assert!(matches!(
		AdapterDispatcher::default_auth(kind),
		AuthData::FromEnv(ref env_name) if env_name == "BF16_API_KEY"
	));
	assert_eq!(request.url, "https://api.bf16.ai/v1/chat/completions");
	assert_eq!(
		request.payload.x_get::<String>("model")?,
		"deepseek/deepseek-v4.1-flash-uncensored"
	);
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);

	// -- Exec & Check
	// BF16.ai does not expose an embeddings endpoint.
	let embed_res =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
	assert!(matches!(
		embed_res,
		Err(crate::Error::AdapterNotSupported {
			adapter_kind: AdapterKind::Bf16,
			..
		})
	));
	Ok(())
}

#[test]
fn test_aiapi_network_dispatch_preserves_model_and_uses_aiapi_network_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	let kind = AdapterKind::from_model("aiapi_network::deepseek-v4.1-flash")?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, "aiapi_network::deepseek-v4.1-flash"),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let request = AdapterDispatcher::to_web_request_data(
		target,
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(kind, AdapterKind::AiapiNetwork);
	assert_eq!(kind.default_key_env_name(), Some("AI_API_KEY"));
	assert_eq!(request.url, "https://api.aiapi.network/v1/chat/completions");
	assert_eq!(request.payload.x_get::<String>("model")?, "deepseek-v4.1-flash");
	let has_bearer = request
		.headers
		.iter()
		.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
	assert!(has_bearer);
	Ok(())
}

#[test]
fn test_aiapi_network_dispatch_embeddings() -> Result<()> {
	// -- Setup & Fixtures
	let model = "aiapi_network::text-embedding-3-large";
	let kind = AdapterKind::from_model(model)?;
	let target = ServiceTarget {
		model: ModelIden::new(kind, model),
		auth: AuthData::from_single("test-key"),
		endpoint: AdapterDispatcher::default_endpoint(kind),
	};

	// -- Exec
	let embed =
		AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default())?;

	// -- Check
	assert_eq!(kind, AdapterKind::AiapiNetwork);
	assert_eq!(embed.url, "https://api.aiapi.network/v1/embeddings");
	assert_eq!(embed.payload.x_get::<String>("model")?, "text-embedding-3-large");
	Ok(())
}

// region:    --- Infer

#[test]
fn test_infer_dispatch_preserves_model_and_uses_infer_endpoint() -> Result<()> {
	// -- Setup & Fixtures
	// Every route suffix reaches the endpoint unchanged and is not read as a reasoning effort.
	let model_names = [
		"infer/gpt-6.2-sol:low-cost",
		"infer/gpt-6.2-sol:balanced",
		"infer/gpt-6.2-sol:stable",
		"infer/gpt-6.2-sol:official",
	];

	// -- Exec & Check
	for model_name in model_names {
		let namespaced = format!("infer::{model_name}");
		let kind = AdapterKind::from_model(&namespaced)?;
		assert_eq!(kind, AdapterKind::Infer);
		assert_eq!(kind.default_key_env_name(), Some("INFER_API_KEY"));
		let target = ServiceTarget {
			model: ModelIden::new(kind, namespaced),
			auth: AuthData::from_single("test-key"),
			endpoint: AdapterDispatcher::default_endpoint(kind),
		};
		let request = AdapterDispatcher::to_web_request_data(
			target.clone(),
			ServiceType::Chat,
			ChatRequest::from_user("hello"),
			ChatOptionsSet::default(),
		)?;
		assert_eq!(request.url, "https://infer.flow7.org/v1/chat/completions");
		assert_eq!(request.payload.x_get::<String>("model")?, model_name);
		assert!(request.payload.get("reasoning_effort").is_none());
		let has_bearer = request
			.headers
			.iter()
			.any(|(name, value)| name.eq_ignore_ascii_case("authorization") && value == "Bearer test-key");
		assert!(has_bearer);
		// Infer does not expose an embeddings endpoint.
		let embed_res =
			AdapterDispatcher::to_embed_request_data(target, EmbedRequest::new("hello"), EmbedOptionsSet::default());
		assert!(matches!(
			embed_res,
			Err(crate::Error::AdapterNotSupported {
				adapter_kind: AdapterKind::Infer,
				..
			})
		));
	}
	Ok(())
}

#[test]
fn test_infer_auth_comes_only_from_its_own_key() -> Result<()> {
	// -- Setup & Fixtures
	let unset_key = "GENAI_TEST_INFER_KEY_NEVER_SET";

	// -- Exec & Check
	// -- The default auth reads INFER_API_KEY and nothing else.
	let auth = AdapterDispatcher::default_auth(AdapterKind::Infer);
	assert!(matches!(&auth, AuthData::FromEnv(env_name) if env_name == "INFER_API_KEY"));

	// -- Exec
	// -- An unset key variable fails with the missing-key error before any request is built.
	let request = AdapterDispatcher::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::Infer, "infer::infer/gpt-6.2-sol:low-cost"),
			auth: AuthData::from_env(unset_key),
			endpoint: AdapterDispatcher::default_endpoint(AdapterKind::Infer),
		},
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		ChatOptionsSet::default(),
	);

	// -- Check
	assert!(matches!(
		request,
		Err(crate::Error::Resolver {
			resolver_error: crate::resolver::Error::ApiKeyEnvNotFound { ref env_name },
			..
		}) if env_name == unset_key
	));
	Ok(())
}

#[test]
fn test_infer_model_names_keep_chat_models_only() -> Result<()> {
	// -- Setup & Fixtures
	let body = serde_json::json!({
		"object": "list",
		"data": [
			{"id": "infer/gpt-6.2-sol:low-cost", "object": "model", "relay": {"kind": "exact"}},
			{"id": "infer/MiniMax-H3:stable", "object": "model", "relay": {"kind": "video_generation"}},
			{"id": "infer/claude-opus-5-5:official", "object": "model", "relay": {"kind": "exact"}},
			{"id": "infer/grok-4.7:low-cost", "object": "model"}
		]
	});

	// -- Exec
	let names = InferAdapter::chat_model_names(body)?;

	// -- Check
	assert_eq!(
		names,
		vec![
			"infer/gpt-6.2-sol:low-cost",
			"infer/claude-opus-5-5:official",
			"infer/grok-4.7:low-cost",
		]
	);

	Ok(())
}

// endregion: --- Infer

// region:    --- DeepSeek

#[test]
fn test_deepseek_managed_body_thinking_enables_non_zero_effort() -> Result<()> {
	// -- Setup & Fixtures
	let reasoning_effort = Some(ReasoningEffort::Max);

	// -- Exec
	let payload = support_deepseek_payload(reasoning_effort)?;

	// -- Check
	let thinking = payload.x_get::<Value>("thinking")?;
	assert_eq!(thinking.x_get::<String>("type")?, "enabled");
	assert_eq!(payload.x_get::<String>("reasoning_effort")?, "max");

	Ok(())
}

#[test]
fn test_deepseek_managed_body_thinking_disables_zero_effort() -> Result<()> {
	// -- Setup & Fixtures
	let reasoning_effort = Some(ReasoningEffort::Zero);

	// -- Exec
	let payload = support_deepseek_payload(reasoning_effort)?;

	// -- Check
	let thinking = payload.x_get::<Value>("thinking")?;
	assert_eq!(thinking.x_get::<String>("type")?, "disabled");
	assert!(payload.get("reasoning_effort").is_none());

	Ok(())
}

#[test]
fn test_deepseek_managed_body_thinking_omits_fields_without_effort() -> Result<()> {
	// -- Setup & Fixtures
	let reasoning_effort = None;

	// -- Exec
	let payload = support_deepseek_payload(reasoning_effort)?;

	// -- Check
	assert!(payload.get("thinking").is_none());
	assert!(payload.get("reasoning_effort").is_none());

	Ok(())
}

// endregion: --- DeepSeek

// region:    --- Ollama

#[test]
fn test_ollama_think_omitted_without_effort() -> Result<()> {
	// -- Setup & Fixtures
	let reasoning_effort = None;

	// -- Exec
	let payload = support_ollama_payload(reasoning_effort)?;

	// -- Check
	assert!(payload.get("think").is_none());

	Ok(())
}

#[test]
fn test_ollama_think_disabled_for_zero_effort() -> Result<()> {
	// -- Setup & Fixtures
	let reasoning_effort = Some(ReasoningEffort::Zero);

	// -- Exec
	let payload = support_ollama_payload(reasoning_effort)?;

	// -- Check
	assert!(!payload.x_get::<bool>("think")?);

	Ok(())
}

#[test]
fn test_ollama_think_maps_efforts_to_string_levels() -> Result<()> {
	// -- Setup & Fixtures
	// Note: Ollama has no "minimal" level, so Minimal maps to "low",
	//       and XHigh/Max both map to "max" (Ollama's highest level).
	let cases = [
		(ReasoningEffort::Minimal, "low"),
		(ReasoningEffort::Low, "low"),
		(ReasoningEffort::Medium, "medium"),
		(ReasoningEffort::High, "high"),
		(ReasoningEffort::XHigh, "max"),
		(ReasoningEffort::Max, "max"),
	];

	// -- Exec & Check
	for (effort, expected) in cases {
		// -- Exec
		let payload = support_ollama_payload(Some(effort.clone()))?;

		// -- Check
		assert_eq!(
			payload.x_get::<String>("think")?,
			expected,
			"unexpected think level for {effort:?}"
		);
	}

	Ok(())
}

#[test]
fn test_ollama_think_enabled_for_budget_effort() -> Result<()> {
	// Note: Ollama has no token-budget knob, so Budget enables thinking at the model's default level.
	// -- Setup & Fixtures
	let reasoning_effort = Some(ReasoningEffort::Budget(1024));

	// -- Exec
	let payload = support_ollama_payload(reasoning_effort)?;

	// -- Check
	assert!(payload.x_get::<bool>("think")?);

	Ok(())
}

#[test]
fn test_ollama_cloud_think_maps_reasoning_effort() -> Result<()> {
	// -- Setup & Fixtures
	let chat_options = ChatOptions::default().with_reasoning_effort(ReasoningEffort::High);
	let options_set = ChatOptionsSet::default().with_chat_options(Some(&chat_options));

	// -- Exec
	let request = OllamaCloudAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::OllamaCloud, "gpt-oss:120b"),
			auth: AuthData::from_single("test-key"),
			endpoint: Endpoint::from_static("https://ollama.com/"),
		},
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
	)?;

	// -- Check
	assert_eq!(request.payload.x_get::<String>("think")?, "high");

	Ok(())
}

// endregion: --- Ollama

// region:    --- Mistral

// Mistral 422s on any field it does not know, `reasoning_content` and `seed`
// included. Reasoning goes back as the leading `thinking` chunk it arrived as,
// and the seed is `random_seed`.
#[test]
fn test_mistral_replays_reasoning_as_thinking_chunk_and_renames_seed() -> Result<()> {
	// -- Setup & Fixtures
	let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::ReasoningContent("17 x 23 = 391".to_string()),
		ContentPart::Text("No, 391 = 17 x 23.".to_string()),
	]));
	let chat_req = ChatRequest::from_user("Is 391 prime?")
		.append_message(assistant)
		.append_message(ChatMessage::user("And 397?"));
	let chat_options = ChatOptions::default().with_seed(7);

	// -- Exec
	let request = MistralAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::Mistral, "mistral-large-4"),
			auth: AuthData::from_single("test-key"),
			endpoint: AdapterDispatcher::default_endpoint(AdapterKind::Mistral),
		},
		ServiceType::Chat,
		chat_req,
		ChatOptionsSet::default().with_chat_options(Some(&chat_options)),
	)?;

	// -- Check
	assert_eq!(request.url, "https://api.mistral.ai/v1/chat/completions");
	let payload = request.payload;
	assert_eq!(payload.x_get::<u32>("random_seed")?, 7);
	assert!(payload.get("seed").is_none());

	let messages = payload.x_get::<Vec<Value>>("messages")?;
	let assistant = messages.get(1).ok_or("Should have an assistant message")?;
	assert!(assistant.get("reasoning_content").is_none());
	let content = assistant.x_get::<Vec<Value>>("content")?;
	let thinking_chunk = content.first().ok_or("Should have a thinking chunk")?;
	assert_eq!(thinking_chunk.x_get::<String>("type")?, "thinking");
	let thinking = thinking_chunk.x_get::<Vec<Value>>("thinking")?;
	let thought = thinking.first().ok_or("Should have a thought")?;
	assert_eq!(thought.x_get::<String>("text")?, "17 x 23 = 391");
	assert_eq!(
		content.get(1).ok_or("Should have a text chunk")?,
		&serde_json::json!({"type": "text", "text": "No, 391 = 17 x 23."})
	);

	Ok(())
}

// Other OpenAI-compatible providers keep the sibling `reasoning_content` field.
#[test]
fn test_deepseek_still_echoes_reasoning_content() -> Result<()> {
	// -- Setup & Fixtures
	let assistant = ChatMessage::assistant(MessageContent::from_parts(vec![
		ContentPart::ReasoningContent("thought".to_string()),
		ContentPart::Text("answer".to_string()),
	]));

	// -- Exec
	let request = DeepSeekAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::DeepSeek, "deepseek-v4-flash"),
			auth: AuthData::from_single("test-key"),
			endpoint: Endpoint::from_static("https://api.deepseek.com/v1/"),
		},
		ServiceType::Chat,
		ChatRequest::from_user("q").append_message(assistant),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	let messages = request.payload.x_get::<Vec<Value>>("messages")?;
	let assistant = messages.get(1).ok_or("Should have an assistant message")?;
	assert_eq!(assistant.x_get::<String>("reasoning_content")?, "thought");
	assert_eq!(assistant.x_get::<String>("content")?, "answer");
	Ok(())
}

// endregion: --- Mistral

// region:    --- Support

fn support_deepseek_payload(reasoning_effort: Option<ReasoningEffort>) -> Result<Value> {
	let chat_options = reasoning_effort.map(|effort| ChatOptions::default().with_reasoning_effort(effort));
	let options_set = ChatOptionsSet::default().with_chat_options(chat_options.as_ref());
	let request = DeepSeekAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::DeepSeek, "deepseek-v4-flash"),
			auth: AuthData::from_single("test-key"),
			endpoint: Endpoint::from_static("https://api.deepseek.com/v1/"),
		},
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
	)?;

	Ok(request.payload)
}

fn support_ollama_payload(reasoning_effort: Option<ReasoningEffort>) -> Result<Value> {
	let chat_options = reasoning_effort.map(|effort| ChatOptions::default().with_reasoning_effort(effort));
	let options_set = ChatOptionsSet::default().with_chat_options(chat_options.as_ref());
	let request = OllamaAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::Ollama, "qwen3"),
			auth: AuthData::from_single("test-key"),
			endpoint: Endpoint::from_static("http://localhost:11434/"),
		},
		ServiceType::Chat,
		ChatRequest::from_user("hello"),
		options_set,
	)?;

	Ok(request.payload)
}

// endregion: --- Support

#[test]
fn test_openai_compatible_request_ignores_commentary() -> Result<()> {
	// -- Setup & Fixtures
	let assistant = ChatMessage::assistant(vec![
		ContentPart::Commentary("Checking.".to_string()),
		ContentPart::from_text("Done."),
	]);

	// -- Exec
	let request = DeepSeekAdapter::to_web_request_data(
		ServiceTarget {
			model: ModelIden::new(AdapterKind::DeepSeek, "deepseek-v4-flash"),
			auth: AuthData::from_single("test-key"),
			endpoint: Endpoint::from_static("https://api.deepseek.com/v1/"),
		},
		ServiceType::Chat,
		ChatRequest::from_user("hello").append_message(assistant),
		ChatOptionsSet::default(),
	)?;

	// -- Check
	assert_eq!(request.payload["messages"][1]["content"], "Done.");
	assert!(request.payload["messages"][1].get("phase").is_none());
	Ok(())
}
