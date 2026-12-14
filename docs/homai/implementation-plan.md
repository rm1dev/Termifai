# Homai implementation plan

Status: in progress. Gemini CLI was removed at the user’s request; remaining CLI providers are Codex, Claude and Kiro. Terminal-scoped chat, four provider adapters, review-bound actions, snippet handoff, configurable API endpoint/keychain, unchanged upstream skills and independent encrypted memory records are implemented. Installed Codex and Kiro have passed native proposal/review/PTY/result/answer checks. Installed Claude 2.1.319 now passes real inference and tool-proposal checks after preserving settings-backed auth. The current requirement-by-requirement evidence and unresolved checks are in [completion-audit.md](completion-audit.md); chronological notes there explicitly identify superseded observations.

Remaining work includes latest native Claude workflow, broader skill-backed evaluation beyond the four recorded live samples, native saved-SSH workflow, external compatible-provider/cloud-account verification, and final platform/diff audit. Users must submit terminal tasks at an empty prompt. Each request captures the input revision and applies the selected permission mode; remote prompt readiness is not independently verified. Token streaming and durable conversation history are optional enhancements, separate from the user's required persistent manageable memory.

## Required behavior

- Providers: installed Codex, Claude, Kiro CLI; OpenAI-compatible HTTP endpoint defaulting to OpenAI, configurable base URL and model.
- Identity: Homai; همای in Persian and Arabic. Concise technical responses.
- Workflows: generate snippet drafts, act in the active terminal, answer host questions using observed evidence, attach selected terminal text.
- Permission modes: Supervised asks for commands and edits; Auto-accept edits asks for other actions; Auto delegates routine approval only to providers with verified support; Full access allows commands and edits.
- Memory: independently identified records with text, timestamps, scope, and deletion tombstones; user can inspect, edit and delete records. Integrate with encrypted record-level cloud merge, never one concatenated memory blob.
- Skills: research existing upstream DevOps skills, inspect content and licensing, pin revisions and record provenance. Do not author replacement skills.

## Architecture constraints

Follow AGENTS.md, ARCHITECTURE.md and .kiro/steering/*.md. Backend domain logic belongs in dedicated modules, commands in lib.rs remain thin, frontend IPC uses src/lib/api, persistence uses JsonStore. Do not modify src/components/ui manually. Never hold mutex guards across await; blocking CLI/file work must be offloaded.

## Implementation sequence

1. Complete source-backed Warp UX, social feedback, provider protocol and DevOps skill research before implementation.
2. Add core provider capabilities and approval policy with tests at the enforcement boundary. Unknown capabilities fail closed.
3. Add memory records to core models, merge, payload, tombstones and encrypted synchronization with backward-compatible defaults.
4. Add native provider adapters and cancellation; consider token streaming as an optional UX enhancement. Credentials belong in existing secure storage and must not enter memory or logs.
5. Add terminal-scoped chat panel with visible host/session binding, explicit context attachments, approval cards and stop control. Bind approved actions to the originating session even if the active tab changes.
6. Add snippet draft handoff and memory management UI; validate frontend, backend and actual CLI contracts.

## Research questions

- Warp: panel placement, selected-output context, approval interaction, keyboard focus, persistent threads and cancellation.
- User reports: distinguish individual anecdotes from recurring issues; inspect privacy, forced AI interaction, latency, context mistakes, pricing and terminal compatibility complaints directly.
- Skills: Kubernetes, Docker, Terraform, incident diagnosis, CI/CD, Linux and observability. Compare maintenance, specificity, safety, licensing and compatibility rather than popularity alone.
- CLI: verify each installed version's structured output, approval flags, tools, authentication, resume and cancellation. Do not assume equivalent permission modes.
- Remote execution: a local CLI must never implicitly treat the local machine as the active SSH host.

## Validation evidence

- Core validations cover permission enforcement, strict tool parsing, record merge, encrypted payloads, independent additions/deletions, bounded memory context and unknown-schema rejection. Exact scoped results are recorded in completion-audit.md.
- Current app suite: 112 passed; 14 opt-in cases are ignored by default. Codex/Kiro live/native checks and Claude auth/inference/proposal checks were run separately; recorded failures remain visible.
- TypeScript, all-target Clippy, Rust formatting, production frontend and isolated native debug build have passed within the scopes recorded in the audit.
- Native UI checks cover all four permission modes with a loopback API fixture, selection attachment, exact snippet bytes, independent memory CRUD/tombstone readback, pinned composer/Stop, and two-tab focus routing.
- Authenticated loopback SSH executes a fixed server-side probe; a separate live Codex response correctly names the observed OS in Persian. This does not prove a native saved-host workflow.
- Stop cancels generation/approval waiting and interrupts dispatched PTY commands. Request registration and terminal dispatch are serialized with cancellation. Uncertain sessions require reconnecting; programs may ignore interrupts.
- Actual external compatible-provider/cloud-account checks remain unverified. Claude auth retention, inference and a non-executed tool proposal passed separately; its latest native UI loop is still untested.

## Provider configuration progress

OpenAI-compatible configuration now persists through JsonStore with the OpenAI base URL default. IPC supports reading settings, saving settings, and checking credential presence without returning the credential. API keys are stored in the OS keychain, scoped to the complete validated deployment endpoint. Changing server or prefix does not reuse another endpoint's credential. Omitting a key preserves it; an empty key removes it. These settings remain local; no credential enters cloud sync or memory. HTTP generation and the permission-bound tool loop are implemented.
