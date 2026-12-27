# Homai terminal chat UI

Status: implementation specification based on research; not yet built.

## Placement and entry

A collapsible, resizable panel beside the terminal preserves the active terminal viewport. The toolbar exposes a labeled Homai entry. Selecting terminal text offers “Ask Homai”; opening it attaches a snapshot, never a live mutable selection. Avoid intercepting normal shell input or mixing AI prompts into shell history. Closing an idle panel restores terminal focus.

## Panel composition

Header: Homai identity, originating host/session, new conversation, memory, settings, collapse. Provider/model and the three permission modes (Chat only, Supervised by default, Full access in red) remain visible near the composer. Main region: user messages, short technical responses, tool progress and action results. Footer: removable selection/context chips, multiline composer, send or stop.

Use direction auto for messages and input, isolate host names and commands as LTR, preserve code whitespace and allow horizontal scrolling within code blocks. Persian/Arabic introductions use همای. All colors follow theme variables. Keyboard navigation and accessible names apply to controls.

## State behavior

Each terminal has its own conversation state. Switching tabs restores that terminal's conversation; it does not move a running task. A restored conversation without its live session is readable, but execution requires a new explicitly bound context. Keep errors visible even when provider startup fails before the first message chunk.

Show waiting, streaming, awaiting approval, executing, cancelled and failed distinctly. Approval cards show exact command or diff, host and action type with approve/reject controls. Stop remains available during generation and tool execution. Dismissal and cancellation are distinct actions and their effects must be explicit.

## Context and memory

Selection attachments have preview, remove and source host/session. Bound attachment size and disclose truncation. Do not send the entire scrollback silently. Add an explicit attach-screen action for relevant visible terminal content. Distinguish remembered preferences from fresh observations of host state.

Memory manager lists independent records with scope, edit and delete. A new-memory action creates one record rather than rewriting an aggregate prompt. Do not infer consent to remember secrets from their presence in terminal output.

## Snippets

Generated scripts expose “Save as snippet” and open the existing snippet editor with a draft. Saving never executes the snippet. Preserve language, title and script content through the handoff.

## Validation scenarios

- Select Persian/Arabic output, attach it, switch tabs, return and submit; correct source remains visible.
- Approve an action after switching tabs; it executes only on the originating live session.
- Disconnect/reconnect while approval waits; old action becomes invalid.
- Fail provider authentication before streaming; show a useful error and allow retry.
- Close/reopen panel during generation; preserve task and expose stop.
- Edit/delete two independent memory records and sync concurrent additions from another device.
- Save a generated snippet and verify no command executes.

## Implemented response presentation

Assistant code fences render as bounded, horizontally scrollable LTR code blocks with an explicit Copy button. Prose keeps automatic text direction for Persian/Arabic. Rendering uses escaped React text; model output cannot add executable HTML. The same line-based fence parser supplies snippet drafts, preserving literal backticks inside shell commands, Unicode, indentation and final newlines. Incomplete fences are displayed as incomplete and do not offer snippet saving. Four Bun tests cover these boundaries.

Provider, model, permission mode and disabled upstream skills are saved local defaults for new chats. Changes to provider/model/mode do not change an existing chat's active choices. First use defaults to Supervised. Terminal bindings and input revisions are never restored from these preferences. Clipboard writes use the native wrapper with the browser fallback already used by the application.

Frontend production build and TypeScript validation passed. Visual desktop validation and the remaining Warp/social research are still outstanding; a successful build is not evidence of a verified final layout.


## Desktop layout correction

Native inspection of the isolated test app showed that always-expanded provider controls hid the composer below the fold. Provider/permission settings are now a disclosure with the current mode and Chat only/Actions enabled state in its summary. The empty-chat composer and Send button were then verified visible without scrolling. Longer conversations, approval cards, narrow-window behavior and real inference remain separate runtime checks.
