use super::macros::adapter_kind_str_maps;
use crate::adapter::Adapter as _;
use crate::adapter::adapters;
use crate::adapter::adapters::baidu::BAIDU_CODING_ANTHROPIC_NAMESPACE;
use crate::adapter::adapters::baidu::BAIDU_CODING_OPENAI_NAMESPACE;
use crate::adapter::adapters::openai::OpenAIModel;
use crate::adapter::adapters::zai;
use crate::{ModelName, Result};
use derive_more::Display;
use serde::{Deserialize, Serialize};

/// AdapterKind is an enum that represents the different types of adapters that can be used to interact with the API.
///
#[derive(Debug, Clone, Copy, Display, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AdapterKind {
	/// For OpenAI Chat Completions and also can be used for OpenAI compatible APIs
	/// NOTE: This adapter share some behavior that other adapters can use while still providing some variant
	OpenAI,

	/// For OpenAI Responses API
	OpenAIResp,

	/// Gemini adapter supports gemini native protocol. e.g., support thinking budget.
	Gemini,

	/// Gemini Interactions API.
	///
	/// Reachable via the `gemini_ix::` namespace (or `gemini_interactions::`), and the default adapter for `gemini-4` models.
	GeminiIx,

	/// Anthopric native protocol as well
	Anthropic,

	/// For fireworks.ai, mostly OpenAI.
	Fireworks,

	/// Together AI (Mostly uses OpenAI-compatible protocol)
	Together,

	/// Reuse some of the OpenAI adapter behavior, customize some (e.g., normalize thinking budget)
	Groq,

	/// For AIHubMix (Mostly use OpenAI)
	Aihubmix,

	/// For kimi
	Kimi,

	/// For Mimo (Mostly use OpenAI)
	Mimo,

	/// For Moonshot AI (Mostly use OpenAI)
	Moonshot,

	/// For Nebius (Mostly use OpenAI)
	Nebius,

	/// For xAI (Mostly use OpenAI)
	Xai,

	/// For DeepSeek (Mostly use OpenAI)
	DeepSeek,

	/// For Mistral AI (Mostly use OpenAI)
	Mistral,

	/// For ZAI (Mostly use OpenAI)
	Zai,

	/// For big model (only accessible via namespace bigmodel::)
	BigModel,

	/// For aliyun (Mostly use OpenAI)
	Aliyun,

	/// For QwenCloud, aliyun international
	QwenCloud,

	/// For baidu (Mostly use OpenAI)
	Baidu,

	/// Cohere today use it's own native protocol but might move to OpenAI Adapter
	Cohere,

	/// OpenAI shared behavior + some custom. (currently, localhost only, can be customize with ServerTargetResolver).
	Ollama,

	/// For Ollama Cloud (ollama.com) - uses native Ollama protocol with Bearer auth
	OllamaCloud,

	/// Omlx adapter - OpenAI-compatible with reasoning model chat_template_kwargs injection
	Omlx,

	/// Google Vertex AI (Model Garden). Supports Gemini and Claude models via publishers/google and publishers/anthropic.
	/// Uses namespace routing: `vertex::gemini-3.8-flash`, `vertex::claude-sonnet-4-6`
	Vertex,

	/// GitHub Models inference API (multi-publisher gateway for OpenAI, Anthropic, and Google models).
	/// Uses namespace routing: `github_copilot::openai/gpt-4.1-mini`, `github_copilot::anthropic/claude-sonnet-4-6`, `github_copilot::google/gemini-2.5-pro`
	GithubCopilot,

	/// OpenCode Go proxy (OpenAI-compatible adapter for the OpenCode ecosystem).
	/// Namespace: `opencode_go::model-name` — route any model via the OpenCode Go gateway.
	OpenCodeGo,

	/// AWS Bedrock Converse API, authenticated with a simple Bearer token from
	/// `BEDROCK_API_KEY`. Always available — no extra Cargo feature or dependencies required.
	/// Namespace: `bedrock_api::anthropic.claude-sonnet-4-5-20250929-v1:0`.
	BedrockApi,

	/// AWS Bedrock Converse API, authenticated via SigV4 + the AWS credential chain
	/// (env, profile, SSO, IMDS, AssumeRole). `AuthData` carries an AWS profile name
	/// (`Key`/`FromEnv`/`MultiKeys`); `None` follows `AWS_PROFILE`, else `default`.
	/// Namespace: `bedrock_sigv4::anthropic.claude-sonnet-4-5-20250929-v1:0`.
	/// Requires the `bedrock-sigv4` Cargo feature.
	#[cfg(feature = "bedrock-sigv4")]
	BedrockSigv4,

	/// OpenRouter — OpenAI-compatible gateway for many providers (OpenAI, Anthropic, Google, etc.).
	/// Namespace: `open_router::openai/gpt-4.1`, `open_router::anthropic/claude-sonnet-4-5`.
	/// Uses `OPEN_ROUTER_API_KEY`.
	OpenRouter,

	/// Atlas Cloud: OpenAI-compatible gateway for many hosted models.
	/// Namespace: `atlascloud::qwen/qwen3.5-flash`.
	/// Uses `ATLASCLOUD_API_KEY`.
	AtlasCloud,

	/// Requesty: OpenAI-compatible gateway for many providers (OpenAI, Anthropic, Google, etc.).
	/// Namespace: `requesty::openai/gpt-4o-mini`, `requesty::anthropic/claude-sonnet-4-5`.
	/// Uses `REQUESTY_API_KEY`.
	Requesty,

	/// API Route: OpenAI-compatible gateway, selected via the `api_route::` namespace.
	/// Examples: `api_route::gpt-6.1-sol`, `api_route::claude-fable-5-1`.
	/// Uses `API_ROUTE_API_KEY`.
	ApiRoute,

	/// Heabsy: OpenAI-compatible inference API for open models, selected via the `heabsy::` namespace.
	/// Example: `heabsy::qwen38`. Website: <https://heabsy.com/platform>.
	/// Uses `HEABSY_API_KEY`. Embeddings are not supported.
	Heabsy,

	/// Runcrate: OpenAI-compatible inference API for open models, selected via the `runcrate::` namespace.
	/// Example: `runcrate::deepseek-ai/DeepSeek-V4.1-Flash`. Website: <https://www.runcrate.ai>.
	/// Uses `RUNCRATE_API_KEY`.
	Runcrate,

	/// CloudGPU: OpenAI-compatible inference API for open models, selected via the `cloudgpu::` namespace.
	/// Example: `cloudgpu::deepseek-v4.1-flash`. Website: <https://cloudgpu.app>.
	/// Uses `CLOUDGPU_API_KEY`. Embeddings are not supported.
	CloudGpu,

	/// cheapaimodel: OpenAI-compatible gateway for open-weight models, selected via the `cheapaimodel::` namespace.
	/// Example: `cheapaimodel::deepseek-v4-1-flash`. Website: <https://cheapaimodel.ai>.
	/// Uses `CHEAPAIMODEL_API_KEY`. Embeddings are not supported.
	Cheapaimodel,

	/// Standard Compute: OpenAI-compatible routing gateway, selected via the `standardcompute::` namespace.
	/// Example: `standardcompute::StandardCompute` (routed) or a pinned id such as `standardcompute::deepseek/deepseek-v4-pro`.
	/// Website: <https://standardcompute.com>. Uses `STANDARDCOMPUTE_API_KEY`. Embeddings are not supported.
	StandardCompute,

	/// UberLLM: OpenAI-compatible gateway for models from many labs, selected via the `uberllm::` namespace.
	/// Example: `uberllm::deepseek/deepseek-v4-flash`. Website: <https://uberllm.dev>.
	/// Uses `UBERLLM_API_KEY`. Embeddings are not supported.
	UberLlm,

	/// LLMTR: OpenAI-compatible gateway for models from many labs, selected via the `llmtr::` namespace.
	/// Example: `llmtr::qwen/qwen3.8-27b-free`. Website: <https://llmtr.com>.
	/// Uses `LLMTR_API_KEY`.
	Llmtr,

	/// Morse: private OpenAI-compatible inference for open-weight models (DeepSeek, GLM, Qwen, Kimi and others),
	/// selected via the `morse::` namespace. Example: `morse::deepseek/deepseek-v4.1-flash`. Website: <https://trymorse.ai/inference>.
	/// Uses `MORSE_API_KEY`. Embeddings are not supported.
	Morse,

	/// Impact Relay: OpenAI-compatible gateway for models from many labs, selected via the `impact_relay::` namespace.
	/// Example: `impact_relay::qwen3.8-27b-free`. Website: <https://impact-relay.com>.
	/// Uses `IMPACT_RELAY_API_KEY`.
	ImpactRelay,
	/// Atlara: local-first, OpenAI-compatible AI API, selected via the `atlara::` namespace.
	/// Example: `atlara::DeepSeek-V4.1-Flash`. Website: <https://atlara.ai>.
	/// Uses `ATLARA_API_KEY`.
	Atlara,
	/// Cheaper Inference via the OpenAI-compatible Chat Completions and Embeddings APIs.
	/// Use `cheaper_inference::gpt-5.4-mini` and `CHEAPER_INFERENCE_API_KEY`.
	CheaperInference,

	/// IteraCompute: OpenAI-compatible multi-model gateway, selected via the `iteracompute::` namespace.
	/// Example: `iteracompute::deepseek/deepseek-v4.1-flash`. Website: <https://iteracompute.com>.
	/// Uses `ITERACOMPUTE_API_KEY`. Embeddings are not supported.
	IteraCompute,

	/// Infer: OpenAI-compatible API for GPT, Claude, Gemini and Grok models, selected via the `infer::` namespace.
	/// The suffix on each model id picks the route: `:low-cost`, `:balanced`, `:stable` or `:official`.
	/// Example: `infer::infer/gpt-6.2-sol:low-cost`. Website: <https://infer.flow7.org>.
	/// Uses `INFER_API_KEY`. Embeddings are not supported.
	Infer,

	/// Kunavo via OpenAI-compatible Chat Completions, e.g. `kunavo::claude-haiku-4-5`.
	/// Uses [`KUNAVO_API_KEY`](https://kunavo.com/docs/authentication). This adapter supports chat only.
	Kunavo,
	/// Hopscotch: OpenAI-compatible LLM router, selected via the `hopscotch::` namespace.
	/// Example: `hopscotch::z-ai/glm-5.3`. Website: <https://hopscotchlabs.ai>.
	/// Uses `HOPSCOTCH_API_KEY`. Embeddings use an embedding model ID, e.g. `hopscotch::cohere/embed-english-v3.0`.
	Hopscotch,
	/// AIGROW: OpenAI-compatible prepaid API for Claude, GPT, Gemini and Grok models,
	/// selected via the `aigrow::` namespace, e.g. `aigrow::claude-sonnet-5.5`.
	/// Website: <https://aigrow.gg/ai-api>. Uses `AIGROW_API_KEY`. Embeddings are not supported.
	Aigrow,
	/// Scrokroad: OpenAI-compatible API for open-weight models, selected via the `scrokroad::` namespace.
	/// Example: `scrokroad::deepseek-v4.1-flash`. Docs: <https://scrokroad.com/docs>.
	/// Uses `SCROKROAD_API_KEY`. Embeddings are not supported.
	Scrokroad,
	/// AtmoRouter: prepaid OpenAI-compatible gateway, selected via the `atmorouter::` namespace.
	/// Example: `atmorouter::zai/glm-5.4`. Website: <https://atmorouter.dev>.
	/// Uses `ATMOROUTER_API_KEY`. Embeddings are not supported.
	AtmoRouter,
	/// Flatkey: text models of an AI infrastructure platform, through its OpenAI-compatible API,
	/// selected via the `flatkey::` namespace, e.g. `flatkey::deepseek-v4-1-flash-1214`.
	/// Website: <https://flatkey.ai>. Uses `FLATKEY_API_KEY`. Embeddings are not supported.
	Flatkey,
	/// BF16.ai: OpenAI-compatible inference API for open-weight models, selected via the `bf16::` namespace.
	/// Example: `bf16::deepseek/deepseek-v4.1-flash-uncensored`. Website: <https://bf16.ai>.
	/// Uses `BF16_API_KEY`. Embeddings are not supported.
	Bf16,
	/// AI API (aiapi.network): prepaid OpenAI-compatible API, selected via the `aiapi_network::` namespace.
	/// Example: `aiapi_network::deepseek-v4.1-flash`. Docs: <https://docs.aiapi.network>.
	/// Uses `AI_API_KEY`. Embeddings use an embedding model ID, e.g. `aiapi_network::text-embedding-3-large`.
	AiapiNetwork,

	/// For MiniMax (Anthropic-compatible protocol)
	MiniMax,

	/// Those are the Custom Adapter triggered by the `genai_` prefix namespaced
	/// e.g. `genai_1::gemma-4-26b-a4b-it-4bit` this will resolve endpoint, ... from env
	/// `GENAI_1_ENDPOINT`: required, e.g. `https://127.0.0.1:8000/v1`
	/// `GENAI_1_API_KEY`: optional, e.g. `welcome`
	/// For now, default to the "OpenAI" protocol, but will be able to set later.
	#[display("genai_{_0}")]
	Custom(u8),
}

// region:    --- str & default_key_env_name impl (via macro)

// The single source of truth for the string maps: one row per variant.
adapter_kind_str_maps! {
	OpenAI             => "OpenAI",             "openai",              adapters::all_adapters::OpenAIAdapter;
	OpenAIResp         => "OpenAIResp",         "openai_resp",         adapters::all_adapters::OpenAIRespAdapter;
	Gemini             => "Gemini",             "gemini",              adapters::all_adapters::GeminiAdapter;
	GeminiIx           => "GeminiIx",           "gemini_ix",           adapters::all_adapters::GeminiIxAdapter;
	Anthropic          => "Anthropic",          "anthropic",           adapters::all_adapters::AnthropicAdapter;
	Fireworks          => "Fireworks",          "fireworks",           adapters::all_adapters::FireworksAdapter;
	Together           => "Together",           "together",            adapters::all_adapters::TogetherAdapter;
	Groq               => "Groq",               "groq",                adapters::all_adapters::GroqAdapter;
	Aihubmix           => "Aihubmix",           "aihubmix",            adapters::all_adapters::AihubmixAdapter;
	Kimi               => "Kimi",               "kimi",                adapters::all_adapters::KimiAdapter;
	Mimo               => "Mimo",               "mimo",                adapters::all_adapters::MimoAdapter;
	Moonshot           => "Moonshot",           "moonshot",            adapters::all_adapters::MoonshotAdapter;
	Nebius             => "Nebius",             "nebius",              adapters::all_adapters::NebiusAdapter;
	Xai                => "Xai",                "xai",                 adapters::all_adapters::XaiAdapter;
	DeepSeek           => "DeepSeek",           "deepseek",            adapters::all_adapters::DeepSeekAdapter;
	Mistral            => "Mistral",            "mistral",             adapters::all_adapters::MistralAdapter;
	Zai                => "Zai",                "zai",                 adapters::all_adapters::ZaiAdapter;
	BigModel           => "BigModel",           "bigmodel",            adapters::all_adapters::BigModelAdapter;
	Aliyun             => "Aliyun",             "aliyun",              adapters::all_adapters::AliyunAdapter;
	QwenCloud          => "QwenCloud",          "qwen_cloud",          adapters::all_adapters::QwenCloudAdapter;
	Baidu              => "Baidu",              "baidu",               adapters::all_adapters::BaiduAdapter;
	Cohere             => "Cohere",             "cohere",              adapters::all_adapters::CohereAdapter;
	Ollama             => "Ollama",             "ollama",              adapters::all_adapters::OllamaAdapter;
	OllamaCloud        => "OllamaCloud",        "ollama_cloud",        adapters::all_adapters::OllamaCloudAdapter;
	Omlx               => "Omlx",               "omlx",                adapters::all_adapters::OmlxAdapter;
	Vertex             => "Vertex",             "vertex",              adapters::all_adapters::VertexAdapter;
	GithubCopilot      => "GithubCopilot",      "github_copilot",      adapters::all_adapters::GithubCopilotAdapter;
	OpenCodeGo         => "OpenCodeGo",         "opencode_go",         adapters::all_adapters::OpenCodeGoAdapter;
	BedrockApi         => "BedrockApi",         "bedrock_api",         adapters::all_adapters::BedrockApiAdapter;
	OpenRouter         => "OpenRouter",         "open_router",         adapters::all_adapters::OpenRouterAdapter;
	AtlasCloud         => "AtlasCloud",         "atlascloud",          adapters::all_adapters::AtlasCloudAdapter;
	Requesty           => "Requesty",           "requesty",            adapters::all_adapters::RequestyAdapter;
	ApiRoute           => "ApiRoute",           "api_route",           adapters::all_adapters::ApiRouteAdapter;
	Heabsy             => "Heabsy",             "heabsy",              adapters::all_adapters::HeabsyAdapter;
	Runcrate           => "Runcrate",           "runcrate",            adapters::all_adapters::RuncrateAdapter;
	CloudGpu           => "CloudGpu",           "cloudgpu",            adapters::all_adapters::CloudGpuAdapter;
	Cheapaimodel       => "Cheapaimodel",       "cheapaimodel",        adapters::all_adapters::CheapaimodelAdapter;
	StandardCompute    => "StandardCompute",    "standardcompute",     adapters::all_adapters::StandardComputeAdapter;
	UberLlm            => "UberLlm",            "uberllm",             adapters::all_adapters::UberLlmAdapter;
	Llmtr              => "Llmtr",              "llmtr",               adapters::all_adapters::LlmtrAdapter;
	Morse              => "Morse",              "morse",               adapters::all_adapters::MorseAdapter;
	ImpactRelay        => "ImpactRelay",        "impact_relay",        adapters::all_adapters::ImpactRelayAdapter;
	Atlara             => "Atlara",             "atlara",              adapters::all_adapters::AtlaraAdapter;
	CheaperInference   => "CheaperInference",   "cheaper_inference",   adapters::all_adapters::CheaperInferenceAdapter;
	IteraCompute       => "IteraCompute",       "iteracompute",        adapters::all_adapters::IteraComputeAdapter;
	Infer              => "Infer",              "infer",               adapters::all_adapters::InferAdapter;
	Kunavo             => "Kunavo",             "kunavo",              adapters::all_adapters::KunavoAdapter;
	Hopscotch          => "Hopscotch",          "hopscotch",           adapters::all_adapters::HopscotchAdapter;
	Aigrow             => "AIGROW",             "aigrow",              adapters::all_adapters::AigrowAdapter;
	Scrokroad          => "Scrokroad",          "scrokroad",           adapters::all_adapters::ScrokroadAdapter;
	AtmoRouter         => "AtmoRouter",         "atmorouter",          adapters::all_adapters::AtmoRouterAdapter;
	Flatkey            => "Flatkey",            "flatkey",             adapters::all_adapters::FlatkeyAdapter;
	Bf16               => "Bf16",               "bf16",                adapters::all_adapters::Bf16Adapter;
	AiapiNetwork       => "AiapiNetwork",       "aiapi_network",       adapters::all_adapters::AiapiNetworkAdapter;
	MiniMax            => "MiniMax",            "minimax",             adapters::all_adapters::MiniMaxAdapter;
}

// endregion: --- str & default_key_env_name impl (via macro)

/// From Model implementations
impl AdapterKind {
	/// This is a default static mapping from model names to AdapterKind.
	///
	/// When more control is needed, the `ServiceTypeResolver` can be used
	/// to map a model name to any adapter and endpoint.
	///
	///  - OpenAI     - starts_with "gpt", "o3", "o1", "chatgpt"
	///  - Gemini     - starts_with "gemini"
	///  - Anthropic  - starts_with "claude"
	///  - Fireworks  - contains "fireworks" (might add leading or trailing '/' later)
	///  - Groq       - model in Groq models
	///  - DeepSeek   - model in DeepSeek models (deepseek.com)
	///  - Zhipu      - starts_with "glm"
	///  - Cohere     - starts_with "command"
	///  - Ollama     - For anything else
	///  - GeminiIx   - starts_with "gemini-4"
	///
	/// Other Some adapters have to have model name namespaced to be used,
	/// - e.g., for together.ai `together::meta-llama/Llama-3-8b-chat-hf`
	/// - e.g., for nebius with `nebius::Qwen/Qwen3-235B-A22B`
	/// - e.g., for ZAI coding plan with `zai_coding::glm-4.6`
	/// - e.g., for vertex with `vertex::gemini-3.8-flash` or `vertex::claude-sonnet-4-6`
	///
	/// And all adapters can be force namspaced as well.
	///
	/// Note: At this point, this will never fail as the fallback is the Ollama adapter.
	///       This might change in the future, hence the Result return type.
	///
	/// IMPORTANT: Since v0.6.0, Groq and Deepseek models needs to be namespaced e.g., `groq::_model_name_`
	//             (because now, list_names are dynamic, so, automatic mapping can only be done base on clear model "prefixes")
	pub fn from_model(model: &str) -> Result<Self> {
		// -- First check if namespaced
		if let Some(adapter) = Self::from_model_namespace(model) {
			return Ok(adapter);
		};

		// -- Otherwise, Resolve from modelname
		if model.starts_with("o3")
			|| model.starts_with("o4")
			|| model.starts_with("o1")
			|| model.starts_with("chatgpt")
			|| model.starts_with("codex")
			|| (model.starts_with("gpt") && !model.starts_with("gpt-oss"))
			|| model.starts_with("text-embedding")
		// migh be a little generic on this one
		{
			let openai_model = OpenAIModel::from(model);
			if openai_model.is_resp_model() {
				Ok(Self::OpenAIResp)
			} else {
				Ok(Self::OpenAI)
			}
		} else if model.starts_with("gemini-4") {
			Ok(Self::GeminiIx)
		} else if model.starts_with("gemini") {
			Ok(Self::Gemini)
		} else if model.starts_with("claude") {
			Ok(Self::Anthropic)
		} else if model.contains("fireworks") {
			Ok(Self::Fireworks)
		} else if model.starts_with("kimi-") {
			Ok(Self::Kimi)
		} else if model.starts_with("mimo-") {
			Ok(Self::Mimo)
		} else if model.starts_with("command") || model.starts_with("embed-") {
			Ok(Self::Cohere)
		} else if model.starts_with("grok") {
			Ok(Self::Xai)
		} else if model.starts_with("glm") {
			Ok(Self::Zai)
		} else if model.starts_with("deepseek-") {
			Ok(Self::DeepSeek)
		} else if model.starts_with("moonshot-") {
			Ok(Self::Moonshot)
		} else if model.starts_with("MiniMax-") || model.starts_with("minimax-") {
			Ok(Self::MiniMax)
		} else if model.starts_with("omlx-") {
			Ok(Self::Omlx)
		}
		// For now, fallback to Ollama
		else {
			Ok(Self::Ollama)
		}
	}
}

/// Inner api to return an adatper type from an eventual namespaced model (e.g., `zai::glm-5.2`)
impl AdapterKind {
	pub(crate) fn from_model_namespace(model: &str) -> Option<Self> {
		let (namespace, _) = ModelName::split_as_namespace_and_name(model);
		let namespace = namespace?;

		// -- First, check if simple adapter lower string match
		if let Some(adapter) = Self::from_lower_str(namespace) {
			Some(adapter)
		}
		// -- Second, custom namespaces
		else if namespace == zai::ZAI_CODING_NAMESPACE {
			Some(Self::Zai)
		} else if namespace == BAIDU_CODING_OPENAI_NAMESPACE || namespace == BAIDU_CODING_ANTHROPIC_NAMESPACE {
			Some(Self::Baidu)
		}
		// -- Otherwise, no adapter from namespace, because no matching namespace
		else {
			None
		}
	}
}

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>; // For tests.

	use super::*;

	#[test]
	fn test_adapter_kind_all_round_trips_lower_str() -> Result<()> {
		// -- Exec & Check
		for kind in AdapterKind::all() {
			let lower = kind.as_lower_str();
			assert_eq!(AdapterKind::from_lower_str(lower), Some(*kind), "for '{lower}'");
		}

		Ok(())
	}

	#[test]
	fn test_adapter_kind_all_has_no_duplicates() -> Result<()> {
		// -- Setup & Fixtures
		let all = AdapterKind::all();

		// -- Exec
		let unique: std::collections::HashSet<_> = all.iter().collect();

		// -- Check
		assert_eq!(unique.len(), all.len());

		Ok(())
	}

	#[test]
	fn test_adapter_kind_all_excludes_custom() -> Result<()> {
		// -- Check
		assert!(!AdapterKind::all().iter().any(|kind| matches!(kind, AdapterKind::Custom(_))));

		Ok(())
	}

	#[test]
	fn test_adapter_kind_from_model_openai_routing() -> Result<()> {
		// -- Exec & Check
		// Models routing to OpenAIResp
		assert_eq!(AdapterKind::from_model("gpt-6-astra")?, AdapterKind::OpenAIResp);
		assert_eq!(AdapterKind::from_model("gpt-5")?, AdapterKind::OpenAIResp);
		assert_eq!(AdapterKind::from_model("gpt-5-mini")?, AdapterKind::OpenAIResp);
		assert_eq!(AdapterKind::from_model("gpt-4o-codex")?, AdapterKind::OpenAIResp);
		assert_eq!(AdapterKind::from_model("gpt-4o-pro")?, AdapterKind::OpenAIResp);

		// Models routing to OpenAI
		assert_eq!(AdapterKind::from_model("gpt-4o-mini")?, AdapterKind::OpenAI);
		assert_eq!(AdapterKind::from_model("gpt-4-0613")?, AdapterKind::OpenAI);
		assert_eq!(AdapterKind::from_model("chatgpt-4o-latest")?, AdapterKind::OpenAI);
		assert_eq!(AdapterKind::from_model("codex-cushman-001")?, AdapterKind::OpenAI);
		assert_eq!(AdapterKind::from_model("o3-mini")?, AdapterKind::OpenAI);
		assert_eq!(AdapterKind::from_model("o1-preview")?, AdapterKind::OpenAI);
		assert_eq!(AdapterKind::from_model("text-embedding-3-small")?, AdapterKind::OpenAI);

		// Fallback to Ollama
		assert_eq!(AdapterKind::from_model("gpt-oss-120b")?, AdapterKind::Ollama);

		// Explicit namespaces
		assert_eq!(
			AdapterKind::from_model("openai_resp::gpt-4o-mini")?,
			AdapterKind::OpenAIResp
		);
		assert_eq!(AdapterKind::from_model("openai::gpt-6-astra")?, AdapterKind::OpenAI);
		assert_eq!(
			AdapterKind::from_model("anthropic::claude-sonnet-4-5")?,
			AdapterKind::Anthropic
		);

		Ok(())
	}

	#[test]
	fn test_adapter_kind_from_model_gemini_4_routes_to_gemini_ix() -> Result<()> {
		// -- Exec & Check
		assert_eq!(AdapterKind::from_model("gemini-4-argon")?, AdapterKind::GeminiIx);
		assert_eq!(AdapterKind::from_model("gemini-4-argon")?, AdapterKind::GeminiIx);
		assert_eq!(AdapterKind::from_model("gemini-4-carbon")?, AdapterKind::GeminiIx);
		assert_eq!(
			AdapterKind::from_model("gemini-4-argon-2026-01-01")?,
			AdapterKind::GeminiIx
		);
		assert_eq!(AdapterKind::from_model("gemini-4-flash")?, AdapterKind::GeminiIx);
		assert_eq!(AdapterKind::from_model("gemini-4")?, AdapterKind::GeminiIx);

		// Older generations still route to the native Gemini adapter
		assert_eq!(AdapterKind::from_model("gemini-3-flash-preview")?, AdapterKind::Gemini);
		assert_eq!(AdapterKind::from_model("gemini-2.5-pro")?, AdapterKind::Gemini);

		// Explicit namespaces still win over the model prefix mapping
		assert_eq!(AdapterKind::from_model("gemini::gemini-4-flash")?, AdapterKind::Gemini);
		assert_eq!(
			AdapterKind::from_model("gemini_ix::gemini-4-flash")?,
			AdapterKind::GeminiIx
		);

		Ok(())
	}
}
