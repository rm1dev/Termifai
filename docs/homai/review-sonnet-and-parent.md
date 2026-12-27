# Sonnet and independent review — 2026-11-09

Scope update: Gemini CLI was removed at the user’s request. References to its implementation, OAuth checks or blockers below are historical.
The first Claude Sonnet 4.5 review ran through Kiro. It was read-only and did not run tests or providers. It read AGENTS.md and the three steering documents, but explicitly omitted ARCHITECTURE.md and several core modules, tests and research documents. Its findings do not establish full implementation coverage.

## Confirmed and corrected

- Memory application now follows the other collection and tombstone writes. Earlier host/key validation failures therefore cannot already replace notes. This remains per-file atomic persistence, not a transaction or rollback across collections.
- Read-only terminal context now explicitly says tools are disabled. Host scoping remains available without promising executable tools.
- PTY metadata reads run on blocking workers. Poisoned host-metadata locks return errors.
- Execution and uncertain state belong to each PTY session rather than unbounded application maps.
- Cancellation marks the dispatch gate without waiting. Serialized blocking cleanup cannot race a queued payload past cancellation.
- Independent review found that delayed cleanup could interrupt a program started by subsequent user input. Cleanup now checks the original input revision before Ctrl-C and retains the uncertain-session fence.
- Independent frontend review found that request failure overwrote drafts edited during generation. Revision-aware restoration preserves new and intentionally cleared drafts; synchronous request ownership also prevents duplicate submission.

## Evidence and limits

Full application regression on the final checked-interrupt source: 114 passed, 15 opt-in tests ignored. Core regression: 98 passed, 4 opt-ins ignored. The PTY subset separately passed 8 tests with 5 opt-ins ignored, including stale-interrupt rejection and actual foreground-process interruption. Seven Bun frontend tests passed. TypeScript checking, all-target Clippy, formatting and whitespace checks passed. No provider requests were needed for this review.

Orphan host IDs in retained notes are not established as a bug: host deletion, import and sync can leave legitimate historical records. Blindly deleting or rejecting those records risks data loss. Permission-mode selection is trusted user input; no model-controlled mode bypass was demonstrated. CLI sandbox behavior remains version-dependent. Native observation, successful Gemini OAuth inference, external API/cloud-account verification and previously scoped platform checks remain open. Existing fixture evidence does not replace these checks.

## Second Sonnet pass

The completed second pass found no new proven defect in the files it read. It fully read shell/output/transfer, Claude/Codex adapters, CI, snippet handoff/events and both provenance manifests. It only partly read display/skill selection and searched research/permission text. It again did not read ARCHITECTURE.md, the audit/usage/UI/evaluation documents, complete SnippetsView or frontend tests. Steering came from loaded rules rather than disk. Thus neither pass establishes full Sonnet coverage of the requested files.

Follow-up uncertainties: installed Codex invocation lacks a shared capability guard; copying only its top-level model while discarding custom provider/profile configuration can select an incompatible model; Claude customization isolation relies on safe-mode semantics; Fish/PowerShell opt-ins are outside ordinary Ubuntu CI and native Windows transport remains unverified. These are not reported as proven permission bypasses. Existing official-reference/auth evidence addresses safe-mode intent but does not prove all hooks under all CLI versions. An auth-status command alone would not prove prompt-session hooks are disabled.

Codex follow-up resolved the advertised-flag guard gap and silent custom-provider model routing: shared exec flags are checked by discovery and invocation; non-OpenAI top-level provider selection returns an explicit configuration limitation. The regression asserts no private model/provider strings leak into the diagnostic. Four targeted tests and the full application suite (115 passed / 15 ignored), Clippy and formatting passed. This does not validate every feature flag's semantics in future releases or add custom-provider/profile import.

## Complete on-disk steering reading

The third, narrowly scoped Sonnet pass read every line of AGENTS.md (214), ARCHITECTURE.md (92), and product/structure/tech steering (27/75/55) from disk. It inspected Homai command/state boundaries, domain entrypoints, model serialization and typed IPC, finding no proven architectural violation in that scope. Its small style observation about a blocking-worker PTY revision read in the root command is not a demonstrated defect. This closes the missing steering-document reading, not the earlier unreviewed UI/test/document coverage.
