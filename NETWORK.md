# Network activity

texterm makes no built-in HTTP requests at startup, when opening a project, or when displaying F9 or Settings. AI and Inline Completion are both off by default. Existing preferences are retained.

The two HTTP call sites use the configured AI base URL, initially `http://localhost:11434/v1` (Ollama). The table lists each trigger separately.

| HTTP call site | Trigger and caller | Destination | Default |
| --- | --- | --- | --- |
| `crates/services/src/integrations/ai.rs` / `fetch_available_models` | Click Refresh in F9 or Integrations (`crates/interface/src/ui/widgets.rs`), or click a provider preset with AI loaded (`crates/interface/src/ui/settings_modal.rs`) | GET `{ai_base_url}/models` | Off |
| `crates/services/src/integrations/ai.rs` / `Client::complete` | Send a chat message in `crates/interface/src/ui/ai_panel.rs` | POST `{ai_base_url}/chat/completions` | Off |
| `crates/services/src/integrations/ai.rs` / `Client::complete` | Trigger Inline Completion manually or pause after typing with active context enabled (`src/app.rs`, `crates/services/src/integrations/copilot.rs`) | POST `{ai_base_url}/chat/completions` | Off |

Chat sends recent messages, requested file attachments and, when enabled, nearby editor text. Inline Completion sends surrounding text even for a manual request. A resolved API key is sent as a bearer token. Local Ollama accepts a blank key.

The Local / Offline badge identifies a configured host of `localhost` or `127.0.0.1`. It cannot determine whether that server forwards requests. Remote API covers other hosts, including the OpenAI, Gemini and OpenRouter presets.

The source link in `crates/interface/src/ui/help_modals.rs` and provider usage links in `crates/interface/src/ui/settings_modal.rs` open GitHub or the selected provider in a browser only on click. External programs such as Git and TeX engines have their own network behavior.
