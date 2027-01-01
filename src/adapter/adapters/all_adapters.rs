//! Central module for all adapter types.
//!
//! This module re-exports all adapter structs, whether custom (full protocol
//! implementations) or pass-through (macro-generated delegating adapters). It
//! serves as the single entry point for the rest of the crate.

use crate::adapter::AdapterKind;
use crate::impl_pass_through_adapter;

// region:    --- Custom adapters (full protocol or specific implementations)

// -- Protocol Adapters
pub use super::anthropic::AnthropicAdapter;
pub use super::cohere::CohereAdapter;
pub use super::gemini::GeminiAdapter;
pub use super::gemini_ix::GeminiIxAdapter;
pub use super::ollama::OllamaAdapter;
pub use super::openai::OpenAIAdapter;
pub use super::openai_resp::OpenAIRespAdapter;

// -- Cloud Infra providers
pub use super::bedrock::BedrockApiAdapter;
#[cfg(feature = "bedrock-sigv4")]
pub use super::bedrock::BedrockSigv4Adapter;
pub use super::vertex::VertexAdapter;

// -- Has custom max token
pub use super::fireworks::FireworksAdapter;

// -- Ollama prototocl
pub use super::ollama_cloud::OllamaCloudAdapter;

// -- Has 2 protocol providers
pub use super::baidu::BaiduAdapter;

// -- Has unit tests
pub use super::github_copilot::GithubCopilotAdapter;
pub use super::opencode_go::OpenCodeGoAdapter;

// -- Has namespace based endpoint routing
pub use super::zai::ZaiAdapter;

// -- Omlx (OpenAI protocol with reasoning template extension)
pub use super::omlx::OmlxAdapter;

// -- Infer (OpenAI protocol, chat models only in the model list)
pub use super::infer::InferAdapter;

// -- Custom (the genai_n:: special adapter)
pub use super::custom::CustomAdapter;

// endregion: --- Custom adapters

// region:    --- Pass-through adapters (with macros)

// -- Aihubmix
pub struct AihubmixAdapter;
impl_pass_through_adapter!(
	name: AihubmixAdapter,
	kind: AdapterKind::Aihubmix,
	key_env: Some("AIHUBMIX_API_KEY"),
	endpoint: "https://aihubmix.com/v1/",
	delegate: OpenAIAdapter,
);

// -- Aliyun
pub struct AliyunAdapter;
impl_pass_through_adapter!(
	name: AliyunAdapter,
	kind: AdapterKind::Aliyun,
	key_env: Some("ALIYUN_API_KEY"),
	endpoint: "https://dashscope.aliyuncs.com/compatible-mode/v1/",
	delegate: OpenAIAdapter,
);

// -- Aliyun/International
pub struct QwenCloudAdapter;
impl_pass_through_adapter!(
	name: QwenCloudAdapter,
	kind: AdapterKind::QwenCloud,
	key_env: Some("QWEN_CLOUD_API_KEY"),
	endpoint: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/",
	delegate: OpenAIAdapter,
);

// -- BigModel
/// BigModel adapter.
///
/// API Documentation: <https://bigmodel.cn/dev/api>
/// Model Names:       <https://bigmodel.cn/dev/howuse/model>
/// Pricing:           <https://bigmodel.cn/pricing>
pub struct BigModelAdapter;
impl_pass_through_adapter!(
	name: BigModelAdapter,
	kind: AdapterKind::BigModel,
	key_env: Some("BIGMODEL_API_KEY"),
	endpoint: "https://open.bigmodel.cn/api/paas/v4/",
	delegate: OpenAIAdapter,
);

// -- Atlas Cloud
pub struct AtlasCloudAdapter;
impl_pass_through_adapter!(
	name: AtlasCloudAdapter,
	kind: AdapterKind::AtlasCloud,
	key_env: Some("ATLASCLOUD_API_KEY"),
	endpoint: "https://api.atlascloud.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- DeepSeek
pub struct DeepSeekAdapter;
impl_pass_through_adapter!(
	name: DeepSeekAdapter,
	kind: AdapterKind::DeepSeek,
	key_env: Some("DEEPSEEK_API_KEY"),
	endpoint: "https://api.deepseek.com/v1/",
	delegate: OpenAIAdapter,
	managed_body_thinking: true,
	default_max_tokens: 364000,
);

pub struct MistralAdapter;
impl_pass_through_adapter!(
	name: MistralAdapter,
	kind: AdapterKind::Mistral,
	key_env: Some("MISTRAL_API_KEY"),
	endpoint: "https://api.mistral.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- Groq
pub struct GroqAdapter;
impl_pass_through_adapter!(
	name: GroqAdapter,
	kind: AdapterKind::Groq,
	key_env: Some("GROQ_API_KEY"),
	endpoint: "https://api.groq.com/openai/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Kimi (Moonshot.ai)
// API Doc: https://platform.kimi.ai/docs/api/overview
// TODO: need to support thinking with extra_body
pub struct KimiAdapter;
impl_pass_through_adapter!(
	name: KimiAdapter,
	kind: AdapterKind::Kimi,
	key_env: Some("KIMI_API_KEY"),
	endpoint: "https://api.moonshot.ai/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Moonshot (Moonshot.cn)
pub struct MoonshotAdapter;
impl_pass_through_adapter!(
	name: MoonshotAdapter,
	kind: AdapterKind::Moonshot,
	key_env: Some("MOONSHOT_API_KEY"),
	endpoint: "https://api.moonshot.cn/v1/",
	delegate: OpenAIAdapter,
);

// -- MiniMax (AnthropicAdapter)
pub struct MiniMaxAdapter;
impl_pass_through_adapter!(
	name: MiniMaxAdapter,
	kind: AdapterKind::MiniMax,
	key_env: Some("MINIMAX_API_KEY"),
	endpoint: "https://api.minimax.io/anthropic/v1/",
	delegate: AnthropicAdapter,
	unsupported: [embeddings],
);

// -- Mimo
pub struct MimoAdapter;
impl_pass_through_adapter!(
	name: MimoAdapter,
	kind: AdapterKind::Mimo,
	key_env: Some("MIMO_API_KEY"),
	endpoint: "https://api.mimo.com/openai/v1/",
	delegate: OpenAIAdapter,
);

// -- Nebius
pub struct NebiusAdapter;
impl_pass_through_adapter!(
	name: NebiusAdapter,
	kind: AdapterKind::Nebius,
	key_env: Some("NEBIUS_API_KEY"),
	endpoint: "https://api.studio.nebius.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- OpenRouter
pub struct OpenRouterAdapter;
impl_pass_through_adapter!(
	name: OpenRouterAdapter,
	kind: AdapterKind::OpenRouter,
	key_env: Some("OPEN_ROUTER_API_KEY"),
	endpoint: "https://openrouter.ai/api/v1/",
	delegate: OpenAIAdapter,
);

// -- Requesty
pub struct RequestyAdapter;
impl_pass_through_adapter!(
	name: RequestyAdapter,
	kind: AdapterKind::Requesty,
	key_env: Some("REQUESTY_API_KEY"),
	endpoint: "https://router.requesty.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- API Route
pub struct ApiRouteAdapter;
impl_pass_through_adapter!(
	name: ApiRouteAdapter,
	kind: AdapterKind::ApiRoute,
	key_env: Some("API_ROUTE_API_KEY"),
	endpoint: "https://global.api-route.com/v1/",
	delegate: OpenAIAdapter,
);

// -- Heabsy
pub struct HeabsyAdapter;
impl_pass_through_adapter!(
	name: HeabsyAdapter,
	kind: AdapterKind::Heabsy,
	key_env: Some("HEABSY_API_KEY"),
	endpoint: "https://api.heabsy.com/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Runcrate
pub struct RuncrateAdapter;
impl_pass_through_adapter!(
	name: RuncrateAdapter,
	kind: AdapterKind::Runcrate,
	key_env: Some("RUNCRATE_API_KEY"),
	endpoint: "https://api.runcrate.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- CloudGPU
pub struct CloudGpuAdapter;
impl_pass_through_adapter!(
	name: CloudGpuAdapter,
	kind: AdapterKind::CloudGpu,
	key_env: Some("CLOUDGPU_API_KEY"),
	endpoint: "https://cloudgpu.app/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- cheapaimodel
pub struct CheapaimodelAdapter;
impl_pass_through_adapter!(
	name: CheapaimodelAdapter,
	kind: AdapterKind::Cheapaimodel,
	key_env: Some("CHEAPAIMODEL_API_KEY"),
	endpoint: "https://api.cheapaimodel.ai/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Standard Compute
pub struct StandardComputeAdapter;
impl_pass_through_adapter!(
	name: StandardComputeAdapter,
	kind: AdapterKind::StandardCompute,
	key_env: Some("STANDARDCOMPUTE_API_KEY"),
	endpoint: "https://api.stdcmpt.com/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- UberLLM
pub struct UberLlmAdapter;
impl_pass_through_adapter!(
	name: UberLlmAdapter,
	kind: AdapterKind::UberLlm,
	key_env: Some("UBERLLM_API_KEY"),
	endpoint: "https://api.uberllm.dev/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- LLMTR
pub struct LlmtrAdapter;
impl_pass_through_adapter!(
	name: LlmtrAdapter,
	kind: AdapterKind::Llmtr,
	key_env: Some("LLMTR_API_KEY"),
	endpoint: "https://llmtr.com/v1/",
	delegate: OpenAIAdapter,
);

// -- Morse
pub struct MorseAdapter;
impl_pass_through_adapter!(
	name: MorseAdapter,
	kind: AdapterKind::Morse,
	key_env: Some("MORSE_API_KEY"),
	endpoint: "https://inference.trymorse.ai/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Impact Relay
pub struct ImpactRelayAdapter;
impl_pass_through_adapter!(
	name: ImpactRelayAdapter,
	kind: AdapterKind::ImpactRelay,
	key_env: Some("IMPACT_RELAY_API_KEY"),
	endpoint: "https://api.impact-relay.com/v1/",
	delegate: OpenAIAdapter,
);

// -- Cheaper Inference
pub struct CheaperInferenceAdapter;
impl_pass_through_adapter!(
	name: CheaperInferenceAdapter,
	kind: AdapterKind::CheaperInference,
	key_env: Some("CHEAPER_INFERENCE_API_KEY"),
	endpoint: "https://api.cheaperinference.com/v1/",
	delegate: OpenAIAdapter,
);

// -- Atlara
pub struct AtlaraAdapter;
impl_pass_through_adapter!(
	name: AtlaraAdapter,
	kind: AdapterKind::Atlara,
	key_env: Some("ATLARA_API_KEY"),
	endpoint: "https://api.atlara.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- IteraCompute
pub struct IteraComputeAdapter;
impl_pass_through_adapter!(
	name: IteraComputeAdapter,
	kind: AdapterKind::IteraCompute,
	key_env: Some("ITERACOMPUTE_API_KEY"),
	endpoint: "https://api.iteracompute.com/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Kunavo
pub struct KunavoAdapter;
impl_pass_through_adapter!(
	name: KunavoAdapter,
	kind: AdapterKind::Kunavo,
	key_env: Some("KUNAVO_API_KEY"),
	endpoint: "https://api.kunavo.com/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Hopscotch
pub struct HopscotchAdapter;
impl_pass_through_adapter!(
	name: HopscotchAdapter,
	kind: AdapterKind::Hopscotch,
	key_env: Some("HOPSCOTCH_API_KEY"),
	endpoint: "https://api.hopscotchlabs.ai/v1/",
	delegate: OpenAIAdapter,
);

// -- AIGROW
pub struct AigrowAdapter;
impl_pass_through_adapter!(
	name: AigrowAdapter,
	kind: AdapterKind::Aigrow,
	key_env: Some("AIGROW_API_KEY"),
	endpoint: "https://aigrow.gg/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Scrokroad
pub struct ScrokroadAdapter;
impl_pass_through_adapter!(
	name: ScrokroadAdapter,
	kind: AdapterKind::Scrokroad,
	key_env: Some("SCROKROAD_API_KEY"),
	endpoint: "https://api.scrokroad.com/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- AtmoRouter
pub struct AtmoRouterAdapter;
impl_pass_through_adapter!(
	name: AtmoRouterAdapter,
	kind: AdapterKind::AtmoRouter,
	key_env: Some("ATMOROUTER_API_KEY"),
	endpoint: "https://atmorouter.dev/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- Flatkey
pub struct FlatkeyAdapter;
impl_pass_through_adapter!(
	name: FlatkeyAdapter,
	kind: AdapterKind::Flatkey,
	key_env: Some("FLATKEY_API_KEY"),
	endpoint: "https://router.flatkey.ai/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- BF16.ai
pub struct Bf16Adapter;
impl_pass_through_adapter!(
	name: Bf16Adapter,
	kind: AdapterKind::Bf16,
	key_env: Some("BF16_API_KEY"),
	endpoint: "https://api.bf16.ai/v1/",
	delegate: OpenAIAdapter,
	unsupported: [embeddings],
);

// -- AiapiNetwork
pub struct AiapiNetworkAdapter;
impl_pass_through_adapter!(
	name: AiapiNetworkAdapter,
	kind: AdapterKind::AiapiNetwork,
	key_env: Some("AI_API_KEY"),
	endpoint: "https://api.aiapi.network/v1/",
	delegate: OpenAIAdapter,
);

// -- TogetherAdapter
pub struct TogetherAdapter;
impl_pass_through_adapter!(
	name: TogetherAdapter,
	kind: AdapterKind::Together,
	key_env: Some("TOGETHER_API_KEY"),
	endpoint: "https://api.together.xyz/v1/",
	delegate: OpenAIAdapter,
);

// -- XaiAdapter
pub struct XaiAdapter;
impl_pass_through_adapter!(
	name: XaiAdapter,
	kind: AdapterKind::Xai,
	key_env: Some("XAI_API_KEY"),
	endpoint: "https://api.x.ai/v1/",
	delegate: OpenAIAdapter,
);

// endregion: --- Pass-through adapters (with macros)

// region:    --- Tests

#[cfg(test)]
#[path = "all_adapters_tests.rs"]
mod tests;

// endregion: --- Tests
