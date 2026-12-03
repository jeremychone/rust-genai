use super::ant_model::{AnthropicModelCapabilities, AnthropicThinkingOff};
use crate::{Result, chat::ReasoningEffort};
use serde_json::{Map, Value, json};
use value_ext::JsonValueExt;

// region:    --- Reasoning Support

pub(super) const REASONING_LOW: u32 = 1024;
pub(super) const REASONING_MEDIUM: u32 = 8000;
pub(super) const REASONING_HIGH: u32 = 24000;

pub(in crate::adapter::adapters) fn insert_anthropic_reasoning(
	payload: &mut Value,
	output_config: &mut Map<String, Value>,
	capabilities: &AnthropicModelCapabilities,
	effort: &ReasoningEffort,
	include_reasoning: bool,
) -> Result<()> {
	let mut budget: Option<u32> = None;
	let support_effort = capabilities.supports_effort;
	let support_reasoning_max = capabilities.supports_max_effort;
	let support_adaptive = capabilities.supports_adaptive_thinking;
	let support_xhigh = capabilities.supports_xhigh_effort;

	// `Zero` turns reasoning off as far as the model allows: no `output_config.effort` and no
	// adaptive/legacy thinking payload, plus the model's opt-out (see `AnthropicThinkingOff`).
	// `between_tools` (Sonnet 5.5) still thinks between tool calls; `Unsupported` models keep
	// their default thinking.
	if matches!(effort, ReasoningEffort::Zero) {
		let thinking_type = match capabilities.thinking_off {
			AnthropicThinkingOff::Disabled => Some("disabled"),
			AnthropicThinkingOff::BetweenTools => Some("between_tools"),
			AnthropicThinkingOff::OffByDefault | AnthropicThinkingOff::Unsupported => None,
		};
		if let Some(thinking_type) = thinking_type {
			payload.x_insert("thinking", json!({"type": thinking_type}))?;
		}
		return Ok(());
	}

	// Models that support effort use it as the primary reasoning control.
	if support_effort {
		let effort = match effort {
			ReasoningEffort::Minimal => "low",
			ReasoningEffort::Low => "low",
			ReasoningEffort::Medium => "medium",
			ReasoningEffort::High => "high",
			ReasoningEffort::XHigh if support_xhigh => "xhigh",
			ReasoningEffort::Max if support_reasoning_max => "max",
			ReasoningEffort::XHigh => "high",
			ReasoningEffort::Max => "high",
			// Preserve explicit budget tokens for the adaptive thinking payload below.
			ReasoningEffort::Budget(val) => {
				budget = Some(*val);
				""
			}
			// Handled by the early return above; kept for exhaustiveness.
			ReasoningEffort::Zero => "",
		};

		// Emit the effort into the shared output_config map when present.
		if !effort.is_empty() {
			output_config.insert("effort".to_string(), json!(effort));
		}
	}

	// Adaptive-thinking models use a `thinking` object, optionally with budget tokens.
	if support_adaptive {
		let mut thinking = match budget {
			Some(budget) => json!({
						"type": "adaptive",
						"budget_tokens": budget // if None, should be ok.
			}),
			None => json!({
				"type": "adaptive"}),
		};
		if include_reasoning {
			thinking.x_insert("display", "summarized")?;
		}

		// Let the model choose adaptive thinking behavior, honoring an explicit budget when set.
		payload.x_insert("thinking", thinking)?;
	}

	// Older models still use the legacy `thinking.enabled + budget_tokens` shape.
	if !support_effort || matches!(effort, ReasoningEffort::Budget(_)) && capabilities.supports_legacy_budget_thinking {
		let thinking_budget = match effort {
			ReasoningEffort::Zero => None,
			ReasoningEffort::Budget(budget) => Some(*budget),
			ReasoningEffort::Low | ReasoningEffort::Minimal => Some(REASONING_LOW),
			ReasoningEffort::Medium => Some(REASONING_MEDIUM),
			ReasoningEffort::High | ReasoningEffort::Max | ReasoningEffort::XHigh => Some(REASONING_HIGH),
		};

		if let Some(thinking_budget) = thinking_budget {
			payload.x_insert(
				"thinking",
				json!({
					"type": "enabled",
					"budget_tokens": thinking_budget
				}),
			)?;
		}
	}

	Ok(())
}

// region:    --- Tests

#[cfg(test)]
#[path = "ant_reasoning_tests.rs"]
mod tests;

// endregion: --- Tests
