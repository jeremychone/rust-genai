/// Protocol-neutral settings supplied by a chat adapter when building a web request.
#[derive(Default)]
pub(crate) struct ToWebRequestOptions {
	/// Output token fallback used only when neither per-call nor client options set a limit.
	pub default_max_tokens: Option<u32>,
}
