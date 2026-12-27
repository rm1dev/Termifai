# Homai requirement audit

Status: incomplete. Current scope excludes Gemini CLI, removed at the user’s request. Earlier Gemini investigation entries below are historical and no longer completion blockers. Test success below applies only to its stated scope.

| User requirement | Current implementation/evidence | Remaining verification |
| --- | --- | --- |
| Installed Codex CLI | Inference-only adapter, native tools disabled; live inference, native Arabic chat and supervised action/result loop succeeded | Other native permission modes with this provider remain untested |
| Installed Claude CLI | Safe-mode/user-source adapter, empty native tools/MCP; installed 2.1.319; auth retention, real inference and strict proposal passed | Latest native UI proposal/review/result loop remains untested |
| Installed Kiro CLI | ACP adapter with empty native-tool agent; live text, proposals and native supervised action/result loop passed | Other native permission modes with this provider remain untested |
| OpenAI-compatible API, default OpenAI, change server | Configurable endpoint/model, endpoint-scoped keychain; local HTTP contract tests | User-selected compatible server inference passed; native settings/keychain UI and independent upstream identity remain unverified |
| Snippet creation | Complete fenced-code draft into existing snippet modal; extraction tests | Native save and exact whitespace/Unicode byte readback passed |
| Four permission modes | Core matrix; immutable session/request-bound action approvals | All four modes exercised with native loopback fixture; Auto has no verified provider routine decisions and therefore asks |
| Act on current terminal | PTY markers, bounded output/exit status, per-session action lock; real PTY tests | Remote prompt/foreground integration; platform coverage |
| Ask about current host | Session-derived host binding and terminal tools; instructions require observed facts | Authenticated loopback SSH probe and live Persian Codex answer passed; saved-host native UI remains untested |
| Reply to selected terminal text | RTL-aware selection context action and removable bounded attachment | Native selection-to-chat fixture flow and rebuilt composer focus passed; RTL geometry remains |
| Homai / همای identity and concise technical replies | Shared instructions sent by all adapters | Persian live identity/observed-OS assertions and native Arabic Codex identity reply passed |
| Existing professional DevOps skills | Four pinned unchanged upstream skills and 21 topic-routed references; provenance and selection tests | Four live skill-backed DevOps response samples passed manual assessment; no comparative or universal-best claim |
| Manageable memory | Independent UUID notes, host/global scope, edit/delete UI and typed IPC | Native create/edit/delete and UUID/tombstone readback passed |
| Cloud-sync memory as independent records | New encrypted collection, tombstones and record merge; two-device local-backend tests | Real cloud service integration and legacy-client behavior |
| Important terminal chat UX, Warp/social research | Source-linked browser research, panel, approval/progress/context views, code copy and focus routing | Native empty-chat layout verified; broader keyboard/action workflow evaluation remains |
| Respect repository structure/steering | Domain modules, thin commands, typed API, JsonStore, no manual shadcn UI edits | Final diff and full validation audit |

No completion claim is supported until the remaining requirement-level checks are resolved. Optional enhancements such as token streaming or durable conversation history must not be confused with the user's explicit memory requirement.

## Native desktop observation — 2026-11-09

Launched the current development binary under the separate `com.termifai.homai-test` identifier and app-data directory using a temporary macOS application wrapper. Native AX/screenshot inspection found that the expanded provider/permission card pushed the message composer below the visible area even with an empty conversation. That card is now collapsed by default, with provider context, permission mode and action-enabled state still visible. A subsequent native screenshot and AX tree confirmed that the message field and Send button fit in the visible empty-chat panel and that the message field held focus after switching to Chat.

This validates the observed empty-chat layout only. No real host was connected, no provider request was sent, and memory/snippet CRUD were not exercised in this UI run. A user interaction changed panel visibility during inspection, so no further UI actions were sent against stale state. The isolated test app and Vite server remain available for continued testing.

## Native fixture workflow — 2026-11-09

A loopback-only OpenAI-compatible fixture (`bun tests/fixtures/homai-api.ts`) was selected through Providers in the isolated test app; saving the endpoint and model succeeded. A request returned Persian text and a shell-code block through the real frontend/IPC/HTTP route. Saving that block opened the existing snippet form and displayed a success state. Native memory creation and editing succeeded; disk readback confirmed one independent UUID record with the edited content and preserved creation timestamp.

With Supervised mode and explicit empty-prompt consent, the fixture proposed only `printf 'HOMAI_E2E_OK'`. The UI showed the exact command and bound session before execution. Approving returned output `HOMAI_E2E_OK`, exit code 0 and `truncated=false` through the real PTY tool loop, confirmed independently by fixture metadata. A second request confirmed the revised approval card scrolls into view and focuses the review group rather than Approve when the native window is foreground.

Findings corrected: review cards could remain below the fold; they now scroll into view. The existing snippet modal trimmed script whitespace at save; scripts now preserve their edited bytes, and Homai drafts use the creation label rather than an edit label. Post-fix snippet readback is still required.

Previously observed UI finding: Homai's shell transport wrapper and capture markers were visible in ordinary output. A presentation-only backend filter now removes the nonce-bearing echo line and framing while preserving raw capture, ordinary output and unrelated complete log lines. Four parser tests and a real-PTY display/capture test pass. Native visual readback with the rebuilt backend remains required.

These fixture results prove application orchestration, not external-model quality, SSH behavior, memory deletion, or all four permission-mode flows. The installed app's data was not used.

## Terminal presentation correction

`homai_display` is a Tauri-free, bounded streaming filter active only for dispatched Homai actions. It renders a readable command label, excludes that action's transport echo and markers, preserves ANSI/Unicode command output and the following prompt, and keeps unrelated complete preamble log lines. Raw broadcast data remains unchanged for exit-status capture. Presentation framing completes before the tool loop is awakened, avoiding a race when consecutive actions begin immediately. Cancellation releases preamble suppression so a missing completion marker cannot hide subsequent terminal output. No shell echo mode or user shell configuration is changed.

The real-PTY test now compares both raw captured output/exit status and the filtered display stream. The interrupt test waits for an actual child-shell readiness marker, rather than treating foreground process-group assignment as proof that the child has initialized signal handling. Programs can still ignore interrupts; the uncertain-session restriction remains.

## Rebuilt native permission checks — 2026-11-09

Built the isolated app with `bun tauri build --debug --no-bundle` and the test identifier, using bundled frontend assets (`tauri://localhost`) rather than Vite. With the loopback fixture:

- Auto-accept edits: a structured `write_file` completed without a review card. Disk readback verified exactly `Homai fixture edit\n` at the fixture's fixed `/tmp` path.
- Auto-accept edits: a `terminal_command` proposal still required explicit approval. Rejecting produced the rejection tool result; fixture metadata confirmed no successful execution result for that proposal.
- Auto: this API provider has no verified routine-action approval protocol, so a command requested approval. Approving returned `HOMAI_E2E_OK` with exit code zero.
- Native terminal screenshot confirmed the readable `[Homai]` command label and ordinary output; the nonce-bearing wrapper and capture markers were absent. Shell prompt rendering and the shell's ordinary no-newline indicator remained visible.

Supervised execution was exercised in the earlier native run. Full access still needs its native workflow check; attempts to select that mode did not yield a verified state change, so no Full access success is claimed. Core permission-matrix tests are separate evidence and do not replace this missing runtime check.

The provider tool batch is now fully parsed before any action executes. Duplicate provider tool-call IDs and malformed later calls reject the batch, preventing ambiguous result correlation or partial execution of an invalid batch.

## Sync schema compatibility guard — 2026-11-09

The engine previously accepted unknown manifest versions and ignored unknown collection names when assembling and re-uploading snapshots. That can discard data introduced by a newer client. The current client now rejects unsupported manifest versions/collection names before the content-hash no-op, on each CAS retry, and in restore/link reads. Legacy decrypted monolith payload versions are validated before merge/restore as well.

A local-backend test preserves a matching no-op content hash while introducing a future manifest version or collection. Both ordinary sync and restore reject the remote; readback proves its manifest was not rewritten. All 13 engine tests pass, including independent Homai additions, deletion propagation, no-op sync, existing hosts and collection-integrity scenarios.

This protects the new client when reading future schemas. It cannot retrofit already-released clients that ignored unknown collections: mixed-version cloud behavior remains a separate compatibility limitation, and no successful old-client roundtrip is claimed. Existing format 1 monoliths and known format 2 collections remain supported. No remote cloud account was touched in this test.

## Full access and startup confirmation — 2026-11-09

The four permission choices are now native HTML radio inputs in a labelled fieldset. In the rebuilt isolated app, Full access was selected explicitly and action consent enabled on a fresh terminal. The loopback fixture's `terminal_command` ran without a review card and returned `HOMAI_E2E_OK`, exit code 0, untruncated. Its structured file edit also completed without a review card, exit code 0; disk readback matched the exact fixture content. This supersedes earlier notes that native Full access was unverified. External models and SSH are not proven by this fixture.

A separate startup issue surfaced during the test: the panel could receive a speculative session UUID while no backend PTY existed. Terminal font/layout startup barriers now have deadlines (font 1500 ms, settled-layout 1200 ms fallback), preserving the normal settled-frame path while avoiding indefinite waits when animation frames are suspended. Parent notification uses only a backend-confirmed session reference. After rebuilding, the new session was created, action consent succeeded, and both Full access actions completed. Later font/layout refresh remains responsible for corrected rendering if fallback measurements were used.

Validation: frontend TypeScript, production frontend/native debug build, and native fixture command/edit flows passed. Broader SSH/tmux sizing and background-window regression coverage is still required; this startup fix is not proof of every terminal lifecycle scenario.

## Authenticated loopback SSH and live Persian host answer — 2026-11-09

Added an opt-in SSH fixture using ssh2 1.17.0 installed in an isolated temporary dependency root, with a real server-side Bun PTY. It binds only 127.0.0.1:18762 and accepts only the generated client public key with signature verification. The system SSH client uses an explicit identity, fixture-only known_hosts, strict host-key checking and no user SSH config. No stored production host is accessed.

The PTY integration probe is bound to `fixture-server`; client and server have distinct `HOMAI_SSH_SIDE` values. It verified the server value, remote working directory, real `uname -s`, exit status 9, and marker-free display. This tests actual SSH transport, not a local shell masquerading as a remote result.

A separate opt-in live Codex request consumed that observed SSH result and shared Homai instructions. Assertions verified the Persian name همای, the exact observed OS name, no additional tool calls and a response under 400 characters. The model does not execute an unreviewed generated command in this test: only the fixed fixture probe runs. The command in the synthetic tool-history entry is shared with the exact executed probe to preserve correlation.

Routine tests exclude both fixture/model cases; commands and dependency/key setup are documented in tests/fixtures/README.md. This is not proof of every SSH shell/TUI, a native saved-host UI connection, or successful Claude/Gemini inference. Remote foreground readiness still relies on explicit empty-prompt consent and input-revision checks.

Repeat-run qualification: the SSH transport test passed again. The live Persian model test passed once (29.42 seconds), then a repeat with the exact probe command in its tool-history metadata failed with the adapter's `Codex inference failed` error (55.93 seconds). This does not prove whether the failure was network, provider state, or a protocol issue; no specific cause is asserted. The identity/observed-fact behavior has one successful live sample, while repeatable live-model reliability remains unresolved. Do not summarize both runs as uniformly green.

## Native selected-output reply flow — 2026-11-09

In the isolated bundled app, terminal Select All enabled Ask Homai about selection. Choosing it created a visible removable attachment containing actual terminal output including `HOMAI_SELECTION_TEST`. A Persian question was submitted with that attachment. The user message showed the quoted/untrusted context, the loopback API returned a response, and the pending attachment was cleared. Fixture metadata independently confirmed both the attachment framing and expected selected marker arrived. This verifies the native selection-to-chat/HTTP route, not the semantic quality of the fixture's constant answer. RTL-specific selection geometry remains covered by the existing selection helper's design, not this English-output sample.

Source review found the context menu's delayed terminal refocus could override the chat composer focus after Ask Homai. That path now skips terminal refocus for this specific menu action; other menu actions retain their previous behavior. TypeScript passes. Native focus readback after rebuilding this small correction is still outstanding.

## Latest validation and provider diagnostics — 2026-11-09

The complete application test target passes: 102 passed, 7 opt-in live/SSH tests ignored. Clippy with all targets and warnings denied passes. The seven subprocess tests cover EOF, bounded output, stderr draining, safe structured authentication errors, generic private diagnostics, and overload classification retained at timeout. Only fixed categories reach the UI; raw provider stderr is never returned.

An isolated Gemini 0.67.0 diagnostic request reached an upstream HTTP 503/high-demand retry in its numerical classifier. A separate actual adapter smoke test with command-local `GEMINI_MODEL=gemini-3.5-flash` still timed out after 120 seconds, without a recognized diagnostic. It is recorded as a failed live test, not successful Gemini inference or a proven authentication failure. Installed Gemini 0.1.9 remains unsupported by the required isolation/output capabilities. No global CLI version, model preference or credential was changed.

The live Persian SSH/Codex answer subsequently passed again in 22.57 seconds after safe error classification was added. Earlier failure remains recorded above; two successful samples do not establish general provider reliability.

## Stop/start ordering — 2026-11-09

Cancellation previously removed only an already-registered request. A Stop IPC arriving first could therefore return successfully while a later chat IPC started work. A window-scoped registry now retains cancelled/completed IDs for ten minutes, rejects reuse, prioritizes ready cancellation over polling inference, and bounds retained/running entries at 1024. Running entries are never evicted to make room for another request. The cap returns an explicit retry-later error; it does not silently forget a cancellation. Three tests verify early cancellation, running one-shot notification, window isolation, completed-ID reuse rejection, retention expiry and capacity behavior. The existing terminal dispatch guard still serializes cancellation with PTY writes.

## Rebuilt snippet, focus and memory checks — 2026-11-09

In the isolated bundled app, selecting terminal output and choosing Ask Homai focused the Message editor; the delayed terminal refocus no longer took it away. A fixture reply opened the normal snippet form. The edited script included two leading spaces, two trailing spaces and two final newlines; the saved `.sh` file matched all 30 UTF-8 bytes exactly. The UI confirmed that saving executed nothing.

A newly created disposable memory was saved, displayed as a separate note, then removed through its own Delete control. Screenshot readback showed only the pre-existing fixture note. Disk verification confirmed one remaining memory and a separate HomaiMemory tombstone for the removed UUID. No installed production app data was used.

The macOS automation AX tree omitted the visible Memory form/list after switching sections, even after explicit HTML `hidden` attributes and a named semantic region were added. Coordinate interaction and screenshot/disk verification succeeded. This does not prove keyboard/screen-reader compatibility; the observation limitation remains unresolved and the semantic change alone is not claimed as its fix.

The new request-ordering tests pass (3/3), updated all-target Clippy passes, TypeScript passes, native debug build passes and the full Rust format check now passes. Formatting was applied to the modified app integration files; no behavioral change was introduced by formatting.

## Desktop lookup and native Codex reply — 2026-11-09

A shared CLI command builder now appends common per-user/Homebrew/system bin directories while preserving inherited PATH precedence, and applies the PATH to child shebang runtimes without mutating the application environment. Two tests verify a GUI-style restricted PATH and environment/precedence behavior. All-target Clippy passes. A real Codex smoke test with parent PATH limited to `/usr/bin:/bin` passed in 6.70 seconds.

The rebuilt isolated native app selected Codex CLI through the actual provider menu. An Arabic request for a one-sentence introduction returned `أنا همای، مساعد DevOps أساعدك في إدارة الأنظمة والبنية التحتية.` through UI/IPC/CLI. Actions remained disabled. This verifies the requested Arabic identity and concise response for one live sample, not all providers or model reliability.

Provider settings now offer a fresh CLI check without remounting the view. Discovery errors have a separate alert and end the checking state rather than leaving an endless checking indicator; rechecking does not reload or discard unsaved API settings. TypeScript and the bundled native build pass.

## Pinned composer and response following — 2026-11-09

A native live-chat run exposed that long history pushed the composer off screen. Chat now has a fixed header and composer/Stop/error footer, with a separate scrolling transcript for messages, settings, context and review cards. Explicit scrolling away from the latest reply disables following; programmatic scroll updates and content growth without viewport movement do not impersonate a reader scroll. Following is applied after DOM commit without a background-throttled animation-frame dependency. Approval cards retain their separate review focus behavior.

A rebuilt native loopback fixture returned 60 lines. Screenshot readback showed `HOMAI_LONG_END` and the final lines above a fully visible composer and Send button. A delayed request kept Stop visible despite the long history; Stop cancelled it and restored the unsent draft. A subsequent delayed reply completed and the composer remained visible. The attempted separate test of preserving an older reading position was interrupted by external desktop input before a verified upward scroll, so that behavior is not claimed runtime-proven. TypeScript and the bundled native build pass. The fixture supplies deterministic long/delayed responses; none of these layout checks establish model quality.

Latest routine application suite after the shared CLI lookup and request registry changes: 107 passed, 7 opt-in live/SSH tests ignored (114 total). This supersedes the earlier 102-pass count; the separate 89 core tests remain their previously recorded validation scope.

## Chat/terminal focus ownership — 2026-11-09

Delayed terminal initialization/fit/connection autofocus now checks the current active-tab and assistant-open state before focusing. Explicit terminal interactions remain available with the panel open. Chat activation and explicit panel-close focus no longer wait for an animation frame; focus itself does not require measured terminal geometry. This prevents a queued startup focus from overriding an already-open assistant.

In the rebuilt isolated native app, opening Homai focused Message. Creating another terminal while the panel stayed open and pasting a marker without clicking the composer put that marker in the new tab's Message editor, verified by screenshot. Closing the panel and pasting a different marker put it at the terminal prompt, also verified visually. Neither marker was submitted/executed. The automation AX tree again omitted the newly switched tab's subtree; screenshot verification was used. TypeScript and the native build pass. Reconnection-specific and every-platform focus behavior are not proven by this two-tab local sample.

## Real Codex proposal → review → PTY → answer — 2026-11-09

A new empty local terminal in the isolated native app selected installed Codex CLI, Supervised mode and explicit empty-prompt action consent. The Persian request specified only `printf '%s\n' HOMAI_CODEX_NATIVE_OK` and prohibited other commands. Codex returned exactly that proposal. The review card displayed the matching session ID and exact command before any execution.

After explicit approval, the current terminal displayed the readable Homai command label, the marker and the returned shell prompt. The action result reported exit code 0, the observed marker with PTY line endings and `truncated=false`. Codex consumed that actual tool result and replied concisely in Persian with the observed output. One action was shown; no native CLI command/file tools were enabled. This proves the real provider-driven local terminal loop through UI/IPC/approval/PTY/result/answer, beyond the earlier loopback API fixture. It is not a native SSH or cross-platform result.

Tool descriptions now explicitly tell providers that commands execute in a noninteractive POSIX child shell inheriting cwd/exported environment, that cd/export state does not persist between calls, and that dependent steps must be combined. The transport behavior is unchanged; this corrects an omitted operational contract that could otherwise cause multi-step tasks to act in the wrong directory.

## Real Kiro proposal → review → PTY → answer — 2026-11-09

A clean conversation in the same empty-prompt terminal selected installed Kiro CLI with Supervised mode. The Persian request specified only `printf '%s\n' HOMAI_KIRO_NATIVE_OK`. Kiro proposed that exact command; the review card showed the original bound session ID. After approval, the terminal displayed the marker and returned to its prompt. The result reported exit code 0 and `truncated=false`. Kiro then returned a concise Persian answer quoting the observed output. Exactly one action was shown. This establishes the native Kiro/ACP-to-Homai action loop, without granting native Kiro execution tools; SSH and other modes remain separately scoped evidence.

The five existing strict tool-contract tests pass after clarifying child-shell semantics in the tool description. No transport or execution code changed in that clarification.

## Shell-aware execution — work in progress, 2026-11-09

The previous framing and file-write command assumed POSIX syntax even when the native Windows terminal starts PowerShell. Each session now stores a backend-derived execution dialect from its spawned executable; providers receive that dialect in the bound target/tool description. POSIX keeps its existing framing. Fish delegates framing/status to a POSIX child instead of using fish's unsupported `$?`. PowerShell launches an isolated child of the same executable, sends only a fixed decoder plus ASCII base64 across native argument parsing, captures exit status in the parent, and writes files through literal-path resolution and explicit BOM-free UTF-8. Child launch failure starts from a failing exit status, avoiding reuse of an earlier success. Encoded actions exceeding 24,576 characters are rejected before dispatch.

Known unsupported shells, including cmd.exe, now fail action consent explicitly instead of receiving incompatible POSIX text. They still support ordinary terminal use and Homai text chat. Cmd support, fish runtime verification, native Windows/ConPTY/Windows PowerShell 5.1 verification and larger-action transport remain unresolved; this is not a completed platform-support claim. Existing saved SSH startup still assumes a POSIX remote host.

Official references reviewed: [PowerShell CLI and exit status](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_pwsh), [Windows PowerShell CLI](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_powershell_exe), [cmd parsing](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/cmd), [fish quoting](https://fishshell.com/docs/current/language.html), and [vt100 terminal parser](https://docs.rs/vt100/0.16.2/vt100/).

PowerShell 7.6.9 was downloaded only into `/tmp/termifai-powershell-validation` from the official PowerShell/PowerShell release. SHA-256 matched the release API asset digest `a1c7e98ac403da4be5ba75c1c5855af272de7787a91d478c4267466fe58fc1af`; no global PowerShell installation changed. Three actual-process semantic tests pass for Unicode/quotes/child exit, native/error exit status, and exact relative file bytes inherited from parent location. Two routine shell-validation tests pass as well.

The first PTY harness wrote after its startup-script marker, before the interactive reader had initialized. Several attempts timed out; increasing emulator fidelity alone did not fix that readiness error. Waiting for the actual prompt and character input mode made the two-action PTY test pass in 0.79 seconds: an action exits 7 and a subsequent action proves the parent remains alive. A separate no-PSReadLine variant is being checked to cover the app's Windows startup choice without claiming to run Windows itself. The test uses a real 24×160 PTY, an ANSI screen parser for cursor-position replies and the production action writer/capture/display filter. Its dev-only dependencies declare MSRVs below this project's 1.77.2.

Exact cursor-position reports from xterm's onData path no longer increment user input revision. A report with appended command text/newline, invalid coordinates or other control sequences still counts as input. This prevents terminal protocol traffic from falsely revoking consent; the PTY test verifies that the next action retains its original revision. No arbitrary escape payload is exempted.

Claude follow-up: the installed CLI now reports healthy version 2.1.319, superseding the broken-wrapper observation. A fresh smoke test still returned the fixed expired/missing authentication message. The user said they will sign in again; successful login/inference is not inferred from that intention or from the repaired executable alone.

Shell validation follow-up: both real PowerShell PTY variants passed together (with PSReadLine and with it removed), along with the six routine PTY/report tests: 8/8 in 1.13 seconds. The core routine suite passed 91 tests with 3 opt-in PowerShell cases ignored; those 3 actual-process cases were explicitly run and passed separately. All-target Clippy passed after integrating the shell-aware writer and terminal protocol report handling. No actual Windows machine was used, and the unsupported cmd/fish-runtime/platform limitations above still apply.

Final routine application regression after the shell changes: 108 passed, 9 opt-in live/SSH/PowerShell tests ignored (117 total). The two PowerShell PTY cases and three PowerShell process cases were run explicitly and passed as recorded above. Rust formatting and diff whitespace checks pass.

## Shared chat preparation and skill-backed live evaluation — 2026-11-09

Chat preparation now lives in the Tauri-free core and is used by the real endpoint and explicit live evaluation. Existing prompt/history limits and message order are preserved. The selected asset manifest and messages come from one result, reducing drift between UI context reporting and the actual provider prompt. Three tests verify untrusted memory remains outside system instructions, unsafe system/tool history is rejected, and disabled skills contribute no assets.

Four real Codex responses covered Docker build dependencies, SRE error-budget arithmetic, Prometheus label cardinality and Terraform state sensitivity. Required skills/references were loaded by that shared function. All four answers were concise Persian text and contained no tool calls; manual review found their stated technical conclusions correct. See [skill-evaluation.md](skill-evaluation.md) for the questions, primary references, reproduction commands and limits. No upstream skill was edited or authored. The desktop version of this check was blocked by CUA observation errors for a live test app; this is not recorded as a native UI success.

Validation after shared preparation/evaluation changes: application routine suite 108 passed / 11 opt-in tests ignored; core routine suite 94 passed / 3 opt-in tests ignored. The two new live evaluation tests were explicitly run and passed, making four actual public-question model requests. All-target Clippy, Rust format check and diff whitespace check pass. Frontend source was unchanged in this refactor.

## Real Fish process verification — 2026-11-09

The official Fish 4.9.3 macOS app archive was extracted under `/tmp/termifai-fish-validation` only. Its SHA-256 matched the release API asset digest `3619fa92d540ed0dff4816594429290550d21b92226e0523457e5f0242c5e9a8`. No shell installation, default shell, or user configuration changed.

The new opt-in `homai_shell::fish_tests::real_fish_preserves_child_status_parent_and_exact_file_bytes` passed against the extracted real binary (1.23 seconds). It executes production-generated payloads through Fish with `--no-config`: the first child returns Persian output and exit 9, a second action writes a relative filename with quotes/Persian/dollar characters, and a subsequent parent command proves Fish survived. File bytes including CRLF, leading/trailing whitespace and literal command substitution match exactly; no injected marker file was created. This closes the process-level Fish runtime gap; interactive Fish PTY, screen rendering and foreground-consent behavior are not established by this test.

The core regression suite passed 94 routine tests with 4 opt-in tests ignored; the new Fish test was separately executed and passed. All-target Clippy passed. Existing Windows/ConPTY/cmd limitations and outstanding external-provider checks remain open; this is not a full completion claim.

Gemini follow-up used a bounded isolated diagnostic with explicit 3.8 Flash and main-chat retries limited to one. It still exceeded 25 seconds and emitted retry/unavailable indicators; no successful inference or precise stalled-operation diagnosis is claimed. Details are in provider-local-audit.md. No persistent provider configuration changed. The full application regression suite subsequently passed 109 tests with 11 opt-in tests ignored (120 total), including the structured-status diagnostic changes.

## Acknowledged PTY transfer — 2026-11-09

A real PTY probe of the original 8 KiB single-line payload returned neither start nor completion framing. A first attempt at shorter physical lines fixed canonical input but still failed interactive input; it is not the final implementation. POSIX/Fish actions now start a small tool-free child decoder, wait for READY, send short ASCII octal records one at a time and wait for ACK before each next record. Only an explicit DONE permits execution. Control characters and CRLF are decoded inside the child rather than passed literally through the interactive editor. This uses existing POSIX shell/printf facilities and creates no remote script file.

The production `homai_transfer` driver reads while each short write is in flight. Every write rechecks the original input revision, remains bound to the original session, and releases locks before waiting for ACK. The existing cancellation/dispatch guard serializes interruption with writes; protocol errors, lost output or timeout remain uncertain outcomes. These changes do not change the four permission modes or authorize extra actions. PowerShell retains its single encoded child-process transport.

The new real-PTY regression exercises a maximum-size 32,768-byte command in both canonical and interactive modes, verifies exact Persian/quote/CRLF file bytes, and checks the filtered display. Its harness waits for actual shell readiness; earlier startup races were diagnosed rather than counted as successful tests. The real Fish 4.9.3 interactive PTY case passed separately, with a long command and exit 7. The strict-key-checked loopback SSH test now uses this same driver and passed in 0.16 seconds. No external model request was needed. A separate actual-process test confirms that EOF without DONE discards an otherwise complete received script and creates no target file.

Validation: application suite 110 passed / 12 opt-in tests ignored; core suite 95 passed / 4 opt-in tests ignored. The new Fish PTY and updated SSH cases were explicitly run and passed separately. Native UI rendering, Windows ConPTY and external account checks are not inferred from these PTY results; their remaining audit items still apply.

## Bounded, disclosed memory context — 2026-11-09

Previously every applicable saved note was serialized into each request without a total bound. Shared preparation now includes at most 128 whole records in a 65,536-byte JSON memory budget, accounting for escaping and array punctuation. Oversized records are skipped rather than truncated, so a later smaller record can still fit. All saved records and encrypted sync/tombstones remain unchanged. Host-specific notes precede global notes, followed by descending parsed update time and deterministic ID ties; notes for other hosts never enter selection. Invalid legacy timestamps sort after valid timestamps within their scope.

The context event/UI now reports both included and omitted counts and explains the selection limits. The prompt also reports omissions so the provider is not told that the entire memory store was included. This bounds memory contribution; it does not establish compliance with every model's total token limit, which also depends on history, skills and the request.

Five targeted shared-context tests passed, including two new tests for escaped byte size, Unicode/whole records, the note-count limit, host filtering and timestamp offsets. TypeScript checking, formatting and whitespace checks pass. The isolated test-identifier native build completed successfully (`bun tauri build --debug --no-bundle`, with the existing test identifier/product override); no installed app or account was changed. Native UI observation was attempted first but the tool returned `Sky Computer Use native pipe startup failed` and an unavailable browser host. That is an observation blocker, not evidence of an application failure or successful visual validation.

All-target Clippy also passed after the native build. Visual validation and the outstanding external-provider checks remain open; the goal is not marked complete.

## Input revocation and Claude authentication correction — 2026-11-09

A new real interactive PTY regression sends every encoded command record, then injects actual user typing immediately before the final DONE write. The original revision is rejected, the driver returns the input-changed error, and the target file does not exist. The test cleans up with display cancellation/interrupt and terminates only its fixture shell. Eight routine PTY tests passed with five opt-in cases ignored. This verifies input revocation before execution; it is not a new native Stop-button/UI test.

Read-only Claude status comparisons exposed an adapter bug: normal/safe-mode invocations retained available OAuth authentication, while restricted/empty-setting-source invocations reported none. Earlier expired/missing classifications did not prove that re-login alone was required. The adapter now retains user auth/model settings under safe mode while explicitly disabling native built-ins, MCP and slash commands in an empty temporary workspace. Invocation and discovery share the capability list. Official CLI documentation was reinspected directly in the browser; the owned research tab was closed afterward. Details and source are in provider-local-audit.md.

With installed Claude 2.1.319, the auth-retention test and actual structured-response smoke passed. A separate actual model request produced one valid Homai `uname -s` proposal, which was parsed but never executed. An earlier response differed only by a period and failed the original ambiguous literal assertion; it is not counted as a passed test or an authentication failure. No account settings, credentials or global installation were modified.

Final application regression for this change: 111 passed / 14 opt-in tests ignored. The three Claude opt-in cases were run explicitly and passed (one read-only status check and two successful model tests). All-target Clippy, formatting and whitespace checks pass. Latest native Claude review/result flow, successful Gemini inference and the other open requirement-level checks remain unresolved; no overall completion claim is made.

## Selected Gemini OAuth route — 2026-11-09

Actual 0.67.0 settings-loader behavior with synthetic legacy-only config confirmed that normal and Homai-like workspaces both ignore the old auth selection for modern auth resolution. The user then explicitly selected Google OAuth. The command-local OAuth smoke failed in 7.31 seconds. Sanitized diagnosis identified the concrete Code Assist `IneligibleTierError` and an unsupported-client response for the individuals tier. The npm latest tag remains 0.67.0; official sign-in documentation still describes OAuth. These facts do not justify bypassing the service denial, changing accounts or falling back to an API key. The exact account/client access obstacle remains external and successful Gemini inference is unverified.

A fixed safe rejection category replaces the generic failure for this known response. Nine subprocess tests passed, including split diagnostic chunks and suppression of private values/URLs. Full application regression: 112 passed / 14 opt-in tests ignored; all-target Clippy, formatting and whitespace checks pass. The private diagnostic trace was deleted and the research browser tab closed. Native observation was also rechecked and still failed at the tool's native-pipe startup, so no new native UI validation is claimed.

Source inspection additionally confirmed that Google Drive/Dropbox delta backends iterate named encrypted collections generically, including the registered Homai collection; app snapshot/apply paths include independent records. This supports code integration with existing cloud transports, while the previously recorded real-account cloud check remains unperformed.

## Memory edits during normal sync finalization — 2026-11-09

Source review found a local race after the network merge: a memory write could occur after the dirty-generation check/rebase but before `apply_outcome`, or before the final dirty-flag write. Independent record IDs alone do not protect that interval. A memory-specific mutex now covers save/delete through `mark_dirty` and normal sync finalization from its post-network generation check through rebase, local apply and sync-state persistence. The network request remains outside the gate, and all these operations run on blocking workers without an await boundary. Explicit import/restore replacement semantics are not changed by this normal-sync correction.

A new core regression models a stale sync outcome followed by a local addition, later edit and deletion. Rebasing retains both device additions, the later local edit and its deletion tombstone. It exercises the actual snapshot/outcome conversion and merge path; it does not pretend to be a parallel native UI test of the mutex. Source inspection verified both mutation paths and the normal-sync commit hold the same gate through their dirty-state operations.

Validation: core all-target suite 98 passed / 4 opt-in cases ignored; application suite 112 passed / 14 opt-in cases ignored. All-target Clippy passed. The external Gemini OAuth rejection, unavailable native observation host and other explicitly unperformed account/platform checks remain open.

## Fresh build, CI coverage and final external blockers — 2026-11-09

The isolated native debug build succeeded again with the latest production changes, including Claude auth preservation and memory sync finalization. Built executable: `src-tauri/target/debug/termifai`; local artifact SHA-256 `3eea96de5ea799df28d13496d621121c2f9fd6e7948debbffe4fb2ce95e201a3`. This identifies the observed build artifact, not a reproducibility or native visual-validation claim.

Cargo metadata confirmed that the workspace default test member is only `termifai`. Existing CI therefore omitted core tests. The workflow now explicitly runs `termifai-core --all-targets` and the four Bun message/snippet boundary tests. The Bun tests passed locally and Bun's YAML parser validated the updated workflow. No remote CI run was started or claimed. Core Homai modules were formatted directly without editing vendored skills; whitespace checks also inspected all 30 new code files, not only tracked diffs. All-target Clippy passed afterward.

An additional opt-in real Claude request used the same shared preparation as the app and asked for Persian and Arabic introductions. It passed: both used `همای`, the combined response stayed below 300 characters and proposed no tools (8.06 seconds of test execution). This is a successful sample of the shared persona contract, not a claim about every possible prompt/provider response.

Native observation was revalidated and still failed with `Sky Computer Use native pipe startup failed`; this same blocker has persisted across more than three goal turns. The selected Gemini OAuth route remains subject to the explicitly observed Code Assist client/account rejection, with no approved auth fallback. No OpenAI key was present in the test environment and no local compatible server was listening on the checked Ollama/LM Studio ports; this does not establish whether the user has credentials elsewhere. External API/cloud account checks, latest native review/result flow, RTL geometry and the previously scoped platform checks are unperformed.

At this point no remaining required native/account verification can be completed with the available access. Overall completion is unproven. Further work requires a functioning native observation host and supported Gemini OAuth access; an external API/cloud check also needs an explicitly selected test account/setup. Do not repeat unchanged failing model requests or present fixture results as external service success.

## Sonnet and independent review corrections — 2026-11-09

See review-sonnet-and-parent.md for confirmed findings, corrections and coverage limits. The application regression passed 114 tests with 15 opt-ins ignored; the latest PTY subset passed 8 with 5 ignored after checked-interrupt changes. Seven Bun frontend tests, TypeScript, all-target Clippy, formatting and whitespace checks pass. Cancellation now uses session-owned state and blocking serialized cleanup; late user input prevents cleanup Ctrl-C. Draft restoration preserves edits made during generation. No new native or provider success is claimed.

Final review-source regression rerun: application 114 passed / 15 ignored; core 98 passed / 4 ignored. These are offline tests; ignored service/platform cases remain unverified.
Production frontend build also passed on this source. Vite reported mixed static/dynamic import and large-chunk warnings; no build failure occurred. This does not establish native visual correctness.

## Latest native build and review evidence

The final review-source native debug build succeeded with `bun tauri build --debug --no-bundle --config '{"identifier":"com.termifai.homai-test"}'`. Executable SHA-256: `feaa9e283ff1f4750410b361e312fab2af4391a84cfceca6f56f80fa6602b874`. No installed production app was replaced. Native observation was revalidated and again failed with `Sky Computer Use native pipe startup failed`; browser access host was also unavailable. No new rendered UI verification is claimed. The second Sonnet pass completed with no new proven defect but admitted incomplete reading; remaining uncertainty and exact coverage are recorded in review-sonnet-and-parent.md.

## Codex review follow-up validation

Discovery and invocation now share the exec isolation/output capability list. A non-OpenAI top-level model_provider produces a fixed actionable diagnostic rather than routing its copied model through the default provider. Four Codex parser/config tests pass, including the custom-provider routing regression. Full application suite: 115 passed / 15 opt-in tests ignored. All-target Clippy with warnings denied, formatting and whitespace checks passed. No live inference was repeated. The preceding native executable hash identifies the build before this follow-up; it is not the artifact for these latest source changes. Feature-name semantics across arbitrary CLI releases and custom-provider/profile import remain limitations, not claimed supported cases.

## Fish CI coverage

The Ubuntu backend job now installs Fish and explicitly runs the ignored real-process Fish transport regression. The workflow parses successfully with Bun YAML; remote CI was not run. The matching test passed locally using the real Fish 4.9.3 executable from the existing isolated validation bundle, verifying Unicode/literal file bytes, child exit 9 and survival of the parent shell. Two initial local setup errors used a nonexistent Homebrew path and then the bundle's GUI launcher (which reported denied Apple events); neither was a transport failure. The actual shell executable then passed. PowerShell remains opt-in and native Windows transport unverified. Sonnet's third pass completed all five on-disk architecture/steering reads without finding a proven violation in inspected boundaries.

## User-selected compatible API inference

The user supplied a test credential and `http://localhost:20128/v1`. Authenticated model discovery succeeded. With no explicit model selection, the server-advertised `auto` model was used for one request through production `termifai_core::homai_api::complete`, not the constant loopback fixture. The opt-in identity test passed in 4.37 seconds: assistant response contained همای, was at most 500 characters and had no tool calls. No commands executed and no account/configuration was changed. Credentials and response body were not printed or persisted in repository files. All-target Clippy passed after the test harness addition.

This proves authenticated inference through the user-selected compatible endpoint and shared instructions. It does not establish the proxy's independently verified upstream/model identity, a native settings/keychain workflow, tool-call orchestration through this endpoint or real cloud synchronization. Those scopes remain distinct.

## Compatible API tool/rejection protocol

An additional opt-in test used the production tool definitions, strict proposal parser and rejected-tool conversation shape. The selected server with `auto` returned no tool call; that run failed the exactly-one-proposal assertion and is not tool support evidence. With the server-advertised explicit `gpt-6.1-sol` model, the test passed in 5.95 seconds: exactly the fixed printf proposal was returned and parsed, then a rejection tool result was accepted and the model answered without retrying. The proposal was never executed. This verifies model-specific tool/rejection protocol compatibility, not native UI approval or terminal execution through this endpoint. No credential or response body was written to repository files.

## Gemini CLI removed at user request

Removed the provider enum/TypeScript variant, chat option/label, CLI discovery, adapter, routing and provider-specific diagnostics/tests. Stored frontend selections outside the supported provider list already fall back to OpenAI-compatible API; existing memory and API settings are retained. Prior Gemini research/results are historical only. No installed CLI or account files were changed.

Removal validation: no Gemini references remain in application/core/frontend/test/workflow source searches. TypeScript, seven Bun tests, application tests (113 passed / 16 opt-ins ignored), all-target Clippy and formatting/whitespace checks pass. Historical documentation is explicitly marked as superseded for Gemini scope.

The isolated native debug build after Gemini removal succeeded (1m 05s). Executable: `src-tauri/target/debug/termifai`; SHA-256: `f127e0dabd58bd6d299a9ebbfc9161badc34b64974f589bf68f2398591224de4`. This verifies the build artifact, not native visual correctness.

## Manual Drive verification handoff

The user selected Google Drive and then chose to run its real sync verification manually. No result has been reported, so real cloud completion remains unverified. The Google backend uses Drive appDataFolder rather than a user-selected visible folder. Suggested check: create two independent notes, sync to a second installation, edit one and delete the other, sync both ways and confirm the edit survives while the deleted record does not reappear. No cloud account was operated by the agent for this check. Gemini remains excluded under the user's later removal instruction.

## UI/UX revision before cloud verification

User priority changed to UI/UX. The extra Homai toolbar row is removed; an AI icon matching the existing plus icon dimensions/stroke sits immediately after it. The compact panel header says DevOps assistant and exposes icon-only settings/close. Providers and independent memory CRUD moved into main Settings → AI, reached directly from the chat settings icon. Memory settings retain global/saved-host scopes.

Conversation tabs preserve independent mounted chats per terminal; adding/closing tabs is supported, and closing an in-flight chat triggers cancellation. The composer contains model/provider and permission popovers; skill toggles sit in a compact menu. Menus dismiss on outside click/Escape, and conversation tabs support arrow/Home/End navigation. User messages are bubbles and assistant replies are unframed; both render Markdown/GFM with raw HTML disabled and sanitized links. Majority-letter direction excludes code; code is always LTR. Text and Terminal & Code typography are separately configurable in Theme; chat text/code inherit the corresponding family/size, including cross-window changes. Existing appearance JSON remains readable with defaults for the added text fields.

Model selection is wired through typed chat IPC into actual API/CLI invocation. API model discovery uses the configured prefix/keychain credential, bounded response sizes, timeouts and no redirects; unsupported listings allow manual IDs. Default model is optional during API setup. CLI selections pass --model to Codex/Claude or the dedicated Kiro agent model property; no global CLI settings change. Kiro model semantics were checked against https://kiro.dev/docs/custom-agents/configuration-reference/ .

Validation: frontend TypeScript, 11 Bun tests (including rendered Markdown safety/direction), application suite 114 passed / 16 opt-ins ignored, and all-target Clippy passed. The HTTP model-list regression verifies path prefix, bearer credential, sorted/deduplicated safe IDs and discovery without a configured default model. Production frontend build passed, with the existing chunk/import warnings. Native observation still fails at Sky Computer Use native pipe startup; no updated visual or click-through verification is claimed. Native build result is recorded separately when available. Cloud testing remains with the user.

UI revision native debug build succeeded in 50.12 seconds under `com.termifai.homai-test`. Executable SHA-256: `3f0d5ce85f74f030856f818b9ecc3134ab15749011d1137b50321ae3acf1b870`. No production app installation was replaced.

## Eight UI/UX follow-ups — 2026-11-10

Added the missing AI tab icon. Interface & Chat replaces Text; its typography card and Terminal & Code now share Card/Select/size controls. AI body uses the same Card headers, descriptions, content spacing and Button components as other settings tabs. Provider catalogs are fetched for API, Codex (app-server model/list), Claude (SDK initialize) and Kiro (ACP session/new). The picker uses a provider rail, searchable model list, checkmark selection and refresh. Manual model entry was removed from the normal flow. API settings fetch a default-model list after saving the connection. All three installed CLI catalog handshakes passed without a model prompt (5.62 seconds together).

Implemented real streaming via provider deltas and request/window-scoped response events. Compatible HTTP uses SSE with JSON fallback, Codex uses app-server agentMessage deltas, Claude uses stream-json partial text and Kiro uses ACP message chunks. Only top-level assistant content is decoded for previews; tools remain unexecuted until final parsing, strict argument validation and permission checks. A socket handshake regression proves the API callback receives partial text before the fixture server can finish. Interrupted partial text is explicitly marked. Messages/status text are selectable and both speakers have a full-message copy action.

All three real CLI streaming checks observed partial content shorter than the final answer before completion: Kiro 24.29 seconds, Codex 5.78 seconds and Claude 25.79 seconds in the successful runs. Initial Codex startup failed because a quoted dotted MCP override created an invalid entry; removing that override while replacing the root MCP table fixed startup. Claude structured-output tool streaming initially delivered one whole JSON argument; the streaming path now requests text JSON and validates the final result, producing actual partial content. Those initial failed attempts remain failures, not success evidence. Three additional real streaming proposal tests passed (Codex 5.48 s, Claude 9.81 s, Kiro 16.89 s); each parsed exactly the fixed printf proposal and never executed it.

Zero-only context counters are hidden; nonempty context is labelled Included context and explains relevance. The four original pinned skills are unchanged and now have an explicit AI settings card with names, sources, explanations and toggles, plus the chat menu. Skill preference changes propagate to mounted chats. Core provenance/routing tests continue to pass.

Latest routine evidence before native UI checks: application 117 passed / 18 opt-ins ignored, core 99 passed / 4 ignored, frontend 11 passed, TypeScript and production frontend build passed. All-target Clippy passed before the final additional opt-in proposal test. Native observation host became available again; rendered/click-through results will be recorded after inspecting the rebuilt isolated app. No cloud testing or production-account configuration was performed.

Native verification became possible in the isolated app. An old background-resident test process initially showed obsolete UI; it was fully quit through its app menu before relaunching the new bundle. The new UI visibly has the AI icon, direct AI-settings navigation, matching Interface & Chat / Terminal & Code cards, and four named skill toggles in both settings and chat. Native Codex model search fetched GPT-6.1-Sol and keyboard selection updated the composer’s model label. A Persian monitoring question returned an actual RTL Markdown list through Codex without terminal consent or commands. Full-message Copy was verified by pasting into the composer; triple-click selection and Cmd-C also round-tripped both assistant and user Persian paragraphs. The composer was cleared afterward. This verifies the observed native selection/copy/model/Markdown workflow; the separate provider tests, not that final-state screenshot, prove earlier token delivery.

That Persian question exposed insufficient topic keywords: enabled Monitoring did not load for پایش. Application-side topic routing now recognizes additional Persian/Arabic operational terms and normalizes Arabic/Persian yeh/kaf, diacritics and ZWNJ. Seven skill tests pass, including the new multilingual/disable regression and unchanged upstream provenance hashes. The skill instruction files themselves were not edited. API settings’ default-model selector was also aligned with existing Select primitives and clears stale catalogs during refresh. Final regular suite results: both application and core passed; core 100 passed / 4 ignored, frontend 11 passed, TypeScript and all-target Clippy passed.

Final isolated native build passed in 50.41 seconds; executable SHA-256: `74c505915b114d961dbc4fe48d5ad182774eb37b2ded19bc071ac72b4eae351a`. The final bundle's API settings fetched both loopback fixture model IDs using the same Select component as other settings; selecting and saving homai-fixture displayed Settings saved. A native API chat with Persian پایش سرور then displayed Included context with one relevant skill and one saved note; expanding it showed Monitoring Expert and the explanation. The fixture returned a framed code block through the production JSON fallback for a requested stream, proving that compatibility route, not upstream model quality. The temporary fixture server was stopped afterward. Settings/keychain credentials and production application data were not changed.


## Autopilot, snippet intent and terminal consent — 2026-11-10

Moved terminal consent from the permission menu to a labelled Autopilot switch immediately after the model picker, using the existing generated Switch primitive. Permission modes retain their independent approval contract. Snippet handoff is stored per assistant response from the initiating user request; ordinary file/code requests no longer expose Save code as snippet. Quoted terminal selection and model output cannot enable that flag.

Fixed a reproducible false consent invalidation: xterm focus reports ESC[I and ESC[O pass through onData, but are protocol reports rather than typed commands. Only exact focus/cursor reports are exempt; mixed reports plus commands and actual user typing still revoke consent. A stale-consent tool error now disables Autopilot and provides recovery instructions.

Validation: 12 frontend tests / 27 assertions, TypeScript, all-target Clippy with warnings denied, formatting/whitespace checks and the isolated native build passed. PTY suite: 8 passed / 5 opt-ins ignored, including exact report matching, real-shell focus revision preservation, long file writes and preventing file writes after actual input changes. Core permission matrix and independent memory identity tests passed. Native executable SHA-256: a70523eb9f533edcd22a0cd12110eb69e158f25a807121805f88a2f0e19c8604.

Native test in the isolated app visibly shows Autopilot to the right of GPT-6.1-Sol, with a compact pill switch. A real Codex request in Full access wrote index.html in /tmp/termifai-homai-autopilot-20261110 without a review card. The production terminal action completed with exitCode 0; independent disk readback verified 405 bytes, the Persian ترمیفای heading and centered CSS. No production data or cloud account was changed.

The first additional Auto request was cancelled while waiting; it is not success evidence. On retry, real Codex produced a write_file proposal, Auto displayed its fileEdit review card, and Approve executed it with exitCode 0. Independent readback of auto-check.txt exactly matched HOMAI_AUTO_OK. This verifies the current CLI Auto contract (ask, then execute), not provider-side routine auto-approval.

Native snippet visibility was checked with the loopback constant-response fixture: the ordinary Persian code-example request showed a fenced block with Copy and no snippet button. The explicit Persian snippet-creation request returned the same code and showed Save code as snippet only under that response. Autopilot was off for these UI checks and no code ran. The temporary fixture server was stopped afterward. These checks establish conditional UI behavior, not model inference quality.


## Autopilot removed at user request — 2026-11-10

Supersedes the separate-toggle UI described above. Removed the Autopilot switch, its state, import and recovery/status copy. Each explicit submission now captures the bound terminal input revision and uses the selected permission mode, defaulting to Supervised. Input typed after submission still causes backend dispatch rejection; the revision is never refreshed at approval/dispatch. Session replacement aborts a delayed snapshot before inference. If terminal context is unavailable, chat can continue with a visible diagnostic and no terminal tools. Usage and permission documentation reflect this request-scoped flow.

Frontend TypeScript and 12 tests / 27 assertions passed. No Rust execution/approval policy was changed. Native artifact/interaction evidence is recorded below when available.

Native build passed on retry after the first build was externally terminated with SIGTERM (exit 143). Final executable SHA-256: f9d84ebc8632f6ac966b6eba96c323b5fc95f0210097b6f090cfe6d4b0a28c3e. In the rebuilt isolated native app, the composer visibly has only Permission mode, model and Send controls. With default Supervised and no separate activation, the loopback fixture proposed a fixed printf; a command review card appeared and Approve returned exitCode 0 and exactly HOMAI_E2E_OK. This verifies request-bound action context and review/execution routing, not live model quality. The fixture server was stopped afterward.


## Termifai permission simplification and bottom-aligned Copy — 2026-11-10

Replaced the four-mode contract with Chat only, Supervised (default), and Full access. Chat only supplies no terminal tools even when a crafted context claims shellReady; the shared approval queue independently rejects every action kind in that mode. Supervised requires approval for commands and structured file writes, while Full access executes them without review. Removed the unused provider-routine approval parameter and old Auto/Auto-accept edits modes throughout the contracts. Missing IPC mode defaults to Supervised; obsolete mode values fail deserialization. The menu and selected Full access label use the theme's destructive red. Copy controls now align to the bottom edge and retain the 4px user-bubble gap and 12px glyph.

TypeScript and 12 frontend tests passed. Homai core tests: 45 passed / 4 opt-ins ignored, including every action kind across all three modes. The app's crafted Chat only context and missing-mode defaults tests passed. The first complete app suite had one failure in the existing PTY revoke-before-commit regression (revision 3 vs 4 before its final revoke callback); its isolated rerun passed, and the complete rerun passed 119 tests / 19 opt-ins ignored without changing that test or PTY production code. That first failure is retained as a test reliability observation. All-target Clippy with warnings denied passed. Native verification follows below.

The first native build was stopped with SIGTERM while quitting the previous isolated app. Inspection found the existing daemon-stop helper uses pkill -f com.termifai, which also matches the test build's identifier argument; the retry starts after shutdown to avoid that collision. No daemon/quit behavior was changed in this task.

Native fixture verification on build 08b2109cb90813c34a209bf46d572c6dc18de3aa2a1a225129890cc85b8feb90: the initial mode was Supervised; its fixed printf proposal displayed Approve/Reject and ran only after Approve (exitCode 0, HOMAI_E2E_OK). Chat only returned an ordinary answer with toolsAvailable=false, and an intentionally unsolicited tool proposal was rejected without adding a terminal action. Full access then ran the fixed printf without a review card and returned the same verified result. Screenshot inspection showed the red Full access label and exactly the three requested choices. The fixture server was stopped. These are orchestration/UI checks, not live inference evidence. Bottom alignment uses absolute bottom positioning; native AX clicks did not expose the hover-only icon, so the screenshot is not claimed as visual proof of its bottom position.

The native Chat only rejection still displayed the old unattached-terminal diagnostic: its compile had begun before the diagnostic-only source edit. A final rebuild includes the clearer Terminal actions are disabled for this request wording; it does not change the verified permission behavior.

Final native rebuild passed (17.89 seconds), including the diagnostic wording. SHA-256: 119a7ac1354d812341c9ff587b385eda7be6816028f0038c2a980093e77a7a4c. The isolated bundle was updated for its next launch; the already-running test process retains the earlier diagnostic.


## Persisted model and permission defaults — 2026-11-10

Extended the existing local view-preferences record with model and mode. New chats restore the latest saved provider/model pair and permission mode, including an explicit Full access selection; legacy/missing/invalid modes default to Supervised. Existing mounted chats retain their own choices while skill toggles continue to refresh across windows. Selecting a model in an older chat writes its provider together with the model, avoiding cross-provider IDs. Provider changes reset an incompatible model; clicking the current provider retains its selection. Preference edits merge with the latest stored record so skill or mode updates do not overwrite the latest model. No session ID, input revision, conversation, secret or CLI configuration is persisted here.

TypeScript and 16 frontend tests / 40 assertions passed. New cases cover legacy records, persisted Full access/Chat only, preserving model/provider across unrelated edits, provider switching/older-chat pairs, invalid values and removing stale terminal-binding fields. Backend approval/execution code was not changed. Native restoration evidence follows below.

Native build passed in 17.53 seconds; SHA-256: 983304ef60b2b5271795b0b63be5bfd50d8055fb2a9634ffedea98ea07c432e7. In the isolated app, selected homai-fixture-alt from the loopback API catalog and Full access, then created a new chat: both selections were restored. Changed the second chat to Chat only, returned to the first chat and verified it retained Full access. A third new chat inherited Chat only plus homai-fixture-alt. Fully quit and relaunched the isolated app; the new chat again restored Chat only and homai-fixture-alt with the fixture server stopped. No inference, terminal command, file action, cloud sync or production app setting was used for these checks. The fixture server was stopped after catalog selection.


## Provider toggles and curated API models — 2026-11-10

Added independent persistent enable switches for API, Claude CLI, Codex and Kiro CLI to the existing JsonStore-backed non-secret configuration. Legacy settings enable the four existing providers and retain only their prior default API model; an explicit empty selection or all-disabled state remains empty. API models are selected in settings and ordered with accessible up/down controls; the first becomes the default. Chat lists only that saved order without requesting the full server catalog. Disabled providers and unselected API model IDs are also rejected by backend inference/catalog routing. A settings event refreshes mounted chats; disabling their current provider blocks Send and requires explicit provider selection rather than silently changing the destination. Removed API selections fall back to the configured first model.

Provider settings now use official names, green ready status, and an always-visible password input immediately below the base URL. Blank preserves the saved endpoint-scoped key; an explicit removal control clears it only on Save. Endpoint changes reset selected models for the new server; keys remain in the system keychain. Model/enable edits save automatically and do not change credentials.

TypeScript and 18 frontend tests / 47 assertions passed. Homai core: 49 passed / 4 opt-ins ignored; app: 119 passed / 19 opt-ins ignored. New cases cover migration, stable ordering/deduplication, first-model default, rejection of hidden IDs, independently disabled providers and empty selections. Native verification follows below.

All-target Clippy with warnings denied and formatting/whitespace checks passed. Isolated native build passed in 1m 04s; SHA-256: a0574a5f27abc38ff0be0f28f17a9be6634ffd73e9f3eb8b3afa2e7861929c9a. Native settings visibly show the API-key input directly under the base URL, the official CLI labels, independent switches and green ready text. Added the second loopback model, moved it first (Default moved with it), then removed the original model from chat. Disabling API and Claude left only Codex and Kiro CLI in the open chat's provider rail and kept Send disabled despite a nonempty draft. Re-enabling restored availability through the cross-window event. Both switches were restored enabled afterward. The chat then listed only homai-fixture-alt with Default; choosing it and sending a Chat only request reached the fixture with model=homai-fixture-alt and toolsAvailable=false. This verifies default routing, filtering and controls through production orchestration, not upstream inference quality. The temporary fixture server was stopped. No credential, terminal action, production configuration or cloud account was changed.


## Header removal and title-bar motion — 2026-11-10

Removed the standalone DevOps assistant header. Its Settings/Close controls now share the existing conversation-tab row with New chat. The title-bar AI icon uses the theme's gold/yellow token and a repeating sparkle scale/tilt animation only while hovered. Replaced display:none panel toggling with a clipped width transition of 150ms, keeping chat state mounted. Closed panels are inert and hidden from accessibility. Pointer resizing disables the width transition during dragging; the resize hit area stays within the clipping boundary. Reduced-motion preferences suppress the transition and hover loop.

TypeScript, 18 frontend tests / 47 assertions and production frontend build passed. No backend or generated UI primitive was modified. Native layout evidence follows below.

Native debug build passed in 56.76 seconds; SHA-256: dbf11eff653002fde5e1ce77c47744a635f7aa3d583a831696ecd1980eb92394. The rebuilt isolated app visibly has a gold title-bar AI icon, no separate assistant heading row, and tab-row New chat/Settings/Close controls. Open/close/reopen worked; closed chat controls disappeared from the accessibility tree and a typed draft survived reopening. The draft was cleared afterward. The moved Settings control opened the AI tab directly and the settings window was closed afterward. An early screenshot captured an intermediate opening frame; the completed layout fit the panel with all controls visible. The 150ms duration and infinite hover rule were verified in source/emitted CSS; no frame-timing benchmark or animation recording is claimed. No command or model request was sent.


## Opening-motion follow-up — 2026-11-10

The user reported that only closing felt changed. Inspection found the width animation resized xterm on every frame through its synchronous ResizeObserver/fit path. Replaced the width transition with explicit Web Animations transform motion, duration 150ms for both directions. Opening reserves the final terminal/panel layout once before the slide; closing releases the panel width after the slide finishes. Repeated toggles start from the currently displayed transform and cancel the previous animation. The latest animation alone can complete closing; unmount cancels it. Reduced motion uses duration zero. Chat content stays mounted and closed controls remain inert.

TypeScript, 18 frontend tests / 47 assertions and production frontend build passed. No backend was changed. Native verification follows below.

Native debug build passed in 1m 00s; SHA-256: a8c6b5a52c0b8665173d957acfbc4f8c86457590af07f08282de2b5bca2874cb. In the rebuilt isolated app, open/close/reopen and consecutive toggle clicks reached the correct final layout without a stuck panel. Raising the native window was necessary for reliable compositor screenshots; background AX actions alone left captured animation frames stale. The final foreground screenshot showed the fully opened headerless panel and all controls. The implementation uses the same explicit 150ms Web Animations duration for opening and closing; no independent frame-timing benchmark is claimed. No model call, terminal command or configuration edit was performed.


## Measured opening-delay root cause — 2026-11-10

The user again reported approximately one-second opening. Added temporary local-only timing events for click, layout, transform setup, animation start/finish, first frame and xterm fit. The old terminal flex item had width:100% with an automatic flex basis/minimum tied to xterm's canvas. Opening generated 35 fit callbacks across 1140ms, despite the opening layout starting only 9ms after click. Added min-w-0 and flex-1 to the XTerminal root, so its canvas cannot determine the flex basis/minimum beside the assistant. No further animation-duration change was needed.

On the instrumented native build after the fix, three completed foreground opening samples reached first frame at 4/4/5ms and animation completion at 165/156/165ms after click; each opening had one fit callback (655px target from 1075px). Three closing samples completed at 165/155/155ms and resized once afterward. AX-generated background actions can pause requestAnimationFrame until activation, so those incomplete background samples are excluded from foreground timing claims. Temporary frontend event instrumentation and the debug Rust listener were removed afterward. TypeScript and all 18 frontend tests passed. Final clean build evidence follows below.

Clean native build passed in 18.45 seconds; SHA-256: fb265e4ecb4bb0c628da30c6c96175c5558fc32b4411e8d94bb6358b2ce083cc. Temporary tracing code and listener are absent from source and the clean build.


## Chat carousel, provider cache and animated SVG — 2026-11-10

Removed panel Settings/Close controls; the title-bar AI toggle closes the panel and main Settings retains AI configuration. Conversation tabs use an overflow carousel with left/right controls, hidden scrollbar, wheel navigation, active-tab reveal and middle-button close with autoscroll prevented. Closing a busy chat retains existing cancellation cleanup.

Added a webview-shared cache per provider (curated/full-catalog variants), including in-flight deduplication and safe failure retries. Provider configuration events now identify only changed providers; API endpoint/key/model-selection edits affect only API and independent CLI switches affect only that CLI. Version/status changes observed by Check CLIs again invalidate that CLI only. Inference errors invalidate only the requesting provider and notify other app windows; cancellations do not invalidate catalogs. Old invalidated in-flight responses cannot repopulate the cache. Removed manual catalog refresh controls; failed catalogs offer retry. Reopening menus or switching chats uses cached results.

Replaced whole-icon rotation/scale with an inline animated SVG: the main star draws its own stroke and smaller stars twinkle independently on hover, with reduced-motion support. No generated UI primitive or permission policy changed. TypeScript, 22 frontend tests / 58 assertions and the backend changed-provider regression passed. All-target Clippy passed before extracting the tested invalidation helper. Native evidence follows below.

Native debug build passed (15.15 seconds on the final recorded run); SHA-256: 2c3583b17b9a865cdf4b93ffc803695c057e0bb2cfbc30a0c7b1ea49c13fbac3. Final all-target Clippy passed after the invalidation helper/test extraction. The isolated test binary was updated atomically. Native UI verification is blocked at startup: a process sample locates the main thread in vault::op_try_cached_unlock → keyring → SecKeychainFindGenericPassword, before setup completes. CUA app acquisition timed out and access to com.apple.SecurityAgent is denied by the computer-use tool. No Keychain settings, credentials or production data were changed. Carousel/middle-click/animated-icon behavior has source/build verification but no completed native observation for this revision.

## Per-response terminal actions, incremental text and provider thinking — 2026-11-10

Conversation entries now retain their request ID, per-round text/thinking snapshots and action progress. Action updates replace the matching action in its original assistant response, preserving earlier replies when another request starts. Each response shows its own action transcript with a four-visual-line default preview and expand/collapse control. Interrupted replies preserve partial text, provider thinking and action evidence; pending actions become interrupted. Only user/assistant answer text enters later provider history; thinking and UI metadata are excluded.

Removed both time-based preview discard paths. The application emits cumulative per-round snapshots immediately, without clearing previous tool-round content. API requests explicitly accept SSE, detect SSE bodies when proxies mislabel Content-Type, decode split UTF-8/SSE lines, and finish on [DONE] without waiting for HTTP EOF. Text and provider-supplied thinking use separate channels: compatible API reasoning_content/reasoning/summary details, Claude thinking_delta, Codex reasoning summary notifications, and Kiro agent_thought_chunk. Thinking is expandable and remains available after completion; no reasoning is fabricated. Empty-chat heading removed; conversation tabs remain. The manual loopback fixture now honors stream=true instead of always returning buffered JSON.

Validation: 26 frontend tests / 76 assertions passed, including per-request action isolation, early partial text/thinking, tool-round retention, interrupted responses and default action preview. TypeScript passed. App all-target tests passed (122 passed, 19 opt-in ignored), including two gated real-HTTP fixtures proving thinking and text arrive before completion with correct and incorrect Content-Type, fragmented UTF-8, and DONE while HTTP stays open. Explicit authenticated incremental-text smoke tests passed separately for Codex (8.95s), Claude CLI (46.60s), and Kiro CLI (48.07s); these public DevOps-question probes executed no terminal tools. All-target app Clippy passed. Core-specific tests and final native build are recorded below.

Core-specific SSE/independent-thinking tests passed (2/2). The loopback manual fixture emitted 11 incremental HTTP chunks with a thinking event and DONE. Formatting check and final native debug build passed (1m 06s); SHA-256: ee8150af06372decd785ec3c5dd8af267e0b2cbb93034e1620398d17a6fd0a58. No native UI observation is claimed for this revision; the previously documented Keychain startup blocker was not bypassed.

## Full-access host inspection fallback and visible failures — 2026-11-10

User reported a Persian OS question followed by an interrupted retry and a claim that terminal tools were unavailable, with Full access selected. The original provider/model and failure detail were not supplied, so the exact historical failure is not established. A proven frontend defect was fixed: failure to obtain the terminal revision previously set a transient error and continued sending a tool-free request. Action-enabled requests now fail preflight with an explicit terminal error instead of silently downgrading. Missing sessions also fail clearly in action-enabled modes. Chat only continues to omit tools without requesting an action revision.

Each failed response retains its actual error in the transcript. Interrupted assistant claims are excluded from later provider history. Current backend capabilities explicitly direct host inspection through Homai tools, distinguish the inference CLI sandbox from bound-terminal execution, and override earlier claims about unavailable tools. Chat-only and unattached-terminal descriptions explain their respective limitations. Permission enforcement is unchanged.

Validation: 30 frontend tests / 86 assertions, TypeScript, 122 app tests (20 optional ignored), all-target Clippy and production frontend build passed. An explicit authenticated Codex regression reproduced the Persian question/follow-up with an earlier no-tools claim: the model proposed validated terminal commands, then answered using a synthetic Ubuntu/Linux tool result (57.78s, two model calls). No proposed command was executed by this probe; real PTY transport remains covered by existing app tests. This does not identify the provider or exact interruption cause in the user's original conversation.

## Codex gpt-6-luna current-terminal capability channel — 2026-11-10

The user reproduced a no-terminal-access answer in Full access, then identified Codex / gpt-6-luna. The running development binary was newer than the earlier terminal preflight fix. Inspection found the Codex app-server received only the generic Homai identity as baseInstructions; current host capabilities, skills and tool schemas were embedded in the ordinary JSON user payload, while native tools were disabled. Codex now receives the trusted prepared system message, the strict proposal contract and supplied Homai tool schemas in its actual baseInstructions channel. Conversation history, saved notes and terminal text are not promoted into that channel. Native tools remain disabled and every proposal still goes through the existing validation and permission/PTY path. Added a local capability-dispatch log containing only provider, attachment flag and tool count, without prompt, credentials or host contents.

Validation with the exact requested gpt-6-luna: two authenticated two-call probes passed. The first used a fresh chat and the exact Persian question “مشخصات این سیستم چیه؟” (31.15s); the second included an earlier assistant no-tools claim (25.87s). Both produced validated terminal-command proposals, then answered from synthetic Ubuntu/Linux/resources tool output. These probes executed no proposed command. An earlier default-model Codex run passed as well (22.91s). A regression test verifies current capabilities and schema enter the actual instruction builder while user history does not. Final app tests: 123 passed, 20 opt-ins ignored; Clippy passed.

During investigation, analogous Claude/Kiro instruction-channel changes were explored. Claude returned invalid structured output and Kiro returned an ACP error in their separate live probes. Those production changes were reverted, and no successful Claude/Kiro regression claim is made for this revision. The final production fix is scoped to Codex, the provider the user identified. CUA could not bind the development executable (Invalid app); no native UI observation is claimed. Native build evidence follows.

Final isolated native debug build passed in 53.83s; SHA-256: 080a2768afb5e31df16485566308f64de29d2f778726072209f92df39e6537f4. Production application bundles were not replaced.

## Bash highlighting in terminal actions — 2026-11-10

Terminal-action commands now render with Prism's Bash grammar using escaped React token nodes, scoped theme-variable colors and inherited code typography. Only Prism core and Bash are imported. Status labels have semantic theme colors; model-facing result envelopes are decoded into actual output lines, exit code and truncation information. Unknown result shapes remain readable JSON; plain results remain unchanged. LTR, text selection and the four-line expandable preview are retained. No backend or permission behavior changed.

Validation: TypeScript and 32 frontend tests / 96 assertions passed, covering Bash tokens, escaped HTML-like shell contents, decoded multiline results, errors and preview behavior. Production frontend build passed. No native UI observation is claimed for this revision.


## DevOps execution workflow and privileged terminal state — 2026-11-11

Investigated the user's Ubuntu/root-SSH trace against upstream OpenSSH, Ubuntu, sudo and MCP documentation; see devops-execution-design.md for diagnosis, sources, design and explicit limitations. Implemented fresh bound-PTY environment observations at the beginning of the system instructions (OS/release/architecture/user/UID/groups/cwd plus separate noninteractive sudo credential and policy observations). Supervised approves the fixed probe, Chat only never runs it. Observed metadata remains ephemeral. OS release is parsed without sourcing it as code.

Tool schemas now carry user-facing reason and optional risk. The backend requires an explanation, accepts a single short observable step per model response, returns policy errors for correction and bounds repair attempts. Known access/authentication/destructive changes require one-shot confirmation even in Full access. Known SSH reload/restart operations require a standalone successful active-config sshd -t in the current request; a recognized SSH-config edit invalidates that observation. These guards are conservative workflow checks, not a general shell sandbox or complete classifier for arbitrary programs.

Added a fixed-purpose human terminal-input path for sudo -v and sudo passwd root. Ordinary capture commands require sudo -n; password input is never supplied by the model. The interactive path uses zero-length output capture, observes the actual completion marker/exit code, and does not return credential output to the model. UI disables the chat composer while credential input is needed and offers explicit terminal focus. After the process ends, a Continue/Stop handback checks the human has left an empty shell prompt before renewing input revision and observing state. Repeated attempts of the same credential purpose in a request are blocked. Existing cancellation, uncertain-session fencing and per-session execution locks remain in effect. Explanations and action progress appear with their respective response rounds. Nonzero exits show failure.

Codex receives prepared state in actual baseInstructions; Claude receives it through append-system-prompt and Kiro through the dedicated agent prompt. Claude's schema flag remains disabled during streaming because enabling it suppressed partial content in a live probe; the existing strict streamed-JSON validation remains. Workspace cleanup for Claude/Kiro now uses spawn_blocking.

Validation: 34 frontend tests / 102 assertions; TypeScript; 125 app tests passed with 21 optional tests ignored; 55 selected core Homai tests passed with 4 optional tests ignored. New tests cover group/root/auth distinctions, sensitive-action confirmation under Full access, SSH validation gating, explanation/round rendering, and discarded human output. A real portable-pty handoff test successfully waited for synthetic human input and returned no input/output text. Explicit Codex gpt-6-luna live workflow probes with synthetic Ubuntu context verified initial key/password clarification, requesting terminal authentication after sudo needed a password, and stopping after a failed human authentication result (final three-call run 59.79s). No proposed command or SSH mutation was executed by those model probes. Claude incremental streaming passed (10.59s); Kiro incremental streaming passed (29.31s).

Final native debug build passed (1m 10s); SHA-256: b6d1416bcf6861a48e35bbc56fb0e4268d2bbf886fd20e91b47e989f43ced491. No production bundle, real SSH configuration or root password was changed. No native UI observation is claimed for this revision. Known limitations include POSIX-only credential handoff, no general nano/vim control, and inability to infer remote foreground-TUI readiness from the local SSH PID. A full app launch with new backend code is required. During testing, a build hit disk exhaustion; only old reproducible incremental compiler caches from this repository were removed, then checks resumed successfully.


## Correction: Termifai-supplied context, no automatic environment actions — 2026-11-11

The user clarified that Termifai should supply existing host/terminal information, rather than re-running environment discovery on every reply. Removed observe_environment completely, including its environment approval/action records and its invocation after credential handback. Removed the core probe script generator. No replacement hidden command, SSH session or dashboard polling was introduced.

Added a passive snapshot adapter that reads the live PTY entry and projects only non-secret fields from its associated host profile. SSH receives configured OS, login user, address/port, name and configured directory; local PTYs receive explicitly labeled application/launch metadata. Initial directory is retained by the PTY session, but not claimed as current cwd. Runtime UID, effective privilege, cwd and sudo status remain unknown when Termifai has no observation. Remote contexts never fall back to the local application's machine facts. The same passive context is available in Chat only. Profile root login is not treated as current root privileges. Snapshot collection has no PTY write or network operation.

Instructions now prohibit blanket discovery on new requests or follow-ups; missing metadata alone does not justify a scan. Task-specific necessary inspections still use the normal tools/permissions. Credential handback refreshes only the passive snapshot and input revision. The source/limits are included in system context, and the selected-provider tooltip mentions terminal metadata. Updated design/usage docs supersede the previous prototype's per-request-probe description.

Validation: two core snapshot tests passed (secret-field projection, root/profile distinction, and no local fallback for remote sessions). App suite passed: 125 tests, with the then-existing 21 opt-ins ignored. TypeScript passed. An additional explicit gpt-6-luna two-call regression reproduced the root-SSH question followed by «رمز عبور»: no initial discovery request and no general environment discovery on follow-up (17.55s); no commands were executed by that model probe. Native debug build passed in 1m 11s; SHA-256: c479d50fa977839cc083c5dcf83577eca755f42b95e376839a0acf7bd84128cb. Formatting and whitespace checks passed. Native UI observation is not claimed; production bundles and server settings were not changed.
