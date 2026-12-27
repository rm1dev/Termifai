# Installed provider audit

Scope update: Gemini CLI was removed at the user’s request. References to its implementation, OAuth checks or blockers below are historical.
Current status (2026-11-09). Discovery is read-only; explicit live tests below make model requests. No global installation was replaced. Later evidence supersedes the chronological investigation notes.

| CLI | Installed state | Current evidence / limitation |
| --- | --- | --- |
| Codex | 0.167.0, user-local executable | Inference-only adapter; real generation and Persian observed-SSH answer passed; one repeat failed |
| Claude | Installed 2.1.319 healthy | Safe-mode/user-source auth preserved; live inference and strict Homai tool proposal passed; latest native UI loop not yet checked |
| Gemini | 0.1.9 unsupported; official isolated 0.67.0 checked | Default/API-key route had 503/timeouts. User-selected Google OAuth is explicitly rejected with IneligibleTierError (unsupported Code Assist client/account); no successful live inference |
| Kiro | 2.37.1, user-local executable | Tool-free ACP adapter; authenticated text and Homai tool proposal passed |

## Investigation chronology

Kiro help describes stream-json as ACP events, implies no-interactive, and supports selective trusted tools. Trusting fs_write is not equivalent to approval of arbitrary shell commands. Codex help exposes app-server schema generation; exec-only output must not be mistaken for a bidirectional approval protocol.

Implement discovery with timeout, bounded output and actual exit status. Executable presence alone does not establish usability. Preserve user installations and provider authentication; offer actionable diagnostics without automatic package reinstalls. Version-specific capability checks must precede invocation.

## Codex App Server protocol probe

Generated the installed 0.167.0 JSON schema into a temporary directory and inspected ThreadStartParams, dynamic tool callback, command approval and file approval schemas. Performed a real stdio initialize handshake using clientInfo.name=termifai_homai; the server returned a successful initialization result. The process was then terminated. No thread, model turn or command was requested.

The inspected stable thread-start schema exposes approvalPolicy, approvalsReviewer, sandbox, baseInstructions and developerInstructions, but not dynamicTools. Therefore an adapter cannot assume arbitrary Homai terminal tools can be registered via the stable thread-start request. Dynamic-tool callback schema existence alone is not proof of registration support. Native Codex tools run in its own execution environment, which must not be confused with an active SSH PTY. Establish explicit tool routing or a verified bridge before enabling remote actions. Native approval requests include exact command/cwd but file approval can refer to an item ID; the adapter must retain item events to display the actual diff.

This probe proves installed protocol availability only. Provider inference, permissions mapping and active-terminal execution remain unimplemented for Codex.

## Claude inference adapter source

Direct browser review: https://code.claude.com/docs/en/cli-reference . The documented --tools empty string disables built-ins; MCP tools require separate disabling. --restricted (documented minimum 2.1.248), --setting-sources, --strict-mcp-config, --no-session-persistence and --json-schema support an inference-only adapter. Initial adapter code disables built-ins and MCP tools and requests structured Homai proposals; it does not grant native execution permissions. Installed Claude is broken, so real inference remains unverified. A version lacking required flags must fail explicitly rather than retrying with weaker isolation.

## Kiro protocol verification

Direct browser review: https://kiro.dev/docs/custom-agents/configuration-reference/ . tools specifies available built-ins and MCP tools; includeMcpJson controls ambient MCP inheritance. Current documentation distinguishes V3 capability permissions from legacy allowedTools/toolsSettings, which must not be assumed equivalent. Installed help exposes both engines and ACP.

A real `kiro-cli acp` initialize probe succeeded with protocolVersion 1, loadSession=true and HTTP MCP support. No session or inference was started; the process was terminated after initialization. This establishes a bidirectional integration route preferable to treating stream-json stdout as an approval channel. Native execution still needs explicit routing to Homai's bound terminal. Custom agent configuration must disable ambient MCP and hooks/resources when used only for inference, and must be validated against the selected engine.

Kiro integration follow-up: the installed CLI validator accepted the tool-free V2 profile. A real ACP session/new using that profile in an isolated temporary workspace succeeded and returned a session ID. No inference prompt was sent. The adapter is now selectable in Homai and shares the application tool/approval loop; parser tests cover plain/fenced JSON and reject non-assistant or unstructured output. Real model generation is still unverified.

Live Kiro inference verification: the ignored authenticated_inference_smoke test was explicitly run against installed Kiro CLI. One model request returned the exact structured assistant answer and an empty tool_calls array. This proves actual authenticated generation through the adapter, beyond initialization and parser fixtures. Live tests remain ignored by default because they require the user's CLI account and consume model usage.

The separate authenticated_tool_proposal_smoke test also passed: Kiro returned a terminal_command proposal for uname -s, accepted by Homai's strict tool parser. The test did not execute the proposed command. This verifies the inference-to-Homai proposal bridge while native tools remain disabled.

## Gemini configuration research

Direct browser review: https://geminicli.com/docs/reference/configuration/ . Current docs define tools.core as an allowlist, tools.exclude for discovery exclusion, mcp.allowed for MCP selection, JSON noninteractive output, and GEMINI_CLI_SYSTEM_SETTINGS_PATH for process-specific system overrides. Installed 0.1.9 lacks the documented output-format option; do not run it with modern assumptions or fall back to native permissive actions. A modern adapter must isolate its settings and verify required capabilities before inference.

Codex live verification: authenticated_inference_smoke was explicitly run and failed at the adapter's 120-second timeout. The process is configured kill_on_drop. No successful Codex generation is claimed. Diagnose transport/model routing before treating this provider as ready; the passing event parser test does not establish runtime usability.

Codex timeout resolved: preserving the configured model alone still timed out. A local subprocess fixture established the required EOF behavior; the shared CLI transport now owns/drops stdin after sending the prompt. After this correction, authenticated_inference_smoke passed against real Codex in 6.14 seconds. The transport's EOF and private-diagnostic tests also pass. Claude shares the corrected transport. This verifies Codex generation, not yet its tool-proposal or full PTY workflow.

## Adapter revalidation — 2026-11-09

Isolated temporary installs (no global replacement): Claude Code 2.1.319 and Gemini CLI 0.67.0. Official browser sources: https://code.claude.com/docs/en/cli-reference and https://geminicli.com/docs/reference/configuration/.

An earlier Claude revision combined `--restricted`, `--safe-mode`, empty setting sources, empty native tools and strict empty MCP configuration in a temporary workspace. Its error was classified as expired/missing authentication. That classification did not establish the root cause: the later auth-isolation comparison below proves that restricted/empty-source settings can discard the CLI's otherwise available authentication. Do not interpret this earlier failure alone as proof that re-login was required. Managed policy remains applicable.

Gemini's canonical hook switch is `hooksConfig.enabled`; `hooks.enabled` was incorrect. In 0.67.0, the system-settings override rejects a non-root-owned file, so a user-created temporary system file was not a valid isolation mechanism. The adapter now creates `.gemini/settings.json` in its temporary workspace and passes `--skip-trust` for that workspace only. No persistent trust entry is added. Native-tool allowlist, MCP allowlist, disabled hooks/skills/extensions, and ignored local dotenv loading are explicit. Source inspected at google-gemini/gemini-cli v0.67.0, commit dc6602cec4a6e823aa33937144245dc421e5165f: workspace settings override personal settings, while managed system settings retain precedence. Managed policy is not bypassed. Authentication state stays with the installed CLI; credentials are not copied into the temporary workspace.

The corrected Gemini live inference reached the request phase but timed out at the adapter's 120-second bound. Inference success remains unverified. Existing machine configuration has legacy OAuth selection and an API-key environment variable; no credential values were read or logged. Do not attribute this timeout to a specific authentication or network cause without additional evidence. CLI discovery now marks Claude/Gemini versions missing required flags as `unsupported`, rather than ready based on `--version` alone.

Validation after this change: Homai routine tests 15 passed / 5 live tests ignored; TypeScript check passes. Live tests for Claude and Gemini are explicitly not claimed successful.

## Codex event semantics and diagnostic refinement — 2026-11-09

Direct browser inspection of [the installed 0.167.0 event definitions](https://github.com/openai/codex/blob/rust-v0.167.0/codex-rs/exec/src/exec_events.rs) confirms that top-level `error` is unrecoverable and `turn.failed` denotes a failed turn. Nonfatal errors are separate item events. The adapter therefore retains fatal rejection rather than ignoring those events. Tests now distinguish a nonfatal error item followed by an answer from a fatal event even after an earlier answer.

Known authentication, quota and connection phrases are mapped to fixed diagnostics; arbitrary event text is never returned. This improves diagnosis without claiming to establish the cause of the earlier generic failure. The live Persian SSH-observation test passed again after this change (22.57 seconds). Across the investigation there are successful live samples and one failed repeat; no claim of perfect provider/network availability is made. A read-only configuration check found no custom Codex provider configured, so ignored custom-provider configuration is not supported as the explanation for this machine's failed request.

## Desktop CLI lookup — 2026-11-09

All four adapters and discovery now use one command builder. The inherited PATH keeps precedence; user-local, Bun, npm-global, Cargo and Homebrew/system bin locations are appended for desktop launches. Only the child receives this PATH; Termifai's environment is unchanged, and no login shell/startup files are executed to discover tools. The same child PATH is available to `/usr/bin/env node` shebangs. Arbitrary custom installation directories still need to be present in the launching environment. Windows adds user-local npm and WinGet link locations, but runtime Windows verification is not claimed.

A subprocess test with only `/usr/bin:/bin` as its inherited PATH located a fake installed CLI under a temporary home `.local/bin`; its env-based runtime was also resolved from that directory. A separate test verifies inherited precedence, deduplication and no process-wide environment mutation. Both tests pass; all-target Clippy passes. These tests prove lookup behavior, not external-model inference.

The actual Codex smoke test was then run from the compiled application test executable with `PATH=/usr/bin:/bin`. The adapter found the installed user-local Codex and returned the exact requested assistant text in 6.70 seconds. This verifies real authenticated inference with the desktop-style restricted PATH, beyond the synthetic lookup test.

## Structured provider diagnostics — 2026-11-09

Failed JSON envelopes now classify numeric/string status codes without returning arbitrary provider text: 401/403 authentication or access, 429 quota/rate limit, and 502–504 unavailable/overloaded. Gemini's pinned 0.67.0 `packages/core/src/output/json-formatter.ts` permits numeric error codes and pretty-printed JSON. Diagnostic recognition therefore handles whitespace while rejecting partial codes and codes such as 5030. A successful Gemini response with `error: null` remains valid. Claude uses the same safe classifier for failed envelopes.

The installed Claude now reports version 2.1.319. Its status command reports logged-in OAuth state, but the actual adapter request still returned expired/missing authentication; status alone does not verify usable credentials. The user will handle sign-in. No successful post-login request is claimed. A command-local Gemini 0.67.0 check with `GEMINI_MODEL=gemini-3.8-flash` timed out at 120 seconds; no persistent model setting was changed and no cause is inferred.

Validation: 22 Homai-filtered routine tests passed, 11 opt-in tests ignored; all-target Clippy passes. These checks validate classification and transport behavior, not successful Claude/Gemini authentication or inference.

Gemini timeout follow-up: a separate 25-second diagnostic used the same isolated workspace allowlists, explicit `--model gemini-3.8-flash`, `general.maxAttempts: 1` and `general.retryFetchErrors: false`. The pinned 0.67.0 settings schema and CLI config map these options to main-chat retry configuration; they do not establish a bound on every initialization/classifier/network operation. The process still exceeded 25 seconds (zero stdout bytes, 2085 stderr bytes); bounded classification found retry and unavailable/overload indicators, with no authentication or network-error category match. This adds evidence of upstream unavailability; it does not identify the exact stalled operation or prove a successful model response. The diagnostic killed its own process group and removed its temporary workspace. No provider settings, credentials or persistent model choice changed. Do not repeat the same failed live request without changed evidence.

## Claude auth-preserving isolation correction — 2026-11-09

Read-only status comparisons in empty temporary directories established: normal and safe-mode-only invocations reported logged-in OAuth state; restricted, empty setting sources and restricted+safe-mode invocations reported no authentication. Safe mode plus user setting sources and the explicit empty built-in/MCP restrictions retained authentication. Only booleans/method labels were reported; no credentials were copied, printed or changed.

Direct browser reinspection of [the official CLI reference](https://code.claude.com/docs/en/cli-reference) confirms the distinction: restricted mode omits user/project settings, while safe mode retains normal authentication and disables personal customizations. Built-in tools and MCP tools require their own explicit restrictions. The adapter now uses safe mode, user-only settings, empty built-ins, denied MCP tools, strict empty MCP config, disabled slash commands, no session persistence and an empty temporary working directory. Managed policy remains applicable. Discovery and invocation share the required-capability list; restricted mode is no longer a requirement.

The actual adapter then returned valid structured text. Its first smoke assertion differed only by a final period (`Homai ready.`); that was not an auth failure. After clarifying the quoted, punctuation-free expected content, the live smoke and separate read-only auth-retention test both passed (25.57 seconds together). A separate real proposal request passed in 26.29 seconds: exactly one `terminal_command` for `uname -s`, accepted by Homai's strict proposal parser. The proposed command was not executed. No native UI success or universal provider reliability is inferred from these samples.

## Gemini auth selection and explicit OAuth denial — 2026-11-09

The user's old settings contain `selectedAuthType: oauth-personal`, with no modern `security.auth.selectedType`. A read-only metadata check found an API key in the process environment and no default GCA/Vertex/ADC/auth-override selectors. Inspection of pinned 0.67.0 shows that noninteractive auth uses the modern selected type first, then environment detection. A separate experiment invoked that installed release's actual settings loader with synthetic legacy-only settings under a temporary `GEMINI_CLI_HOME`: normal and Homai-like workspaces both retained the old key but produced no modern selected type. No real credentials were copied and no real settings were rewritten. Thus the isolation workspace is not what drops this legacy auth preference; those default-route samples do not prove the selected OAuth account worked.

The user explicitly chose the configured Google OAuth account for validation. A command-local `GOOGLE_GENAI_USE_GCA=true` request failed in 7.31 seconds; it did not time out. A bounded diagnostic established the concrete server response: `IneligibleTierError`, stating that this client is no longer supported for Gemini Code Assist for individuals and directing migration to Antigravity. This is an observed denial for this account/client, not proof that OAuth is unavailable to every Gemini CLI account. No fallback to the API key or another account/provider was attempted.

The public npm `latest` tag was checked with `bun info @google/gemini-cli version` and still returned 0.67.0. Legacy 0.1.9 and pinned modern source use the same public OAuth client ID; no credentials were read to make that comparison. [Official authentication documentation](https://geminicli.com/docs/get-started/authentication/) was inspected directly in the browser and still describes Google sign-in. That documentation does not override the actual service denial or establish that re-login will fix it. The owned browser tab was closed. A short-lived private trace was access-restricted, used only for sanitized diagnosis, then deleted.

Homai now maps this known failure to a fixed Code Assist account/client rejection, preserving no raw URLs, account details or provider stderr. It does not mislabel the denial as an expired session, quota issue or transient overload. The subprocess test includes split diagnostic chunks and a private-value/URL suffix; the fixed result omits both. Successful Gemini inference remains externally blocked for the selected OAuth route. Further Gemini tests must honor the user's OAuth selection; changing to API-key authentication requires their instruction.

## Codex capability and model routing follow-up

Installed `codex exec --help` was read without a model call. Discovery and invocation now share required isolation/output flags and use the exec help surface. This checks advertised capabilities, not every future feature implementation. A config with a non-OpenAI `model_provider` now returns an actionable fixed diagnostic rather than copying its model into an invocation which discards that provider. Custom server settings can instead be entered through Homai's existing OpenAI-compatible API provider; the isolated CLI adapter still does not import custom-provider/profile configuration. No user configuration is rewritten. Official CLI reference was opened at https://learn.chatgpt.com/docs/developer-commands?surface=cli ; installed help is the evidence for this installed version's specific flags. Regression execution is recorded separately once complete.
