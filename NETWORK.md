# Network activity

texterm makes no built-in HTTP requests at startup, when opening a project, or when displaying F9 or Settings. AI and Inline Completion are both off by default. Existing preferences are retained.

The AI call sites use the configured base URL, initially `http://localhost:11434/v1` (Ollama). The table lists each trigger separately.

| HTTP call site | Trigger and caller | Destination | Default |
| --- | --- | --- | --- |
| `crates/services/src/integrations/ai.rs` / `fetch_available_models` | Click Refresh in F9 or Integrations (`crates/interface/src/ui/widgets.rs`), or click a provider preset with AI loaded (`crates/interface/src/ui/settings_modal.rs`) | GET `{ai_base_url}/models` | Off |
| `crates/services/src/integrations/ai.rs` / `Client::complete` | Send a chat message in `crates/interface/src/ui/ai_panel.rs` | POST `{ai_base_url}/chat/completions` | Off |
| `crates/services/src/integrations/ai.rs` / `Client::complete` | Trigger Inline Completion manually or pause after typing with active context enabled; the answer has up to 12 lines (`src/app.rs`, `crates/services/src/integrations/copilot.rs`) | POST `{ai_base_url}/chat/completions` | Off |
| `crates/services/src/integrations/ai.rs` / `Client::fill` | The same triggers, with a model made to fill gaps in a text | POST `{ai_base_url}/completions`, or `/fim/completions` at Mistral | Off |
| `crates/services/src/integrations/references.rs` / `search` | Search in Insert > Reference, or choose another library there with a search typed | GET `api.crossref.org`, `export.arxiv.org`, the Zotero on this computer (`127.0.0.1:23119`), or `api.zotero.org` when a key is set | Only on demand |
| `crates/services/src/integrations/dictionaries.rs` / `download` | Click Download in Settings > Editor > Spelling | GET `raw.githubusercontent.com/wooorm/dictionaries` | Only on demand |

A reference search sends the words typed and the name and version of texterm. A dictionary download sends nothing about the text; spelling is checked on this computer. Clicking a link in a PDF opens the browser, for `http`, `https` and `mailto` addresses only.

Chat sends recent messages, requested file attachments and, when enabled, nearby editor text. Inline Completion sends surrounding text even for a manual request. A resolved API key is sent as a bearer token. Local Ollama accepts a blank key.

The Local / Offline badge identifies a configured host of `localhost` or `127.0.0.1`. It cannot determine whether that server forwards requests. Remote API covers other hosts, including the OpenAI, Gemini and OpenRouter presets.

The source link in `crates/interface/src/ui/help_modals.rs` and provider usage links in `crates/interface/src/ui/settings_modal.rs` open GitHub or the selected provider in a browser only on click. External programs such as Git, TeX engines, Typst (which downloads the packages that a document imports) and Pandoc have their own network behavior.
