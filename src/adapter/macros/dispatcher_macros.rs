//! Macros for adapter dispatching.

use pastey::paste;

// Dispatch adapter method call based on `AdapterKind`, avoiding repeated `match` arms.
//
// Usage:
// ```ignore
// dispatch_adapter!(kind, A::some_method(args))
// ```
//
// Inside the provided expression, a type alias `A` is bound to the appropriate
// concrete adapter struct (e.g., `OpenAIAdapter`), allowing static dispatch.
//
// The macro contains the full mapping from every `AdapterKind` variant to
// its corresponding adapter struct, using fully qualified paths.

paste! {
macro_rules! dispatch_adapter {
	($kind:expr, $body:expr) => {
		match $kind {
			crate::adapter::AdapterKind::OpenAI => {
				type A = crate::adapter::adapters::all_adapters::[<OpenAI Adapter>];
				$body
			}
			crate::adapter::AdapterKind::OpenAIResp => {
				type A = crate::adapter::adapters::all_adapters::[<OpenAIResp Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Gemini => {
				type A = crate::adapter::adapters::all_adapters::[<Gemini Adapter>];
				$body
			}
			crate::adapter::AdapterKind::GeminiIx => {
				type A = crate::adapter::adapters::all_adapters::[<GeminiIx Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Anthropic => {
				type A = crate::adapter::adapters::all_adapters::[<Anthropic Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Fireworks => {
				type A = crate::adapter::adapters::all_adapters::[<Fireworks Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Together => {
				type A = crate::adapter::adapters::all_adapters::[<Together Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Groq => {
				type A = crate::adapter::adapters::all_adapters::[<Groq Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Aihubmix => {
				type A = crate::adapter::adapters::all_adapters::[<Aihubmix Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Kimi => {
				type A = crate::adapter::adapters::all_adapters::[<Kimi Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Moonshot => {
				type A = crate::adapter::adapters::all_adapters::[<Moonshot Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Mimo => {
				type A = crate::adapter::adapters::all_adapters::[<Mimo Adapter>];
				$body
			}
			crate::adapter::AdapterKind::MiniMax => {
				type A = crate::adapter::adapters::all_adapters::[<MiniMax Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Nebius => {
				type A = crate::adapter::adapters::all_adapters::[<Nebius Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Xai => {
				type A = crate::adapter::adapters::all_adapters::[<Xai Adapter>];
				$body
			}
			crate::adapter::AdapterKind::DeepSeek => {
				type A = crate::adapter::adapters::all_adapters::[<DeepSeek Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Mistral => {
				type A = crate::adapter::adapters::all_adapters::[<Mistral Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Zai => {
				type A = crate::adapter::adapters::all_adapters::[<Zai Adapter>];
				$body
			}
			crate::adapter::AdapterKind::BigModel => {
				type A = crate::adapter::adapters::all_adapters::[<BigModel Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Aliyun => {
				type A = crate::adapter::adapters::all_adapters::[<Aliyun Adapter>];
				$body
			}
			crate::adapter::AdapterKind::QwenCloud => {
				type A = crate::adapter::adapters::all_adapters::[<QwenCloud Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Baidu => {
				type A = crate::adapter::adapters::all_adapters::[<Baidu Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Cohere => {
				type A = crate::adapter::adapters::all_adapters::[<Cohere Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Ollama => {
				type A = crate::adapter::adapters::all_adapters::[<Ollama Adapter>];
				$body
			}
			crate::adapter::AdapterKind::OllamaCloud => {
				type A = crate::adapter::adapters::all_adapters::[<OllamaCloud Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Omlx => {
				type A = crate::adapter::adapters::all_adapters::[<Omlx Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Vertex => {
				type A = crate::adapter::adapters::all_adapters::[<Vertex Adapter>];
				$body
			}
			crate::adapter::AdapterKind::GithubCopilot => {
				type A = crate::adapter::adapters::all_adapters::[<GithubCopilot Adapter>];
				$body
			}
			crate::adapter::AdapterKind::OpenCodeGo => {
				type A = crate::adapter::adapters::all_adapters::[<OpenCodeGo Adapter>];
				$body
			}
			crate::adapter::AdapterKind::BedrockApi => {
				type A = crate::adapter::adapters::all_adapters::[<BedrockApi Adapter>];
				$body
			}
			#[cfg(feature = "bedrock-sigv4")]
			crate::adapter::AdapterKind::BedrockSigv4 => {
				type A = crate::adapter::adapters::all_adapters::[<BedrockSigv4 Adapter>];
				$body
			}
			crate::adapter::AdapterKind::OpenRouter => {
				type A = crate::adapter::adapters::all_adapters::[<OpenRouter Adapter>];
				$body
			}
			crate::adapter::AdapterKind::AtlasCloud => {
				type A = crate::adapter::adapters::all_adapters::[<AtlasCloud Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Requesty => {
				type A = crate::adapter::adapters::all_adapters::[<Requesty Adapter>];
				$body
			}
			crate::adapter::AdapterKind::ApiRoute => {
				type A = crate::adapter::adapters::all_adapters::[<ApiRoute Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Heabsy => {
				type A = crate::adapter::adapters::all_adapters::[<Heabsy Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Runcrate => {
				type A = crate::adapter::adapters::all_adapters::[<Runcrate Adapter>];
				$body
			}
			crate::adapter::AdapterKind::CloudGpu => {
				type A = crate::adapter::adapters::all_adapters::[<CloudGpu Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Cheapaimodel => {
				type A = crate::adapter::adapters::all_adapters::[<Cheapaimodel Adapter>];
				$body
			}
			crate::adapter::AdapterKind::StandardCompute => {
				type A = crate::adapter::adapters::all_adapters::[<StandardCompute Adapter>];
				$body
			}
			crate::adapter::AdapterKind::UberLlm => {
				type A = crate::adapter::adapters::all_adapters::[<UberLlm Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Llmtr => {
				type A = crate::adapter::adapters::all_adapters::[<Llmtr Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Morse => {
				type A = crate::adapter::adapters::all_adapters::[<Morse Adapter>];
				$body
			}
			crate::adapter::AdapterKind::ImpactRelay => {
				type A = crate::adapter::adapters::all_adapters::[<ImpactRelay Adapter>];
				$body
			}
			crate::adapter::AdapterKind::CheaperInference => {
				type A = crate::adapter::adapters::all_adapters::[<CheaperInference Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Atlara => {
				type A = crate::adapter::adapters::all_adapters::[<Atlara Adapter>];
				$body
			}
			crate::adapter::AdapterKind::IteraCompute => {
				type A = crate::adapter::adapters::all_adapters::[<IteraCompute Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Infer => {
				type A = crate::adapter::adapters::all_adapters::[<Infer Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Kunavo => {
				type A = crate::adapter::adapters::all_adapters::[<Kunavo Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Hopscotch => {
				type A = crate::adapter::adapters::all_adapters::[<Hopscotch Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Aigrow => {
				type A = crate::adapter::adapters::all_adapters::[<Aigrow Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Scrokroad => {
				type A = crate::adapter::adapters::all_adapters::[<Scrokroad Adapter>];
				$body
			}
			crate::adapter::AdapterKind::AtmoRouter => {
				type A = crate::adapter::adapters::all_adapters::[<AtmoRouter Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Flatkey => {
				type A = crate::adapter::adapters::all_adapters::[<Flatkey Adapter>];
				$body
			}
			crate::adapter::AdapterKind::Bf16 => {
				type A = crate::adapter::adapters::all_adapters::[<Bf16 Adapter>];
				$body
			}
			crate::adapter::AdapterKind::AiapiNetwork => {
				type A = crate::adapter::adapters::all_adapters::[<AiapiNetwork Adapter>];
				$body
			}

			crate::adapter::AdapterKind::Custom(_) => {
				type A = crate::adapter::adapters::all_adapters::[<Custom Adapter>];
				$body
			}
		}
	};
}
}

pub(crate) use dispatch_adapter;
