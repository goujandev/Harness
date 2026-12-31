# Model connections

Alloy remembers the connection and exact model ID for each chat. In Settings, fetch models on a connection and enable the ones you want in the picker. You can also add an exact ID for a private or unlisted model. Renaming a model only changes its display name. Hiding it leaves older chats usable. Choosing another model for an existing conversation starts a new chat and carries over your draft. Changing reasoning during a task applies at the next model turn.

## Connect a service

| Connection | Setup on this Windows account | How Alloy checks it |
| --- | --- | --- |
| NEAR AI or another compatible API | Enter the API base URL and save the key in Settings. Use HTTPS or loopback HTTP. | The provider’s `GET /models` catalog is optional. Alloy requests streaming responses from `POST /chat/completions` and accepts a complete JSON reply if the server responds that way. |
| ChatGPT | Install the official Codex CLI, run `codex login` and choose ChatGPT. | Alloy checks `codex login status` before sending a request. The Codex app server provides model and rate-limit metadata. |
| Claude | Install Claude Code and run `claude auth login` with your own Claude account. | Alloy checks `claude auth status --json` for a first-party Claude login. A CLI initialization request lists the available model IDs and effort levels. |

Restart Alloy after installing a CLI so Windows can refresh its executable search path. The installer does not bundle the optional subscription clients. Use a current official version. API key logins in the CLIs are rejected for subscriptions. If a CLI is missing, signed out or incompatible, that request stops on the selected connection.

Existing plain-HTTP connections to local network servers keep their saved addresses and keys. For these older connections Alloy checks that every resolved address is local and connects directly to those addresses without a proxy. HTTP sends data unencrypted. New connections require HTTPS outside loopback. API requests do not follow redirects. Add a new connection to change an API base address.

The login and credential storage for each CLI belong to the official client. Alloy does not offer a hosted sign-in, read OAuth tokens or share subscriptions. This integration is for an individual running their own local client. Review the [Codex authentication guide](https://developers.openai.com/codex/auth/), [Claude Code authentication guide](https://code.claude.com/docs/en/authentication) and [Anthropic’s credential rules](https://code.claude.com/docs/en/legal-and-compliance) before considering other deployment models.

## Tools and attachments

Each CLI call runs in a temporary working directory outside the project. Alloy passes the conversation and available tool descriptions through standard input. It accepts a structured public answer and a list of proposed tool calls. The engine applies the same approval checks as it does for an API. Plan only offers read operations and rejects attempts to write files, execute commands, stop processes or invoke MCP tools. Stopping a request closes its Windows process job.

- Codex uses ephemeral, read-only `codex exec` with a response schema. User configuration, shell tools, web search, hooks, plugins, apps, browser and computer control are disabled. The app server provides metadata. When a user asks for an image and the account advertises support, Alloy can also request a separate read-only image turn on the same ChatGPT connection. The request uses the prompt and optional reference images. Shell execution, plugins, hooks, external MCP servers and web search are disabled for that turn. See the [CLI reference](https://developers.openai.com/codex/cli/reference/) and [app server protocol](https://developers.openai.com/codex/app-server/).
- Claude Code uses restricted, safe, noninteractive mode with an empty tool list, strict MCP configuration, no session persistence and a JSON schema. See [running Claude Code programmatically](https://code.claude.com/docs/en/headless) and the [CLI reference](https://code.claude.com/docs/en/cli-reference).
- Files are included as text. For models with image support, Codex receives temporary image files and Claude receives image blocks on standard input. A subscription chat cannot use a paid API vision fallback. API chats can use another enabled API vision model if one is configured.
- Recordings are prepared on the PC. Models with vision receive sampled frames and any speech transcript. Text models receive speech only. See [image and recording handling](media.md).
- The API can stream public answer text. CLI answers appear once their structured response validates. Provider reasoning used for compatible API history stays out of the renderer and CLI prompts.

## Reading usage

For APIs, the estimate applies the configured per-million-token prices to fresh input, cached input and output. Responses without reliable usage or pricing cannot produce a complete cost breakdown. A stopped stream can include a rough partial estimate. Older chats can retain a cost without historical token counts. The context indicator uses the latest main request and the configured or reported context window. Total token counts include additional calls for investigations, summaries and image descriptions. When a vision model on another connection contributes to the total, the tooltip identifies both connections.

Subscription calls never increment API spend. Provider-managed allowances, credits and overage settings still apply. The footer can show recent Codex allowance windows or a Claude limit event with measured utilization and reset time. Unavailable or expired readings are omitted. Account limit snapshots expire after one minute and stay in memory. See the [Claude SDK event reference](https://code.claude.com/docs/en/agent-sdk/typescript).

Catalog controls are editable because some providers only return IDs. Alloy recognizes [NEAR model metadata](https://docs.near.ai/api-reference/chat/list-available-models) and [OpenRouter token rates](https://openrouter.ai/docs/api/api-reference/models/list-all-models-and-their-properties). It uses advertised reasoning levels when present, with service-specific mappings for documented [DeepSeek](https://api-docs.deepseek.com/api/create-chat-completion/), [Kimi](https://platform.kimi.com/docs/api/chat) and [OpenAI](https://developers.openai.com/api/docs/guides/reasoning?api-mode=chat) models. Verify rates and context limits when adding a model manually.

## Verification

Run the following checks from the repository root with Node and Rust installed.

```powershell
cargo test --locked --offline -p harness-core --test connections
cargo test --locked --offline -p harness-core --lib catalog::
cargo test --locked --offline -p harness-core --lib cli::
cargo test --locked --offline -p harness-core --test agent
```

Four additional opt-in checks use installed CLI help, an isolated Claude model-list request and local servers that return synthetic text and image answers.

```powershell
cargo test --locked --offline -p harness-core --lib cli:: -- --ignored
```

Development checks used Codex 0.177.4 and Claude Code 2.1.341. Both binaries returned structured responses from local loopback fixtures. The Codex image test exercised the actual client with an isolated home directory and a local test server. Its image-only turn supports both the typed result and the optional `experimentalRawEvents` image response. Other raw content stays out of the conversation. These client features can vary by version. The NEAR public catalog was checked without credentials. Live signed-in generations, actual subscription allowances and billable API requests were left untested.
