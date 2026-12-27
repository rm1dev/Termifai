# Homai research log

Scope update: Gemini CLI was removed at the user’s request. References to its implementation, OAuth checks or blockers below are historical.
Research date: 2026-11-09. Chronological evidence log. Later entries supersede historical implementation-status notes. Selected upstream skills are recorded below and in vendor/homai-skills provenance manifests.

## Warp: directly inspected official source

Source: https://docs.warp.dev/agents/ (page reports updated 2026-11-04).

The current documentation describes conversations beside a real terminal, command execution driven by observed output, approval controls and interactive diff review. It distinguishes its own agent from third-party CLI integration. Rules, skills and context are shared across surfaces. AI can be disabled in settings.

Implications for Homai (design decisions, not claims about Warp):

- Keep the terminal visible beside a collapsible conversation panel.
- Show the session and host receiving each action. Preserve that binding throughout approval and execution.
- Display command/edit proposals as explicit reviewable actions.
- Support cancellation and visible progress rather than a single opaque pending response.
- Keep provider choice and permission mode visible and independent.
- Make selection attachments inspectable and removable before submission.
- Preserve normal terminal use without requiring AI activation.

Useful discovered official follow-up sources, not yet reviewed:

- https://docs.warp.dev/agents/capabilities/agent-profiles-permissions/
- https://docs.warp.dev/agents/capabilities/skills/
- https://docs.warp.dev/agents/capabilities/codebase-context/

The older /agent-platform/agent/agent-permissions URL returned a not-found page; use the current navigation above.

## Evidence still required

Directly review social posts and issue discussions before drawing conclusions about user complaints. Search snippets and generated search summaries are insufficient evidence. Inspect upstream skill content and licenses before installing or recommending it. Provider CLI flags and approval semantics still require primary-source verification.

## Directly inspected user issue: SSH context failures

https://github.com/warpdotdev/warp/issues/12939

The reporter describes a custom provider working locally but failing when launched from an SSH tab, sometimes with a misleading quota error and sometimes with no rendered output. Their follow-up reports recovery after reconnecting a JumpServer-mediated SSH session. This is an individual report, not a verified general diagnosis; bot triage explicitly warns its analysis may be incorrect.

Homai acceptance cases derived from this report: disconnected/stale session produces an explicit session error; errors render even before a stream starts; switching tabs does not change action targets; provider settings work identically for local and SSH context; errors distinguish provider authentication, rate limits, and terminal lifecycle.

## Skill candidate discovered through browser

https://github.com/Jeffallan/claude-skills

Repository README reports 67 skills, dedicated reference directories, and MIT licensing. The visible current short commit is 078a25c. Candidate only: inspect DevOps, Kubernetes, Terraform and SRE skill contents plus full license and immutable revision before adoption. Do not install its unrelated workflow commands or assume Claude-specific instructions are portable unchanged.

## Skill content review: initial quality findings

Direct browser inspection:

- https://github.com/Jeffallan/claude-skills/blob/main/skills/devops-engineer/SKILL.md — metadata version 1.2.0, MIT; covers CI/CD, containers, IaC, rollout/rollback and incident references. Strong breadth and progressive reference loading. Quality concerns: example Dockerfile selects a user it does not create and relies on curl without installing it; CI example uses an unpinned action branch. Do not treat examples as executable defaults.
- https://github.com/Jeffallan/claude-skills/blob/main/skills/sre-engineer/SKILL.md — metadata version 1.1.0, MIT; SLOs, error budgets, golden signals and incident runbooks. Quality concerns: Python example calls urllib.request.quote (not the appropriate URL-encoding API); automatic restarts require careful action approval. Its slow-burn comment does not match the stated fraction of monthly budget.

Decision: both remain candidates rather than an endorsed default pack. Compare additional upstream collections before selecting. Preserve upstream files unchanged if adopted; Homai's application-level permission checks remain authoritative regardless of skill instructions. No skills were authored or installed during this review.

## Social research access limitation

Browser search located https://www.reddit.com/r/warpdotdev/comments/1nei3fw/how_to_make_warps_ui_more_minimal/ . Direct navigation returned Reddit's network-security block requiring login/token. Its comments were not accessible; do not treat search-generated summaries as validated user testimony. This does not block research through accessible discussions and issue reports.

## Alternative skill collection discovery

Directly inspected https://github.com/wshobson/agents/tree/main/plugins/kubernetes-operations . It separates agents and skills and includes both Claude and Codex plugin metadata. Visible directory history includes a recent correction of broken examples, which reinforces the need to inspect individual skills. Candidate domains in this repository include Kubernetes operations, CI/CD automation, cloud infrastructure, deployment validation, and observability. Individual contents, license, immutable revisions and references still need review before selection.

## Alternative skill content reviewed

https://github.com/wshobson/agents/blob/main/plugins/kubernetes-operations/skills/k8s-security-policies/SKILL.md

This skill includes concrete RBAC, network isolation, pod security, admission and service-mesh examples. It is narrower than the general DevOps skill and potentially useful as an optional domain pack. Review concerns: DNS policy assumes a namespace label rather than checking observed labels; the CNI troubleshooting command alone cannot establish network-policy support; broad secret-reader permissions must not be copied as a default. Validate cluster version, CNI, labels and intended principal before producing changes. No automatic adoption yet.

## Selection criteria

Choose a small set with complementary coverage rather than loading entire marketplaces. Require immutable source revision, license text, referenced assets present, no hidden executable installation, domain relevance, and reviewed examples. Skill text is context, never authorization. Route only relevant references into each request to preserve concise answers and context capacity. Preserve upstream attribution and allow users to disable each skill. Current candidates cover DevOps/SRE and Kubernetes; Terraform, observability, Linux diagnosis and CI/CD comparisons remain outstanding.

## Warp permission model: directly reviewed

https://docs.warp.dev/agents/capabilities/agent-profiles-permissions/

Profiles separate model choice, action categories and autonomy. The documentation distinguishes asking, allowing and agent decisions, and notes that diff decisions currently still ask unless explicitly allowed. Command allowlists can authorize mutating operations; denylists override ordinary autonomy, with documented task-level bypass behavior. Auto-approve has an explicit stop gesture.

Homai decision: implement the user's four modes explicitly rather than copying Warp's profile taxonomy. Do not infer safety from command-name regexes or model confidence. Show actual provider capability limitations. The execution-boundary contract is recorded in permission-contract.md; it is not yet an implementation.

## Warp conversation interaction: directly reviewed

https://docs.warp.dev/agents/local-agents/interacting-with-agents/

Conversations are session-bound, support follow-ups and explicit new threads, and provide a history panel with current-thread highlighting. The page describes context usage visibility, local conversation storage by default, optional cloud storage, and an explicit confirmation gesture when exiting running work.

Homai design applies session isolation, explicit new conversation, context attachments and a persistent stop control. Terminal key history stays independent from chat history. The detailed proposed behavior and validation scenarios are in ui-spec.md. These are implementation decisions, not claims that the UI is already functional.

## OpenAI-compatible transport source

Directly inspected official reference: https://developers.openai.com/api/reference/resources/chat . It defines POST /chat/completions, message roles, function tools and streamed chunks. Homai's compatibility transport will use this contract with a configurable server prefix. Core configuration now defaults to https://api.openai.com/v1, requires an explicit model and validates URL structure. HTTP remains available for local compatible servers. No HTTP generation request has been implemented or executed yet.

## HashiCorp-maintained Terraform skills

Direct browser review: https://github.com/hashicorp/agent-skills and https://github.com/hashicorp/agent-skills/blob/main/plugins/terraform/skills/terraform-style-guide/SKILL.md . Repository declares MPL-2.0, product-specific governance, supported-model documentation, and separate Terraform/Packer bundles. The style skill has active lifecycle metadata and addresses HCL organization, naming, input validation, lockfiles, secret handling and validation tools, referencing the official Terraform style guide. This is the preferred Terraform style candidate over generic marketplace guidance because the source is product-maintainer-owned and narrowly scoped.

Limitations: examples are illustrative partial resources, not deployment-ready modules; version recommendations must respect existing lockfiles and compatibility. The adjacent SECURITY.md is a required companion when packaging the skill. Inspect the full license and immutable revision before bundling. No upstream skill content has been rewritten.

## Initial packaged DevOps set

Directly reviewed monitoring-expert at https://github.com/Jeffallan/claude-skills/blob/main/skills/monitoring-expert/SKILL.md . It adds RED/USE methods, structured logs, metrics, tracing, profiling and capacity planning. Examples require validation: raw req.path labels can introduce high cardinality; tracing example omits a referenced import. Preserve source, but treat samples as starting points rather than executable production defaults.

Selected the complementary devops-engineer, sre-engineer and monitoring-expert directories from immutable revision 078a25cc5bfd8011459be7b91d004e900c1d02d3 under MIT, including referenced files and original license. HashiCorp remains the preferred Terraform source. The narrower wshobson security-policy skill remains optional rather than bundled because its cluster-dependent assumptions need more adaptation. All packaged files are unchanged upstream content with per-file SHA-256 provenance. This is an initial curated set, not a claim that a benchmark establishes universal superiority. Retrieval, user controls and evaluation are still required before the broader set is active in Homai.


## Direct social feedback and UX follow-up — 2026-11-09

Directly opened the original discussions in the browser, not just search summaries:

- [HN discussion, 2025-08-19](https://news.ycombinator.com/item?id=44953470): the author reports surprise at proactive AI context use. Comments describe objections to forced login and terminal behavior changes; another user praises SSH administration without browser switching. These are individual experiences, not representative prevalence or proof of every privacy allegation. Unsupported training-data claims in comments were not adopted as facts.
- [HN login discussion, 2024-11-26](https://news.ycombinator.com/item?id=42247583): commenters object to blocking a local shell behind authentication. A product response acknowledges the change. Treat historical complaints as design lessons, not evidence that current Warp still requires login.
- [Warp Active AI documentation](https://docs.warp.dev/agents/local-agents/active-ai/): confirms proactive recommendations use terminal/history context, documents opt-out toggles, distinguishes suggestion acceptance from generation, and describes secret redaction and cancellation. This supports explicit context controls; it does not establish what consent a particular user saw.
- [Warp #14128, opened 2026-07-22](https://github.com/warpdotdev/warp/issues/14128): reports focus routing to the input editor instead of the active interactive PTY. The report contains reproduction steps; bot analysis is explicitly unverified. Homai should return focus to xterm on panel close and avoid global interception of terminal typing.
- [Warp #14802, opened 2026-08-06](https://github.com/warpdotdev/warp/issues/14802): reports conversation loss after pane-to-tab dragging. The report remains an individual unresolved data-loss report; automated comments are not independent confirmation. Homai panel visibility must not delete a conversation, and layout changes must not imply deletion. Restart durability is a separate feature and is not yet claimed.

### Applied decisions and remaining verification

| Concern | Homai behavior | Evidence / remaining check |
| --- | --- | --- |
| Unexpected context upload | Inference starts on Send; selected text is visible/removable; composer discloses conversation, selected text, memory and action output use | Typed request construction and backend tool loop inspected; end-to-end request inspection still needed |
| AI obstructs terminal | Panel defaults closed; ordinary terminal use needs no provider login | AppShell state and separate provider settings inspected |
| Wrong typing surface | Opening chat focuses composer; closing panel focuses active xterm | Request-animation-frame focus effects implemented; desktop keyboard test pending |
| Layout loses chat | Chats remain mounted across tab/panel visibility changes | Stable tab-keyed React tree inspected; runtime switching test pending |
| Stale SSH target | Approval and execution bind session IDs; dead sessions are rejected | Real PTY tests pass; remote foreground/prompt integration outstanding |
| Opaque running actions | Proposed commands, approval state, bounded results and failures are shown | Window/request-scoped events implemented; visual review pending |

Research spans official behavior, direct social discussion, current issue reports, and three upstream skill collections. It does not establish a statistically ranked “best” skill set. Packaged skills remain unchanged upstream files; no new SKILL.md was authored. The four selected skills have relevant-topic loading and disable controls. Detailed reference retrieval and realistic DevOps evaluation remain outstanding.

## Topic-based reference retrieval implemented

Homai now embeds 21 upstream reference assets from the pinned Jeffallan directories, alongside the original main skill files. Topic matching ranks at most three skills and three references, with a 64 KiB total skill-context bound and no partial asset truncation. English keywords use word boundaries (for example, “slow” does not accidentally match “slo”); Persian terms route Docker, Prometheus and dashboard questions. Reference topics such as GitHub Actions can activate their parent skill even when a generic DevOps keyword is absent. Disabled skills cannot contribute references. The generic Terraform reference is deliberately not selected; HashiCorp's style/security pair remains the Terraform source.

These are application retrieval rules, not newly authored skills. Source assets and licenses remain unchanged. A checksum test validates every packaged file against its immutable provenance manifest. The chat's context manifest lists only skills and references actually appended to that request. Example snippets still need environment validation; routing and checksum tests do not prove the upstream examples are operationally correct. Chaos-engineering material is selected only by explicit chaos/game-day terms, and skill content never overrides action permissions.

## Four live response samples — 2026-11-09

The actual app context-preparation function now has routine role/selection tests and is shared with explicit live Codex evaluation. Four public hypothetical questions exercised the selected DevOps, SRE, Monitoring and HashiCorp Terraform assets. The answers were concise, technically correct within those scenarios, and did not execute or propose tools. The Docker question specifically challenged the build-dependency problem in an upstream illustrative example. [skill-evaluation.md](skill-evaluation.md) records observed responses, primary-source checks and reproduction commands. This is a bounded sample without a disabled-skill baseline or comparative benchmark; it does not establish universal superiority or prove skills caused the model's knowledge. Source files remain unchanged.
