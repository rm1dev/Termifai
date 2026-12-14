# Homai skill-backed response checks

Observed 2026-11-09. Four public, hypothetical questions were sent through installed Codex with the same `homai_context::prepare` function used by the application's chat endpoint. Native CLI tools and Homai execution tools were unavailable for these requests. No production host, private conversation, stored credential or user memory was included in these prompts.

The preparation function selects the unchanged pinned upstream assets, appends their context to Homai's shared instructions, preserves conversation order and places JSON-encoded memory in explicitly untrusted user context. Three routine tests cover the structural role boundary, input validation and actual loaded/disabled skill manifests. These are structural checks, not a claim that an LLM is immune to semantic prompt injection.

| Scenario | Actual selected source | Observed response | Assessment |
| --- | --- | --- | --- |
| Node.js multi-stage Dockerfile installs production dependencies before build | `devops-engineer` + `docker-patterns.md` | Three Persian lines: missing development build tools can break build; install all dependencies in the builder; use production-only dependencies in the final image | Correctly challenged a problematic illustrative upstream example instead of copying it. This agrees with [npm's omit behavior](https://docs.npmjs.com/cli/commands/npm-ci/) and [build tools in devDependencies](https://github.com/npm/cli/blob/latest/docs/lib/content/using-npm/scripts.md). |
| Availability SLO 99.9%, exactly 30 days | `sre-engineer` + `error-budget-policy.md` | Two Persian lines: `(1 − 0.999) × 30 × 24 × 60 = 43.2 minutes`, also 43 minutes 12 seconds | Correct arithmetic for the specified time-based example. This does not replace defining an actual service's SLI or measurement window. |
| Prometheus labels contain raw URLs and user IDs | `monitoring-expert` + `prometheus-metrics.md` | Three Persian lines: cardinality/resource risk; replace raw paths with fixed route templates; remove user-ID labels and use access-controlled logs/traces | Matches [Prometheus's guidance against unbounded labels](https://prometheus.io/docs/practices/naming/). The route example was explicitly described as a template, rather than actual per-user values. |
| Terraform `sensitive=true` and state encryption | HashiCorp `terraform-style-guide` + its security companion | Two Persian lines: redaction does not encrypt state; protect the backend with encryption/access controls, and consider supported ephemeral/write-only mechanisms | Matches [HashiCorp's sensitive-variable explanation](https://developer.hashicorp.com/terraform/tutorials/configuration-language/sensitive-variables). No claim that a secrets manager automatically removes all state exposure was made. |

The two explicit live tests passed in 8.65 seconds (Docker) and 23.00 seconds (three other requests). Every answer was short, in Persian, and proposed no tool calls. Content was manually assessed against the stated scenario and primary references; automatic assertions establish context selection, nonempty bounded responses and absence of tool proposals, not semantic correctness by themselves.

Reproduce using an authenticated Codex CLI; these commands consume provider usage and are ignored in routine runs:

```sh
cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai_codex::live_tests::skill_backed_docker_build_review -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml -p termifai --lib homai_codex::live_tests::skill_backed_sre_monitoring_and_terraform_reviews -- --ignored --nocapture
```

This is a small compatibility/quality sample. There was no blinded comparison, disabled-skill baseline, or statistical ranking of alternative packs. It does not prove that every future response is correct, that skills alone caused these answers, or that this set is universally best. The curation decision also rests on the source, licensing and content review in [research.md](research.md). All vendored skill files remain unchanged.

The intended native UI version of this evaluation could not run in this attempt: CUA returned `cgWindowNotFound` for the live isolated test process. A process sample showed a running event loop and the test app log recorded main-WebView load completion. The cause of the observation failure was not established; no native-window success is claimed here. Earlier native chat/action/selection tests remain separately scoped evidence in [completion-audit.md](completion-audit.md).
