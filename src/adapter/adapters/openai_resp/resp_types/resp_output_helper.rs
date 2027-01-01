use crate::chat::{ContentPart, ToolCall};
use crate::{Error, Result};
use serde_json::Value;
use value_ext::JsonValueExt;

/// Convert a OpenAI response output Item to a ContentPart
///
/// NOTE: At this point this is infallible, will ignore item that cannot be transformed
impl ContentPart {
	pub fn from_resp_output_item(mut item_value: Value) -> Result<Vec<Self>> {
		let mut parts = Vec::new();
		let Some(item_type) = ItemType::from_item_value(&item_value) else {
			return Ok(parts);
		};

		match item_type {
			ItemType::Message => {
				let is_commentary = item_value.get("phase").and_then(Value::as_str) == Some("commentary");
				if let Ok(content) = item_value.x_remove::<Vec<Value>>("content") {
					// each content item {}
					for mut content_item in content {
						if let Ok("output_text") = content_item.x_get_str("type")
							&& let Ok(text) = content_item.x_remove::<String>("text")
						{
							parts.push(if is_commentary {
								ContentPart::Commentary(text)
							} else {
								ContentPart::Text(text)
							});
						}
					}
				}
			}
			ItemType::FunctionCall => {
				let fn_name = item_value.x_remove::<String>("name")?;
				let call_id = item_value.x_remove::<String>("call_id")?;
				let arguments = item_value.x_remove::<String>("arguments")?;
				let fn_arguments: Value =
					serde_json::from_str(&arguments).map_err(|_| Error::InvalidJsonResponseElement {
						info: "tool call arguments is not an object.\nCause",
					})?;

				let tool_call = ToolCall {
					call_id,
					fn_name,
					fn_arguments,
					thought_signatures: None,
				};

				parts.push(tool_call.into());
			}
			ItemType::CustomToolCall => {
				let fn_name = item_value.x_remove::<String>("name")?;
				let call_id = item_value.x_remove::<String>("call_id")?;
				let input = item_value.x_remove::<String>("input")?;
				parts.push(
					ToolCall {
						call_id,
						fn_name,
						fn_arguments: Value::String(input),
						thought_signatures: None,
					}
					.into(),
				);
			}
			ItemType::Reasoning => {
				if let Ok(encrypted) = item_value.x_remove::<String>("encrypted_content")
					&& !encrypted.is_empty()
				{
					parts.push(ContentPart::ThoughtSignature(encrypted));
				}
			}
		}

		Ok(parts)
	}
}

pub fn extract_resp_reasoning_texts(item_value: &Value) -> Vec<String> {
	let mut texts = Vec::new();
	if item_value.x_get_str("type").ok() != Some("reasoning") {
		return texts;
	}
	if let Some(summary) = item_value.get("summary").and_then(Value::as_array) {
		for entry in summary {
			if entry.x_get_str("type").ok() == Some("summary_text")
				&& let Ok(text) = entry.x_get_str("text")
				&& !text.is_empty()
			{
				texts.push(text.to_string());
			}
		}
	}
	if let Some(content) = item_value.get("content").and_then(Value::as_array) {
		for entry in content {
			if entry.x_get_str("type").ok() == Some("reasoning_text")
				&& let Ok(text) = entry.x_get_str("text")
				&& !text.is_empty()
			{
				texts.push(text.to_string());
			}
		}
	}
	texts
}

// region:    --- Support Type

/// The managed
enum ItemType {
	Message,
	FunctionCall,
	CustomToolCall,
	Reasoning,
}

impl ItemType {
	fn from_item_value(item_value: &Value) -> Option<Self> {
		let typ = item_value.x_get_str("type").ok()?;
		match typ {
			"message" => Some(ItemType::Message),
			"function_call" => Some(ItemType::FunctionCall),
			"custom_tool_call" => Some(ItemType::CustomToolCall),
			"reasoning" => Some(ItemType::Reasoning),
			_ => None,
		}
	}
}

// endregion: --- Support Type

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;
	use crate::chat::MessageContent;
	use serde_json::json;

	#[test]
	fn test_content_part_from_resp_output_item_preserves_commentary_order_and_duplicates() -> Result<()> {
		// -- Setup & Fixtures
		let items = [
			json!({
				"type": "message",
				"phase": "commentary",
				"content": [
					{"type": "output_text", "text": "Hello"},
					{"type": "output_text", "text": "Checking details."}
				]
			}),
			json!({"type": "reasoning", "encrypted_content": "fixture-opaque"}),
			json!({
				"type": "message",
				"phase": "commentary",
				"content": [{"type": "output_text", "text": "Almost done."}]
			}),
			json!({
				"type": "message",
				"phase": "final_answer",
				"content": [{"type": "output_text", "text": "Hello"}]
			}),
		];

		// -- Exec
		let mut content = MessageContent::default();
		for item in items {
			content.extend(ContentPart::from_resp_output_item(item)?);
		}

		// -- Check
		assert_eq!(content.first_text(), Some("Hello"));
		assert_eq!(content.texts(), ["Hello"]);
		assert_eq!(content.joined_texts().as_deref(), Some("Hello"));
		assert_eq!(content.commentaries(), ["Hello", "Checking details.", "Almost done."]);
		assert_eq!(content.commentary_and_texts(), ["Hello", "Checking details.", "Almost done.", "Hello"]);
		assert_eq!(
			content.commentary_and_text_parts().map(ContentPart::is_commentary).collect::<Vec<_>>(),
			[true, true, true, false]
		);
		assert_eq!(content.thought_signatures(), ["fixture-opaque"]);
		Ok(())
	}

	#[test]
	fn test_content_part_from_resp_output_item_defaults_unrecognized_phases_to_text() -> Result<()> {
		// -- Setup & Fixtures
		let message = json!({
			"type": "message",
			"content": [{"type": "output_text", "text": "Answer"}]
		});

		// -- Exec & Check
		for phase in [None, Some(Value::Null), Some(json!("future_phase"))] {
			let mut item = message.clone();
			if let Some(phase) = phase {
				item["phase"] = phase;
			}
			let content = MessageContent::from_parts(ContentPart::from_resp_output_item(item)?);
			assert_eq!(content.first_text(), Some("Answer"));
			assert!(!content.contains_commentary());
		}
		Ok(())
	}

	#[test]
	fn test_content_part_from_resp_output_item_commentary_without_answer() -> Result<()> {
		// -- Setup & Fixtures
		let item = json!({
			"type": "message",
			"phase": "commentary",
			"content": [{"type": "output_text", "text": "Working on it."}]
		});

		// -- Exec
		let content = MessageContent::from_parts(ContentPart::from_resp_output_item(item)?);

		// -- Check
		assert!(content.contains_commentary());
		assert_eq!(content.first_text(), None);
		assert_eq!(content.joined_texts(), None);
		assert_eq!(content.into_commentaries(), ["Working on it."]);
		Ok(())
	}

	#[test]
	fn decodes_custom_tool_call_as_raw_string_input() {
		let parts = ContentPart::from_resp_output_item(serde_json::json!({
			"type": "custom_tool_call",
			"call_id": "call_patch",
			"name": "apply_patch",
			"input": "*** Begin Patch\n*** End Patch\n",
		}))
		.unwrap();
		let ContentPart::ToolCall(call) = &parts[0] else {
			panic!("expected a tool call");
		};
		assert_eq!(call.call_id, "call_patch");
		assert_eq!(call.fn_name, "apply_patch");
		assert_eq!(
			call.fn_arguments,
			Value::String("*** Begin Patch\n*** End Patch\n".to_string())
		);
	}
}

// endregion: --- Tests
