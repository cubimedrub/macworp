/// "Explain this failure" for a failed run
pub mod explain_panel;
/// Dialog to store, replace or remove the user's own API key
pub mod key_dialog;
/// Button of the user menu for the user's own LLM
pub mod own_llm_button;
/// Settings section of the desktop: the user's AI providers
pub mod providers_setting;

pub use explain_panel::ExplainPanel;
pub use key_dialog::KeyDialog;
pub use own_llm_button::OwnLlmButton;
pub use providers_setting::LlmProvidersSetting;
