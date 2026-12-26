# Homai manual integration fixtures

These fixtures bind loopback only and never contact an external model or a saved SSH host. They are opt-in, separate from normal tests.

## OpenAI-compatible API

Run `bun tests/fixtures/homai-api.ts`. In the isolated app's Providers page, use `http://127.0.0.1:18761/v1`, model `homai-fixture`, no key. `HOMAI_E2E_COMMAND` proposes only a fixed `printf`; `HOMAI_E2E_EDIT` proposes only the fixed fixture file under `/tmp`; other prompts return Persian text and a small code block. The server logs event metadata rather than conversation contents. Permission decisions remain inside the app.

## SSH transport

Create an isolated dependency/key directory (the documented integration test currently expects this directory name):

```sh
mkdir -p /tmp/termifai-ssh-validation/remote
bun add --cwd /tmp/termifai-ssh-validation ssh2@1.17.0
ssh-keygen -t ed25519 -N '' -f /tmp/termifai-ssh-validation/host_key -q
ssh-keygen -t ed25519 -N '' -f /tmp/termifai-ssh-validation/client_key -q
HOMAI_SSH_FIXTURE_ROOT=/tmp/termifai-ssh-validation bun tests/fixtures/homai-ssh.ts
```

Do not regenerate over an existing key: use a fresh fixture directory or retain its existing keys. The server accepts only the generated client public key as user `homai`; signatures are verified. It writes a fixture-specific known_hosts file. The test uses the system SSH client with strict host-key checking, explicit identity, no user SSH config, and a real server-side Bun PTY. No system daemon or privileged port is needed.

In another shell:

```sh
HOMAI_SSH_FIXTURE_ROOT=/tmp/termifai-ssh-validation cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib pty_manager::tests::homai_executes_on_bound_ssh_server -- --ignored
```

The command checks a server-specific variable, remote working directory, OS name, exit status and filtered display output. It verifies SSH transport and host-bound PTY operations; it is not a test of a production SSH account, a real LLM's host analysis, or every remote shell/TUI. Stop the fixture with Ctrl-C when done.

API references reviewed in the browser: [ssh2 server](https://github.com/mscdex/ssh2), [Bun PTY subprocesses](https://bun.com/docs/runtime/child-process#terminal-pty).

An additional ignored test makes one actual Codex model request after the SSH probe. It checks that the model introduces itself as همای, retains the observed OS name, proposes no extra tools and keeps the Persian response short:

```sh
HOMAI_SSH_FIXTURE_ROOT=/tmp/termifai-ssh-validation cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib pty_manager::tests::homai_answers_in_persian_from_observed_ssh_host -- --ignored
```

This requires an authenticated Codex CLI and uses that account's model quota. It is excluded from routine test runs.

For native chat layout checks, send `HOMAI_E2E_LONG` to return 60 lines ending in `HOMAI_LONG_END`. Send `HOMAI_E2E_WAIT` to delay the loopback response by 15 seconds, allowing Stop to be exercised. These responses never contact an external model.

PowerShell transport tests require an official `pwsh` executable and make no model request. Point `HOMAI_TEST_PWSH` at that executable, then run:

```sh
HOMAI_TEST_PWSH=/path/to/pwsh cargo test --manifest-path src-tauri/Cargo.toml -p termifai-core homai_shell::powershell_tests -- --ignored
HOMAI_TEST_PWSH=/path/to/pwsh cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai_captures_real_powershell_pty -- --ignored
HOMAI_TEST_PWSH=/path/to/pwsh cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai_captures_powershell_pty_without_psreadline -- --ignored
```

The Unix PTY harness waits for the real prompt and character-input mode, answers cursor-position queries with a test-only ANSI screen parser, and verifies that exiting a child preserves the parent for another action. Unix PowerShell tests do not establish Windows ConPTY or Windows PowerShell 5.1 compatibility.
## Optional Fish transport check

Use an existing Fish executable or extract an official release in a temporary directory. No global installation or default-shell change is needed. This check makes no model request and disables Fish configuration loading.

```sh
HOMAI_TEST_FISH=/absolute/path/to/fish cargo test --manifest-path src-tauri/Cargo.toml -p termifai-core homai_shell::fish_tests -- --ignored --nocapture
HOMAI_TEST_FISH=/absolute/path/to/fish cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai_stages_long_commands_on_real_fish_pty -- --ignored --nocapture
```

The core process test covers consecutive child actions, nonzero exit capture, parent survival and literal Unicode file bytes. The application test exercises acknowledged staged transfer through a real interactive Fish PTY, including a long command, exit status and filtered display. Neither makes a model request.


Compatible API live identity check (one explicitly authorized real request, no commands):

```sh
HOMAI_TEST_API_URL=https://your-selected-server.example/v1 HOMAI_TEST_API_MODEL=your-model cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai::compatible_api_live_tests::configured_server_preserves_homai_identity -- --ignored --exact
```

Supply `HOMAI_TEST_API_KEY` through the process environment or a private secret-file runner when required; never paste the value into shell history or reports. The test checks Persian Homai identity and concise text through the production compatible transport. It is ignored by default, performs no tools, and does not validate native provider settings/keychain UI or cloud sync. No endpoint is selected automatically.

To check real API tools and rejected-tool continuation, select a model with tool support and run `homai::compatible_api_live_tests::configured_server_accepts_tools_and_rejection_result` with `--ignored --exact` and the same API environment variables. This makes two model requests on success, parses one fixed command proposal, never executes it, and sends a rejection result. `auto` routing may not return tools even when an explicit model does.

The loopback UI fixture also serves `/v1/models` with two explicit fixture IDs for testing model discovery and selection. These IDs/responses do not prove real upstream model access.

Installed CLI catalog checks (no prompt): `cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai_models::tests::installed_cli_catalogs -- --ignored --exact`. Real streaming checks require an explicitly selected authenticated provider: set `HOMAI_TEST_STREAM_PROVIDER` to `codex`, `claude`, `kiro`, `opencode` or `antigravity`, then run `homai_stream::tests::installed_cli_streams_incrementally` with `--ignored --exact`. Each selected run makes one model request and asserts an intermediate content snapshot shorter than the final answer. `homai_stream::tests::installed_cli_streaming_proposals_remain_validated` makes one separate proposal request; it parses the fixed proposal but never executes it.
