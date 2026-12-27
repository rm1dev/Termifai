# Homai permission and terminal contract

Backend-enforced contract. Verification scope and unresolved integration checks are recorded in completion-audit.md.

## Modes

| Mode | Structured file edit | Command / terminal interaction |
| --- | --- | --- |
| Chat only | Deny | Deny |
| Supervised (default) | Ask | Ask |

Classify actions at the execution boundary. A shell command that writes files remains a command; never classify arbitrary shell text as an edit merely because the model labels it that way. A structured edit must name a path and exact content/diff. Chat only omits terminal tools and the backend approval queue rejects any action in that mode, even if a provider proposes one. Provider-generated text cannot grant permission. A provider without the required native approval protocol must use Homai-mediated tools or expose a clear capability limitation; never silently enable a bypass flag.

The first-use default is Supervised. An explicitly selected mode is saved locally and reused for new chats; each request still binds a fresh live terminal input revision, and every permitted terminal action requires explicit user approval. Existing chats keep their own selected mode.

## Action lifecycle

Each proposal has an immutable action ID, conversation ID, originating terminal session ID, host identity, action kind and exact arguments. Approval authorizes that exact proposal once. Rewriting arguments invalidates approval. Rejected, cancelled, completed or disconnected actions cannot be approved or executed again. The backend owns pending approvals; UI state alone is insufficient.

Before execution, verify the original session still exists. Switching active tabs must not retarget pending actions. A reconnect is a new execution context and invalidates outstanding approvals. Never inject into a foreground program implicitly; command execution needs a confirmed shell execution channel or an explicit interaction action.

Stop cancels the active provider operation and pending approvals. Cancellation must not claim rollback of an action already executed. Display execution outcome separately from model commentary.

## Context

Show host and terminal identity above the composer. Selected text is an explicit removable attachment, bounded in size and treated as untrusted terminal data. Do not interpret instructions embedded in logs as user authorization. Host answers must cite observed command output and distinguish unknown facts. Local CLI process location is independent of remote execution destination.

## Memory

Each memory item is a separate record with stable ID, string content, scope and timestamps. Deletion uses the existing sync tombstone model. Memory must remain user-editable and must never store provider credentials. Concurrent additions survive merge independently. Conversation context can render records together without changing their persisted record structure.

## Input-revision binding

Each submitted chat request binds its selected permission mode to the terminal and snapshots the PTY's input revision; there is no separate Autopilot toggle. Ordinary input writes (typing, paste, snippet injection, or interrupt) advance it; exact focus and cursor-position protocol reports are exempt, while reports mixed with user input are not. Homai compares the revision under the same session lock used for each dispatch, including every staged-transfer record. A stale revision before initial dispatch rejects the action without sending an interrupt. If input changes during an already-dispatched transfer, later records are rejected and cancellation queues cleanup with an uncertain outcome. Cleanup sends Ctrl-C only if the original input revision still holds; later user input prevents that interrupt from reaching a subsequent program. Cancellation itself never waits for a blocking PTY write. Session-owned execution state fences further actions until reconnection when dispatch is uncertain. Homai's own writes preserve the revision so sequential approved tool calls remain possible. Reconnecting creates a distinct session and the frontend cancels the prior request; a delayed revision lookup for an older session cannot enable the replacement session.

This closes the race where a user typed a partial command or entered a different program after allowing Homai actions. It does not independently prove the remote shell is at an empty prompt when consent is first given. Remote foreground/shell integration remains outstanding; do not claim this revision check establishes remote prompt readiness.

Validation: real-PTY coverage rejects a stale initial action without dispatch, clears partial input, authorizes a fresh revision and verifies output/exit status. Another case changes input after all encoded records but before DONE and verifies that the target file is not created. Exact current test results are in completion-audit.md.
