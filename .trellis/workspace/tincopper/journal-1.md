# Journal - tincopper (Part 1)

> AI development session journal
> Started: 2026-11-03

---



## Session 1: Bootstrap project spec for Rust backend and React frontend
<!-- trellis-session: v=2 fp=7b92e75ba05970f2 -->

**Date**: 2026-11-03
**Task**: Bootstrap project spec for Rust backend and React frontend
**Branch**: `main`

### Summary

Filled .trellis/spec from empty templates: backend Rust best practices (9-chapter handbook aligned), frontend React best practices (Vercel + Callstack skills), and rewrote the Trellis-dogfood thinking guides into project-specific ones.

### Main Changes

- Backend spec: Cargo workspace boundaries, dependency direction, thiserror per layer with ErrorCategory, tracing fields and metric cardinality, workspace lints with clippy.toml test exemptions, measure-first performance and testing requirements
- Frontend spec: feature-first layout, composition patterns (compound components, state/actions/meta context), hook discipline, state classification, schema-first types, new performance-guidelines.md with waterfall and bundle rules
- Guides: replaced Trellis-product boilerplate (src/templates, docs-site, trellis update) with crate-boundary guidance and a config-event-to-snapshot observability boundary
- Fixed self-contradictions: Bytes is not Copy, cargo doc needs RUSTDOCFLAGS, missing_docs is per-crate, abstraction threshold unified to two consumers, archived serde_yaml removed from examples

### Git Commits

| Hash | Message |
|------|---------|
| `b0a41c9` | docs(spec): fill backend Rust guidelines from the Rust best-practices handbook |
| `5c7bfc8` | docs(spec): fill frontend React guidelines from the React best-practices skills |
| `53400f1` | chore(skills): link React best-practice skills for agent harnesses |
| `e09d0df` | docs(agents): add documentation rules for design and planning documents |
| `3e5ac35` | docs(task): record bootstrap spec scope and tighten gateway design doc |
| `bef010d` | docs(spec): rewrite thinking guides for this Rust workspace |
| `e9bdb8c` | docs(spec): drop the archived serde_yaml from backend examples |
| `dbc0a7f` | docs(task): refresh spec-context reasons now that backend spec is filled |

### Testing

- [OK] All 17 spec files: internal links and anchors resolve (0 issues), code fences balanced
- [OK] implement.jsonl / check.jsonl validated as JSON with refreshed spec-context reasons

### Status

[OK] **Completed**

### Next Steps

- 11-03-unified-gateway-analysis remains in planning; spec is now usable as its implementation context
- Frontend spec asserts React 19 / TanStack Query / Zustand / Tailwind without a requirement source; re-verify when a frontend task is created
- YAML crate is undecided; spec examples use a yaml:: placeholder until a maintained fork is pinned

## Session 2: Stage 0 config pipeline + Pingora verification, then stage-1 planning
<!-- trellis-session: v=2 fp=phase0-stage1 -->

**Date**: 2026-11-04
**Task**: 阶段 0：本地配置源骨架与 Pingora 能力验证
**Branch**: `main`

### Summary

Built the first real code in the workspace and closed the questions stage 0 was supposed to answer.
Delivered `gateway-core` (document model, source-scoped revision, digest, ArcSwap snapshot, status),
`gateway-config` (bounded `ConfigSource` contract, notify+SIGHUP local file source, scripted fake,
atomic last-known-good cache) and `gateway-server` (bootstrap parsing, debounce + max-wait +
single-flight + digest dedup pipeline, CLI). 127 tests, all five baseline gates green.

Verified Pingora `0.9.1` behaviour in a throwaway `poc/` workspace instead of guessing from docs. The
findings changed two design assumptions: filters that read the request body get no replay (the
upstream hangs), and the graceful "grace period" is a fixed sleep defaulting to 300 s. Also confirmed
`h2c` must be opted into explicitly, 1xx responses reach `upstream_response_filter`, and the upstream
connection pool is process-wide rather than per worker.

etcd stays deferred by decision: phase 1 uses the local file source, with the `ConfigSource` contract
kept etcd-compatible and a six-item re-verification checklist recorded for the later milestone.

### Changes

| Hash | Message |
|------|---------|
| `4961c24` | feat(config): add workspace skeleton, ConfigSource contract and local file source |
| `8987605` | chore(poc): add pingora 0.9.1 capability probes |
| `5180a28` | docs(task): record phase 0 capability report and local-first plan |
| `2debf13` | docs(spec): fold stage-0 facts into the backend specs |
| `f98eeb6` | docs: fix stale gateway-server module layout after stage 0 |
| `fe49536` | chore(task): archive stage 0 and plan stage 1 |

### Testing

- [OK] `cargo +nightly fmt --all -- --check`, clippy `-D warnings`, 127 tests, `cargo doc -D warnings`, `cargo deny check`
- [OK] Dependency boundaries: `gateway-core` has no protocol/source dependency; `gateway-config` has no `gateway-server`
- [OK] Real-file e2e: generation 1→2→3, invalid document keeps LKG (`error.category=Limit`), deleted file degrades, cache written atomically, SIGTERM drains
- [OK] Pingora probes replayable via `poc/scripts/run-probes.sh` (10 capabilities, source refs at 0.9.1)

### Status

[OK] **Completed** — stage 0 archived.

### Next Steps

- Stage 1 planned as parent `11-04-s1-mvp` (titles numbered 1, 1.1-1.4) with four children: `route-schema` → `http-data-plane` → (`gateway-plugins`, `gateway-ai-passthrough`)
- Decision recorded: stage 1 routes on vhost/path/route-level `provider`, never on the request body; bounded buffering + replay is a separate later design item
- Still open: `quick` semantics, first-phase provider list/SLA, whether a metrics exporter lands before stage 2

## Session 3: Stage-1 route schema shipped, HTTP data plane planned
<!-- trellis-session: v=2 fp=s1-1-archived-s1-2-planned -->

**Date**: 2026-11-04
**Task**: 1.1 路由 schema 扩展与四段校验（完成）→ 1.2 gateway-http 数据面骨架（规划）
**Branch**: `main`

### Summary

Delivered the stage-1 configuration model, then reviewed it against the backend spec before archiving:
the review found seven issues (an over-cap test file with `\n` escapes used to dodge the line-budget
gate, error messages quoting literals instead of the constants that enforce them, five test-only public
builders, a `config` re-export pointing at the wrong owner, a missing provider-kind test, a
non-`non_exhaustive` target enum, and a split that never became its own commit). All were fixed before
the commit; the split stayed in one commit by decision.

Fixed by structure rather than by patching: one `Bound` field enum replaced ten per-field accessors, an
omitted bootstrap bound became `Option` instead of a second copy of the defaults, error reasons became
`Cow<'static, str>` so limit numbers are formatted from the constants, and the three
`gateway-server` integration tests share `tests/support/mod.rs` (pipeline.rs 736 → 451 lines). The
new conventions were folded back into the backend spec.

Then planned `1.2 http-data-plane` from the `pingora 0.9.1` source rather than from docs: `h2c` is only
reachable through `ProxyServiceBuilder::server_options`, `RunArgs.shutdown_signal` is injectable (so a
`CancellationToken` can drive the real graceful path in-process), `background_service` is the seam for
the reload pipeline, and `ServerConf` has no `Clone` (construct once, then replace the `Arc`).

### Changes

| Hash | Message |
|------|---------|
| `4bfb513` | feat(config)!: route schema, four-stage validation and parse-time bounds |
| `477b782` | feat(gateway-http): Pingora HTTP data plane — carried the route-schema archive and the 1.2 planning artifacts |

### Testing

- [OK] Five baseline gates green; 206 tests (net zero: +1 provider-kind case, −1 test made redundant by the `Option` bootstrap defaults)
- [OK] File budget: touched files all ≤ 460 lines; remaining over-cap files are untouched backlog (`local.rs` 862, `reload.rs` 886, `cache.rs` 554)
- [OK] Dependency direction unchanged: `gateway-core` tree has no pingora/protocol/config-center crate
- [OK] `task.py validate` on the 1.2 context manifests: 10 implement + 7 check entries, all paths resolve

### Status

[OK] **1.1 completed and archived** (parent `11-04-s1-mvp` now 1/4). **1.2 planning complete, starting implementation.**

### Next Steps

- 1.2 implement steps 1-6 (crate skeleton → error/route/upstream/context/limits/filter), stopping at review gate A: pure logic unit-tested, no Pingora runtime needed
- Decisions to revisit: `CompiledRoute` deliberately not built in 1.2 (linear scan over typed routes, evidence-first); `h2c` proven by unit assertion plus a documented `curl --http2-prior-knowledge` run, since an H2 test client would add a dependency the PRD excludes
- `serve()` stays as the pipeline seam; production composes through `run()` → Pingora, gate B checks the two do not fork their logic


## Session 4: 1.2 HTTP data plane: Pingora hooks, destination seam, deadline ownership
<!-- trellis-session: v=2 fp=16db08fea30f78ec -->

**Date**: 2026-11-04
**Task**: 1.2 HTTP data plane: Pingora hooks, destination seam, deadline ownership
**Branch**: `main`

### Summary

Built gateway-http end to end (routing, one-shot destination decision, streaming passthrough, one error mapping, one structured log record) and re-assembled the process in gateway-server around Pingora's runtime and a single shutdown token. Ran an independent spec review of the result, then fixed five structural findings; one review claim (unbounded slow upload) was disproven by a test and replaced with the real defect: a caller that stopped sending was answered 504 upstream_timeout, now 408 request_timeout.

### Main Changes

- gateway-http: new crate, 13 modules each one boundary (context/error/filter/limits/proxy{-,failure,forward,record}/route/service/settings/upstream), docs-as-contract with five invariants
- Routing reads headers only and ranks host before prefix, then longest prefix, then document order; proven by an end-to-end test that the upstream sees the head before the first body byte
- One destination decision per request: a filter that owns the target kind records HttpContext::set_destination, otherwise the document upstream is used; provider targets with no front-end are refused (502 provider_unavailable), never guessed
- Deadline owned by HttpContext (expired/deadline_error) and enforced at all five blocking points, including filter stages via timeout_at and the request body stream; a stalled caller is now a 408 client fault
- gateway-server: server.rs assembles Pingora Server + reload background service + HTTP service + one token; server/shutdown.rs owns signals and RunArgs, so gateway-http stays a library that cannot hijack the process
- bootstrap: optional http section (listen, h2c, two drain windows, threads) with HttpSettings::resolve as the only owner of defaults and ranges
- TLS refused while no provider is compiled (noop_tls is a pass-through stub); upstream names resolve on Tokio's blocking pool; Connection tokens above 16 are a 400 instead of a half-removal; x-request-id must be printable ASCII
- spec: pingora-guidelines.md with verified 0.9.1 contracts, shutdown ownership in gateway-server, 408 for an unfinished body, 499/Cancelled as an outcome not a variant; deny.toml exceptions name their dependency chain

### Git Commits

| Hash | Message |
|------|---------|
| `477b782` | feat(gateway-http): Pingora HTTP data plane |

### Testing

- [OK] Five baseline gates green: fmt, clippy -D warnings, 353 tests (121 gateway-http, 52 gateway-server, 7 HTTP scenario binaries, doctests), cargo deny, doc with -D warnings
- [OK] Feature matrix and dependency direction clean: gateway-core tree has no pingora/gateway-http; gateway-http imports no gateway-ai/plugins and no tokio signal
- [OK] File budget: every new file <= 460 lines (hooks.rs split into hooks/record); the three over-cap files are untouched backlog
- [OK] Pre-commit lefthook gate passed on the work commit (fmt, check --all-targets, changed-crate tests + reverse deps)

### Status

[OK] **Completed**

### Next Steps

- 1.3 gateway-plugins: JWT / API key / rate limit as HttpFilter implementations; they get a budget-bounded chain and a typed rejection vocabulary, no response assembly
- 1.4 gateway-ai: resolve provider base_url into a Destination and inject credentials; needs the TLS provider task first, otherwise every https provider is refused by design
- Follow-ups recorded in research/review-fixes.md: resolution cache (DNS is per request), a fully stalled upload still ends as 504 (bounded but imprecise), reload.rs 886-line backlog


## Session 5: Workspace renamed to the product name (nico-*)
<!-- trellis-session: v=2 fp=a8d248186d5325cd -->

**Date**: 2026-11-04
**Task**: Workspace renamed to the product name (nico-*)
**Branch**: `main`

### Summary

The product is nico, but every identifier was prefixed with the category word gateway. Renamed the four crates to nico-core/nico-config/nico-http/nico-server, made the binary nico (package keeps the role name), and rewrote every living reference: imports, manifests, Cargo.lock, the spec naming table and tree, the dependency graph, CONTRIBUTING, active task documents and the PoC notes. Archived records and the journal keep the old names on purpose.

### Main Changes

- crates/gateway-* -> crates/nico-* (git recorded 96 renames); package nico-server keeps the role name while its only binary is nico, so the dependency graph reads nico-server -> nico-http -> nico-core and a role suffix is never doubled
- spec: naming table is nico-<domain>, the directory tree and dependency graph follow, and the one-binary rule names the product (nico) separately from the crate that builds it
- planned crates renamed in the plans rather than left as bait: nico-ai, nico-plugins, nico-config-etcd, nico-config-nacos
- SKIP_GATEWAY_HOOKS -> SKIP_NICO_HOOKS in both gate scripts and every doc that quotes the bypass; the test harness thread is nico-test-server
- pre-commit file budget: a pure rename is compared against the path it came from, so moving an oversized file reports a warning instead of failing as a new oversized file; the budget rule in the spec states the rename case
- not touched: archived task records and the journal (history), task directory slugs (they are record identifiers), and the domain word gateway in prose (it describes what the product does)

### Git Commits

| Hash | Message |
|------|---------|
| `a7faee3` | refactor!: rename the workspace to the product name (nico-*) |

### Testing

- [OK] Acceptance scan: no gateway-(core|config|http|server|ai|plugins) or gateway_* identifier remains in crates/, Cargo.toml, scripts/, CONTRIBUTING.md, .trellis/spec/, the active 11-03/11-04 task docs or poc/
- [OK] cargo metadata: packages nico-core/nico-config/nico-http/nico-server, exactly one bin named nico; cargo run -p nico-server -- --help prints usage: nico --bootstrap <path>
- [OK] Five baseline gates green after the rename (fmt, clippy -D warnings, 353 tests, deny, doc); feature matrix, dependency boundaries and the 500-line budget unchanged
- [OK] lefthook pre-commit ran on the commit: fmt, check --all-targets, tests for changed crates plus reverse dependencies, budget warnings only for the three pre-existing oversized files

### Status

[OK] **Completed**

### Next Steps

- 1.3 nico-plugins: JWT / API key / rate limit on the budget-bounded HttpFilter seam
- 1.4 nico-ai: resolve provider base_url into a Destination and inject credentials; the TLS provider task has to land first or every https provider is refused by design
- Refactor backlog recorded earlier still stands: reload.rs 886 lines, local.rs 862, cache.rs 554


## Session 6: s1-3 plugins: five-stage contract, kind-owned envelope, and gate C
<!-- trellis-session: v=2 fp=a05b9f910d8d60b0 -->

**Date**: 2026-11-05
**Task**: s1-3 plugins: five-stage contract, kind-owned envelope, and gate C
**Branch**: `main`

### Summary

Rebuilt the plugin system around one Plugin interface with five stages and two loading sources. nico-core owns only the document envelope, nico-plugins owns each kind config and factory, and nico-http drives global and per-route chains from one published HttpState. The data plane now runs the global chain before routing, supports buffered request bodies, carries Outcome::Respond through the single writer, and ignores the zero-byte buffers both Pingora body hooks produce while a chunked terminator is parsed. serve_with is the explicit assembly seam, and a test-only mock kind gates the four stage scenarios end to end.

### Main Changes

- nico-core: limits: became request: with an unbounded u32 max_body_bytes; plugin entries are an envelope (name/kind/enabled/buffers_body/error_response/config); is_secret_ref is the shared credential vocabulary; the three kind types left the kernel
- nico-http: Plugin/PluginContext/PluginFactory/PluginRegistry/PluginError contract; five-stage PluginChain under the request budget; HttpState publishes the snapshot with global and per-route chains, buffered routes and response rewrites in one store; framing headers are snapshotted/restored around the chain and are not writable by a plugin; on_response_body is synchronous; Respond is carried only from the request stage
- nico-plugins: jwt, api_key and rate_limit are Plugin implementations with their own config, factory and phase(); the rate-limit bucket table moved into the factory and survives reload by name+parameters; compile resolves kinds through the registry and refuses unknown ones at publication
- nico-server: serve_with takes the registry and serve is it with builtin_registry(); four integration targets (global, buffered, respond, streaming) drive a test-only mock kind registered nowhere in production; config/resources.yaml gained a buffered upload route and the documented local run exports UPLOAD_KEY
- spec and task records: pingora-guidelines gained the attribution table, hold-back mechanics and the zero-byte body-buffer rule; error-handling, logging and directory-structure describe the four response paths, authn attribution and the nico-plugins tree; deny.toml records RUSTSEC-2026-0441 (pin-utils unmaintained through pingora)

### Git Commits

| Hash | Message |
|------|---------|
| `a45c93e` | feat(plugins)!: five-stage plugin contract, a kind-owned envelope, and a registry |
| `e822900` | feat(plugins): five-stage hook driver and spec alignment |
| `4725afa` | feat(plugins): gate the five stages end to end and assemble the registry |

### Testing

- [OK] cargo test --workspace --all-features: 683 passed, 31 suites, 0 failed
- [OK] clippy --all-targets --all-features -D warnings, nightly fmt --check, doc with -D warnings and cargo deny check all clean; no-default-features and all-features both build (the workspace declares no features)
- [OK] the four new targets plus plugins_streaming ten consecutive runs; file budget only the pre-existing nico-config/src/cache.rs 554; nico-http tree has no nico-plugins or nico-ai
- [OK] lefthook pre-commit ran the full gate on 4725afa: fmt, check --all-targets, the workspace test suite and the file-budget check passed without bypass

### Status

[OK] **Completed**

### Next Steps

- 1.4 nico-ai: OpenAI provider, model mapping and SSE passthrough on the plugin-driven data plane
- parent task 11-04-s1-mvp is now 3/4; the TLS provider still gates every https provider


## Session 7: 1.4a 收口：三轮复审修复 + 两个需求缺口 + 归档
<!-- trellis-session: v=2 fp=8325e63363f07a1d -->

**Date**: 2026-11-07
**Task**: 1.4a 收口：三轮复审修复 + 两个需求缺口 + 归档
**Branch**: `main`

### Summary

对 1.4a 的全部改动做了规范符合性审查（6 个维度）、rust-review 安全审查（17 个 cluster）与文档/预算收尾：修掉 1 个 BLOCKER、10+ 个 MAJOR、6 个安全 TRUE_POSITIVE；随后又补上 PRD 里两条只有散文、勾选已过但未落实的要求（装配期能力/版本行、providers[].model_allowlist），最后归档任务。

### Main Changes

- 数据平面拥有内容编码：convert 路由移除调用方 accept-encoding、拒绝非 identity 的 content-encoding；路由与调用方都不能重新协商
- 诊断链：HttpError::internal 保留类型化 cause，UpstreamFailed/Internal 的 Display 插值 {source}（请求记录只打 Display，此前细节哪儿都没去）
- LlmRoute::converting() 取代 LlmMode，passthrough 不能再被要求解码；providers[].kind 变成形状校验的不透明 token，加 provider 不再改 nico-core
- 安全修复：SSE 扫描高水位（去二次方）、tool-call 上界与统一 wire token 界、nico_config::read_bounded（界由读强制、拒非普通文件）、hosts_match/host_key 单一定义、watch sink 背压、PluginContext::uri() 返回字节
- 需求缺口：装配期每 codec/adapter 一行 info（llm.capabilities + 有则 llm.version，provided method 默认 None）；model_allowlist 在 Exchange::prepare 按解析后的物理名强制，越界 403 model_not_allowed
- 文档与预算：cache.rs 拆分后全树无文件超 500 行；6 份 spec 与 PRD 的 R4/R6/验收清单同步；tests/exchange/main.rs 拆出 models.rs

### Git Commits

| Hash | Message |
|------|---------|
| `7aca80f` | fix(gateway): close the spec and security review of the LLM data plane |
| `5a454a1` | feat(llm): report capabilities and revision at assembly, and enforce the model allowlist |

### Testing

- [OK] cargo test --workspace --all-features：1132 passed / 47 suites
- [OK] cargo +nightly fmt --all --check、clippy --all-targets --all-features -D warnings、RUSTDOCFLAGS=-D warnings cargo doc、cargo deny check、--no-default-features 全绿
- [OK] 结构测试 tests/structure.rs 抓到本次文档举例里的 vendor 名（provider/route.rs、protocol.rs 属 VENDOR_FREE），已改中性拼写

### Status

[OK] **Completed**

### Next Steps

- 11-05-s1-4b：Anthropic / Responses / Gemini 的协议矩阵；ClientCodec::version 已就位，可直接报 anthropic-version 这类 wire 版本


## Session 8: 1.4b 步骤 7–9：Responses 与 Gemini 客户端 codec、矩阵收口与 spec
<!-- trellis-session: v=2 fp=141e101bd8ce71b3 -->

**Date**: 2026-11-08
**Task**: 1.4b 步骤 7–9：Responses 与 Gemini 客户端 codec、矩阵收口与 spec
**Branch**: `main`

### Summary

完成 1.4b 剩余三步。第 7 步：OpenAI Responses 客户端 codec（错误包络复用 openai_error，response.completed 推迟到 finish()）。第 8 步：Gemini generate_content 客户端 codec（从 RequestFacts::path 解析模型与操作，数据面改传 path_and_query；CALL_ID_PREFIX 移至 codec 模块）。第 9 步：16 行显式矩阵 + 每行能力交集断言 + 4 个原生 passthrough 对（gemini 拒绝原因为路由事实）、16 份 wire fixture（同一 canonical 对话四方言四方向）、registry 拼写锁定、llm_anthropic/llm_gemini 两条跨方言 e2e（钉住的请求行、SSE 折叠、403、passthrough 发布失败保 LKG）、四份 spec 与 resources.yaml 收口。e2e 顺带修复真漏洞：转换路由现在剥除调用方凭证的全部三种拼写（authorization/x-api-key/x-goog-api-key）。检查点 I 全绿：1626 tests / 55 suites，fmt/clippy/doc/deny/no-default-features/依赖边界/文件预算。

### Git Commits

| Hash | Message |
|------|---------|
| `a21a289` | feat(llm): add the OpenAI Responses client codec on the shared error envelope |
| `bf33085` | feat(llm): add the Gemini client codec on the request-target facts |
| `57a0130` | fix(gateway): drop the caller's credential in every client-protocol spelling |
| `27ed43a` | test(llm): close the protocol matrix with one conversation, two e2e routes and the specs |

### Status

[OK] **Completed**


## Session 9: 阶段 1 收官：MVP 伞任务与架构分析任务归档
<!-- trellis-session: v=2 fp=160d47bc1e10d3bf -->

**Date**: 2026-11-08
**Task**: 阶段 1 收官：MVP 伞任务与架构分析任务归档
**Branch**: `main`

### Summary

两个遗留任务收口并归档。11-04-s1-mvp（阶段 1 伞任务）：五个子任务（1.1 route-schema、1.2 http-data-plane、1.3 nico-plugins、1.4a nico-llm-model、1.4b nico-llm-protocols）全部交付归档，Cross-child 验收清单逐项核对后勾销——五基线 1626/55、nico-core/nico-config 依赖树无越界项、链路/热重载/矩阵 fixture/文档/日志字段均有测试证据，--no-default-features 可编译。11-03-unified-gateway-analysis：交付物（架构 design + 阶段 0 取证计划）已被阶段 1 消费，implement.md 的阶段 1 各项勾销并指向归档子任务；重试与 fallback 明确留为阶段 2 范围未交付；两个待决门（quick/QUIC 确认、第二期 provider 范围）保留在案，作为阶段 2 规划的前置。工作树干净。

### Git Commits

| Hash | Message |
|------|---------|
| `27ed43a` | test(llm): close the protocol matrix with one conversation, two e2e routes and the specs |

### Status

[OK] **Completed**


## Session 10: 阶段 2：可靠性核心落地与收口
<!-- trellis-session: v=2 fp=6cad93c050499903 -->

**Date**: 2026-11-09
**Task**: 阶段 2：可靠性核心落地与收口
**Branch**: `main`

### Summary

阶段 2 里程碑交付并收口：路由在响应未提交时可安全重试（canonical 重编码）、provider 级熔断（半开探测 + 跨 generation 继承）、显式 fallback 链（发布期编译、能力交集）、SharedServices 最小形态，以及 traffic/llm 两种 role 构建。实现落在 c43195b；本次收口补上验收清单缺的证据——同目标两次重试的上游请求体逐字节相同，勾销 PRD 验收项与 implement.md 检查点，写入各步落地记录并归档任务。

### Main Changes

- 重试：retry_budget（默认 1、上限 4）内先重试同一目标；canonical 只解码一次、逐目标重新编码；401 等非 retryable 立即应答
- 熔断：目标身份（provider + base_url + kind + 参数）级状态机，连续失败达阈值打开、冷却后单探测；跨 generation 只继承配置未变的目标
- fallback：routes[].fallback（上限 3）在发布期逐成员物化 endpoint/model_map/凭证、能力取交集；任一成员不可服务则整条路由拒绝发布并保 LKG
- SharedServices：进程级 breaker 表，Arc 进发布链路与快照；明确不是通用 Lifecycle Manager
- role：nico-server 的 llm/traffic feature；traffic 构建不编入 nico-llm，provider 路由发布失败而不是静默跳过
- 数据面：retry_admitted 单门 + FailureStage，64 KiB 重放边界与「发头即单行门」各只有一处判定；日志 llm.target/llm.attempt/llm.outcome/llm.circuit

### Git Commits

| Hash | Message |
|------|---------|
| `c43195b` | feat(llm): retry, circuit breaking, explicit fallback and the two role builds |

### Testing

- [OK] cargo test --workspace --all-features --locked：1699 passed / 57 suites（1 ignored）
- [OK] cargo +nightly fmt --all -- --check；clippy --workspace --all-targets --all-features -D warnings 无 issue；RUSTDOCFLAGS=-D warnings cargo doc；cargo deny check 四项全 ok
- [OK] feature 矩阵：--no-default-features、traffic、llm、--all-features 四种 cargo check 通过；role_traffic 3 passed
- [OK] llm_fallback e2e 七个场景：502→fallback（缓冲/流式）、熔断后连接数为 0、401 不 fallback、发头后不换源、>64 KiB 不重试、解析失败被走过；同目标两次重试的上游请求体逐字节相同
- [OK] cargo tree 深度 1 无越界项；全树 ≤500 行（最大 500）

### Status

[OK] **Completed**

### Next Steps

- 阶段 3：按真实需求扩展（新协议独立 crate/binary；第二个真实消费者出现后再下沉公共 trait）
- 阶段 2 留待后续里程碑：usage 归一化/计费、LLM token 限额、异构 Provider（语义待澄清）


## Session 11: 入站 TLS 收尾：rustls 终止落地并归档
<!-- trellis-session: v=2 fp=5d0599d0ea366e63 -->

**Date**: 2026-11-17
**Task**: 入站 TLS 收尾：rustls 终止落地并归档
**Branch**: `main`

### Summary

提交 11-17-inbound-tls 的交付（feat http TLS 终止 + spec 契约记录），归档任务到 archive/2026-11。发现并修复 cargo-deny wildcard 拒绝（nico-lb 缺 version）。下一任务 11-17-dual-listener（HTTP+HTTPS 双 listener）已完成 prd/design 规划，待写 implement.md 后 start。

### Git Commits

| Hash | Message |
|------|---------|
| `c35a379` | feat(http): terminate inbound TLS on http.listen with a startup-validated identity |

### Status

[OK] **Completed**


## Session 12: bootstrap 配置对齐 nginx：runtime / listeners[] / proxy.tls 落地并归档
<!-- trellis-session: v=2 fp=f6184128071a7b64 -->

**Date**: 2026-11-18
**Task**: bootstrap 配置对齐 nginx：runtime / listeners[] / proxy.tls 落地并归档
**Branch**: `main`

### Summary

按 nginx 的形状重排 bootstrap 配置：进程旋钮归 runtime，入站用 http.listeners[] 条目表达（条目带 tls 块即为 TLS 终止），出站信任根改名 proxy.tls，reload 管线旋钮归入 config_source。同时删除 http.tls 接管 http.listen 的旧语义，改为明文与 TLS 两个 listener 并存，x-forwarded-proto 由连接自身的 ssl_digest 判定。任务归档到 archive/2026-11。

### Main Changes

- nico-http：新增 `ServerSettings`（threads 1..=256、grace/shutdown 1..=300_000、shutdown ≥ grace，全部启动期校验）；`HttpSettings` 重造为 `listeners[]` + `h2c`；新增 `Listener::Plain/Tls`；`service()` 按条目分别 add_tcp / add_tls_with_settings；删除 `HttpSettings::inbound_tls` 与 `ProxyHttp::set_inbound_tls` 接管路径
- 传输判定：`hooks/request.rs` 的 `x-forwarded-proto` 改读 `session.digest().ssl_digest`，双 listener 下明文口与 TLS 口各自正确，客户端已给的 proto 不覆盖（单测构造 SslDigest 覆盖三分支）
- nico-server：新增 `bootstrap/runtime.rs`、`bootstrap/http/listener.rs`、`bootstrap/proxy.rs`；顶层 `tls` → `proxy.tls`（ca_file 仍为完整替换语义）；`debounce_ms`/`max_wait_ms`/`cache_dir`/`allow_bootstrap_cache`/`schema_bounds` 迁入 `config_source`，旧顶层裸字段成为未知字段被 deny_unknown_fields 拒绝；metrics 碰撞改按解析后的地址集合校验
- h2c 规则放宽：仅当全部 listener 都是 TLS 条目时拒绝 h2c；与 TLS 条目并存的明文条目仍可接受
- 文档与契约：`config/bootstrap.yaml`、`deploy/bootstrap.yaml`、`README` 当前限制、spec 三件（pingora-guidelines 签名与契约表、error-handling 错误矩阵字段路径、directory-structure 的 bootstrap/nico-http 文件树）同步；`research/option-b-analysis.md` 标注 superseded
- 依赖门禁：deny.toml 记录 `RUSTSEC-2026-0543` 的豁免理由（chrono 0.4 由 pingora-core 非可选引入、无修复版本、我们侧不接触其类型），pingora 升级时复核

### Git Commits

| Hash | Message |
|------|---------|
| `785fab0` | fix(deps): ignore the chrono advisory that pingora-core carries |
| `c8e998d` | feat(config): align the bootstrap file with nginx — runtime, listeners[], proxy.tls |
| `8ec1fd3` | docs(spec): record the listener list, the runtime knobs and the proxy trust-root contract |

### Testing

- [OK] cargo test --workspace --all-features：2012 个测试全绿；tls_inbound 新增双 listener 场景（明文口 http / TLS 口 https / 交叉连接无响应 / ALPN h2 保留）
- [OK] cargo +nightly fmt --all --check；cargo clippy --workspace --all-targets --all-features --locked -D warnings；cargo check（--all-features 与 --no-default-features）；RUSTDOCFLAGS=-D warnings cargo doc；cargo deny check 四项 ok —— 全绿
- [OK] 文件预算无超过 500 行的 .rs；cargo tree -p nico-http 未见 nico-llm 泄漏

### Status

[OK] **Completed**

### Next Steps

- resources.yaml 的 nginx 对齐审查（routes≈location / upstreams≈upstream / plugins≈模块），独立任务
- nginx 迁移映射文档 docs/nginx-migration.md
- 证书热加载、mTLS、SNI 多证书、metrics 监听 TLS —— 沿既有边界继续


## Session 13: 资源配置 nginx 对齐审查：19 项对应、9 个反例与后续边界
<!-- trellis-session: v=2 fp=6c655cbe4384b248 -->

**Date**: 2026-11-18
**Task**: 资源配置 nginx 对齐审查：19 项对应、9 个反例与后续边界
**Branch**: `main`

### Summary

按 nginx 官方文档与 nico 现行源码取证审查 resources.yaml：交付 research/findings.md 报告（19 项有条件对应、9 个可观察反例、6 项文档建议、3 项命名/消费核查、4 组能力缺口）。结论是保留平面结构与资源名称，优先修正文档与示例；同步记录 spec 评估与独立检查（限定 C5 的 nginx 1.28.0 前提）。产品代码、spec、README、示例零改动；829 项库测试复用，未做 nginx 差分。

### Main Changes

- 新增 .trellis/tasks/11-18-resources-nginx-review/ 全套规划与研究文档；随后归档至 archive/2026-11/

### Git Commits

| Hash | Message |
|------|---------|
| `e1c1fc3` | docs(config): review nginx resource semantics and migration gaps |

### Testing

- [OK] cargo test -p nico-core --lib（236）、-p nico-http -p nico-lb -p nico-plugins --lib（593）；task.py validate 通过；109 处源码锚点与 20 个 nginx 官方 URL 校验通过

### Status

[OK] **Completed**

### Next Steps

- 按报告 D1/D2 修正 config/resources.yaml 的 30000/120000 示例与全局身份措辞，再补 D3 策略矩阵；另列 provider timeout 消费核查


## Session 14: 审查结论落地：文档语义修正与无消费者字段收口
<!-- trellis-session: v=2 fp=171073e86ada49d3 -->

**Date**: 2026-11-20
**Task**: 审查结论落地：文档语义修正与无消费者字段收口
**Branch**: `main`

### Summary

把 nginx 资源审查的文档类建议落成代码库事实：README 与 config/resources.yaml 按 D1—D6 修正（总预算与路由超时的 clamp/拒绝之分、平面路由不靠顺序覆盖、listener 不参与选择、前缀不剥离、策略是否消费 weight、插件作用域与 enabled、限流桶键与跨路由共享、buffers_body 只扣 body、convert 非流式缓冲、api_key 显式 authorization 语义）。随后按方案 A 收口 providers[].timeout_ms：该字段被解析和范围校验却无运行时消费者，现从 schema 移除，改为发布期未知字段拒绝，并补解析期负例测试。

### Main Changes

- docs(config)：README 与 config/resources.yaml 语义修正；fix(config)：nico-core 删除 RawProvider/Provider.timeout_ms、validate 搬运、semantic 校验与访问器，document/tests/providers.rs 新增 parse_refuses_a_provider_level_timeout

### Git Commits

| Hash | Message |
|------|---------|
| `5373487` | docs(config): state the real limits, routing and plugin scope |
| `83ca9fc` | fix(config): refuse the provider-level timeout that no consumer served |

### Testing

- [OK] cargo test --workspace --all-features --locked：2010 passed / 2 ignored / 77 suites；fmt、clippy -D warnings、cargo doc -D warnings、--all-features 与 --no-default-features check、role_traffic 3 passed

### Status

[OK] **Completed**

### Next Steps

- G1—G4（rewrite/入口隔离、traffic 同请求 failover、共享限额与可信代理、通用缓冲与 header）等项目需要真实部署场景驱动；已发布但仅由调用链推出的 global auth→subject 限流可先用一个 E2E 钉住


## Session 15: nginx 迁移文档、全局限流 E2E 与 metrics 监听 TLS 终止
<!-- trellis-session: v=2 fp=06869f97c17a90ed -->

**Date**: 2026-11-20
**Task**: nginx 迁移文档、全局限流 E2E 与 metrics 监听 TLS 终止
**Branch**: `main`

### Summary

三件事按推荐顺序落地：先补 docs/nginx-migration.md 把上轮审查结论变成可操作的迁移对照与陷阱清单；再用一个新的 E2E 钉住全局 auth→subject 分桶与两个作用域的叠加计费；最后为 bootstrap 的 metrics 段加上可选 tls 块，让自报面与数据面共用同一份入站身份读取与 TlsSettings 构建。

### Main Changes

- docs/nginx-migration.md：三处结构差异、38 行逐项对应表、T1–T15 陷阱（host 不隔离入口、字节前缀、无 URI 替换、重复规则拒绝、策略/健康语义差、限流与 0 的方向、ttft 是每次读、realip 缺席）、无对应能力替代表、10 步检查清单与完整 nginx→nico 示例；README 末尾加入口。示例 YAML 用真实 Document::parse 校验通过（临时测试已删除），期间修正了 Host 带端口与必填节两处误导。
- 新增 crates/nico-server/tests/plugins_limit_global.rs：一个 server 四步——无凭证 401（全局认证先于路由）、同一 subject 跨三条路由共享全局桶、第二个 subject 在被拒路由上仍 200（证明按 subject 而非 peer 分桶）、global+route 两作用域叠加且用 plugin=route-quota / edge-quota 的拒绝顺序证明各自计费一次。
- metrics TLS：新增 bootstrap/inbound_tls.rs 承载 tls 块的解析与配对（resolve 收字段前缀，http.listeners[N].tls 与 metrics.tls 各报各的字段），删除 bootstrap/http/listener.rs；nico-http 把私有 tls_settings 变成 pub listener_tls(identity, ListenerAlpn)，数据面传 Http2Or1（行为不变）、自报面传 Http1，nico-server 不再直接使用任何 Pingora TLS 类型。
- metrics 装配：service() 可失败，有 tls 时 add_tls_with_settings、否则 add_tcp；server.rs 把构建失败并入 FAILURE_EXIT_CODE 出口并记录 metrics.tls；新增 E2E tests/metrics_tls.rs 钉住 TLS 抓取 /metrics 与 /health/ready、h2+h1 客户端协商到 http/1.1、明文探针拿不到任何 HTTP 响应，以及证书在 bootstrap 之后被删时的启动失败用例。
- 文档与 spec 同步：README（示例/要点/可观测性）、config/bootstrap.yaml、deploy/bootstrap.yaml（样例保持明文）、docs/nginx-migration.md；spec 四件（directory-structure 的 bootstrap 清单、logging-guidelines 的自报面契约、pingora-guidelines 的签名与 ALPN 表、error-handling 的启动错误字段）。
- 依赖：nico-http 增加 dev-dependency tokio-rustls（工作区已固定、已在依赖图中，Cargo.lock 只多一条边），用来用真实握手断言 ALPN，而不是对 set_alpn 的注释断言。

### Git Commits

| Hash | Message |
|------|---------|
| `712586a` | docs(config): map nginx onto nico's resources and name the behaviour changes |
| `1bc3e1c` | test(plugins): pin the global bucket's subject key and the layered scopes |
| `25c5df8` | feat(metrics): terminate TLS on the self-reporting listener |
| `0d44834` | docs(spec): record the shared inbound TLS builder and the metrics transport |

### Testing

- [OK] 本地完整 pre-push 闸门在本树通过：nightly fmt、clippy -D warnings（workspace/all-targets/all-features）、cargo test --workspace --all-features（2023 passed / 2 ignored）、doc -D warnings、feature matrix、cargo deny check；提交时 pre-commit 闸门 475s 通过。
- [OK] 定向：cargo test -p nico-server --test metrics_tls（1）、tls_inbound（2）、ops_surface（1）、metrics_startup（3）、deploy_config（3）；cargo test -p nico-http --lib（395，含两个真实 ALPN 握手测试）；bootstrap lib 测试 79。
- [OK] 变异验证：ListenerAlpn 两分支互换 → 两个握手测试失败；metrics 改回 add_tcp → E2E 在握手阶段失败；server.rs 失败分支返回 SUCCESS → 启动失败测试失败；用于证明新增测试不是空转。
- [OK] 独立 check agent 逐条核 AC1–AC6：发现并修掉两处问题（碰撞顺序测试原本用有效证书、无论顺序都会通过；E2E 头注释数字不符），修复后定向复跑与我本人复核均绿；遗留报告项：服务构建二次读失败的 ServiceBuildError 不带字段名/路径，与数据面一致。

### Status

[OK] **Completed**

### Next Steps

- 入站 TLS 仍无证书热加载、mTLS、SNI 多证书、同端口明文/TLS 自动识别；数据面与 metrics 同一套限制，需要时前面放代理。
- G1–G4（rewrite/入口隔离、traffic 同请求 failover、共享限额与可信代理、通用缓冲与 header）需要真实部署场景驱动。
- etcd 源的 TLS/认证凭据仍未暴露；DNS 每次请求只取首个解析结果、不展开多成员。


## Session 16: etcd 配置源 TLS 与认证:复查、加固与提交
<!-- trellis-session: v=2 fp=a373c58f3a1f340f -->

**Date**: 2026-11-21
**Task**: etcd 配置源 TLS 与认证:复查、加固与提交
**Branch**: `main`

### Summary

复查 11-20-etcd-source-tls-auth 的实现(门禁全绿、符合 backend spec),按评审结论加固:TLS fixture 上移到工作区根 fixtures/tls/(nico-http/nico-config-etcd 不再引用 nico-server 测试目录);bootstrap 与 source_build 的 TLS 材料读取经 read_bounded 且共用 MAX_TLS_MATERIAL_BYTES(1 MiB);env: 口令与 file: 同受 MAX_PASSWORD_BYTES 约束(收口 accepted);endpoints.rs 清理死分支。加固后 source_build/etcd.rs 超预算,按 foo.rs+foo/ 拆出 etcd/tests.rs。design/database-guidelines/directory-structure/quality-guidelines 同步。分三笔提交:feat(实现)、docs(spec)、test(llm 的 callsite 注册竞态修复,单独点名)。

### Git Commits

| Hash | Message |
|------|---------|
| `4033c08` | feat(config-source): reach etcd over TLS and authenticate |
| `a7573ac` | docs(spec): record the etcd source's transport, credentials and startup errors |
| `571a2bc` | test(llm): warm log callsites once before the capture tests race |

### Status

[OK] **Completed**


## Session 17: upstream 域名成员的 DNS 多成员展开
<!-- trellis-session: v=2 fp=1f97b6dec4c03419 -->

**Date**: 2026-11-21
**Task**: upstream 域名成员的 DNS 多成员展开
**Branch**: `main`

### Summary

新任务 11-21-dns-member-expansion:endpoint address 写域名时发布期解析一次、逐地址展开为池成员(逐地址健康/least_conn/failover),请求路径不再做域名查询。nico-http 新增 upstream/dns.rs(MemberResolver seam、Unresolved=Upstream / Collision=Client 两类拒绝,点名 endpoints 字段);pools.publish 接收展开视图,同 IP 跨发布精确继承健康;Reloader 携带 member_dns(with_member_dns 注入,镜像 with_llm),publish_candidate 与 start_from_cache 在 compile 计时窗口外 await 展开,失败分别 keep-LKG 与 NotReady。实现中发现本机 resolver 为 fake-ip(解析 *.invalid),真实 DNS 失败测试不可判定——这正是注入 seam 的原因。测试 26 个新增(展开 8/池继承 2/管线 2),变异抽查(跳过碰撞检查、丢 weight 继承)均被咬住。README/nginx-migration/directory-structure 同步。

### Git Commits

| Hash | Message |
|------|---------|
| `8f105cd` | feat(upstream): expand hostname members into per-address pool members |
| `c1c2126` | docs(spec): record the member DNS expansion in the nico-http upstream tree |

### Status

[OK] **Completed**


## Session 18: traffic 路由的 upstream 池(灰度分流)
<!-- trellis-session: v=2 fp=204e8e12ed301724 -->

**Date**: 2026-11-22
**Task**: traffic 路由的 upstream 池(灰度分流)
**Branch**: `main`

### Summary

新任务 11-21-route-upstream-pool:traffic 路由支持 upstreams 池(灰度/蓝绿)——llm 侧 provider 池自 model-lb 里程碑已有,traffic 侧此前只能指向单个 upstream。路由池按权重选 upstream(候选=仍有可用成员者,全灭走既有 502),upstream 成员池再选机器;PoolStrategy 增 ip_hash 粘性灰度,且 client 地址穿入 llm 池的 draw(nico_llm::route::select 本就是 nico-lb pickers 的再导出,两域共享同一选择契约);池轮转位置按 route id 跨 reload 继承。类型不与 llm Pool 共用(weight 语义相反:traffic 无 fallback 链,0 拒绝)。测试 20+ 新增(schema 10/池 5/E2E 1:真实 Pingora 双 origin 分流+剔除收敛),变异抽查(候选过滤/0 权重)被咬。README/nginx-migration/directory-structure 同步。

### Git Commits

| Hash | Message |
|------|---------|
| `81a2f33` | feat(routes): pool upstreams behind a traffic route for canary releases |
| `21dcb77` | docs(spec): name the route pool in the pool-ownership table |

### Status

[OK] **Completed**


## Session 19: 路由池成员数上界与 llm ip_hash 测试
<!-- trellis-session: v=2 fp=3c6099e9d28f7cdb -->

**Date**: 2026-11-22
**Task**: 路由池成员数上界与 llm ip_hash 测试
**Branch**: `main`

### Summary

小任务 11-22-pool-member-bound:核实发现 max_pool_members 本有强制(validate.rs::check_pool_counts),缺口只是上一个任务新增的 upstreams 池没被数进去;守卫扩展后两种池同受一界。补 llm 侧 ip_hash 粘性测试(client 穿线自此有测试钉住)。变异抽查(删守卫被咬)、全量门禁绿。config-nacos 按用户指示缓行。

### Git Commits

| Hash | Message |
|------|---------|
| `e2cee6b` | fix(routes): bound the upstream pool's members like a provider pool's |

### Status

[OK] **Completed**


## Session 20: traffic 同请求 failover(G2)
<!-- trellis-session: v=2 fp=5e8557250d926f04 -->

**Date**: 2026-11-22
**Task**: traffic 同请求 failover(G2)
**Branch**: `main`

### Summary

新任务 11-22-traffic-failover(nginx 审查 G2):traffic 路由的同请求 failover。研究发现重试门(hooks/重放事实/响应提交禁令)本就与路由种类无关,缺的只是 walk——classify_failed 只问 llm attempt。实现:TrafficWalk(context/walk.rs,粘住池抽取/已试集合/retry_budget 含首次)、门分流(may_replace_attempt 与 classify_failed 由两个 walk 各自回答)、UpstreamState::select_excluding(可用且未试)、schema 对 upstream 路由开放 retry_budget。失败分类是 traffic 自己的:连接失败/超时/头前断连改试下一个成员;upstream 5xx 透传不替换(照常计入健康 streak);响应已提交永不重试。实现中发现并修复隐藏缺陷:destination_still_describes_the_attempt 对 traffic 恒真,重试轮会复用 round 1 的死目标——修复后任一 walk 存在即目标属于尝试。E2E 4 项(死成员移交/默认预算即答/候选耗尽/5xx 不替换),变异抽查(删 walk 子句/删 tried 过滤)被咬。文件预算:context.rs 拆出 plugins.rs,pools.rs 把 Member/MembersView 归位 member.rs。

### Git Commits

| Hash | Message |
|------|---------|
| `14ca708` | feat(proxy): fail over to the next member within one traffic request |

### Status

[OK] **Completed**


## Session 21: traffic upstream 路由的 URI 前缀改写(G1)
<!-- trellis-session: v=2 fp=cdbcf84ec78f1e0e -->

**Date**: 2026-11-22
**Task**: traffic upstream 路由的 URI 前缀改写(G1)
**Branch**: `main`

### Summary

新任务 11-22-uri-rewrite(nginx 审查 G1 最小形状):routes[].rewrite_prefix 把已匹配的 path_prefix 替换为配置值,匹配仍读客户端原路径,改写发生在 upstream_request_filter 每轮从 ctx.path() 重算(set_raw_path 写回),failover 重试轮天然幂等;query/编码逐字节保留。字面前缀交换语义:空值会把 /api/items 变成 items(非 origin-form),剥离整个前缀写 /——E2E 暴露后修正 PRD/design。provider 路由拒绝(路径由适配器所有)。发布期校验字符集(禁 ?/#/空白/控制字符),转发期重组因此不会失败。测试:schema 6(含 Reply::Path 回显变体与 request_target 解析)、E2E 5(替换/query/深路径/剥离/无改写)。文件预算:semantic.rs 的 timeout 家族归位 semantic/budget.rs(476 行)。

### Git Commits

| Hash | Message |
|------|---------|
| `627438c` | feat(routes): rewrite the matched path prefix when forwarding upstream |

### Status

[OK] **Completed**


## Session 22: 可信代理与真实客户端地址(G3 子项)
<!-- trellis-session: v=2 fp=2e16260284964dcb -->

**Date**: 2026-11-22
**Task**: 可信代理与真实客户端地址(G3 子项)
**Branch**: `main`

### Summary

新任务 11-22-trusted-proxies(nginx 审查 G3 最自足子项):网关在 LB 后时一切按调用方键控的事实(限流桶/ip_hash 池/日志)塌缩到代理地址。http.trusted_proxies(CIDR 列表,缺省空=现行为):对端受信则 XFF 右起跳过受信代理取第一个不受信地址,全链受信取最左;对端不受信则 XFF 整体忽略——信任边界属于连接拓扑,不属于头内容,伪造 XFF 不能移动限流桶或粘性池。推导结果写回既有 client_ip,三个消费者原样读取;XFF 追加值改为推导后的地址(链式部署下一跳的客户端是本网关的结论)。CIDR 手写解析无新依赖。测试:trusted 单测 9 + settings resolve 校验 11 处 + E2E http_realip 2 项(受信 XFF 粘性/不受信伪造 16 次不动),变异(删信任检查)被咬。调试中给 harness 留下永久改进:wait_until_accepting 超时随 panic 输出捕获的服务端日志。

### Git Commits

| Hash | Message |
|------|---------|
| `4ca3e08` | feat(http): derive the real client address behind trusted proxies |

### Status

[OK] **Completed**


## Session 23: WASM 插件里程碑(wasmi 沙箱 + kind: wasm)
<!-- trellis-session: v=2 fp=92df13b95bb02b59 -->

**Date**: 2026-11-23
**Task**: WASM 插件里程碑(wasmi 沙箱 + kind: wasm)
**Branch**: `main`

### Summary

新任务 11-23-wasm-plugins:第三方插件以 WASM artifact 交付,无需重编译/重启。选型 wasmi(纯解释/确定性/fuel 计量/双重审计)——否决 wasmtime(JIT 编译期进请求路径,aiway 的 wasmtime+池化+拉取式宿主函数实证了其为热路径吞吐付出的复杂度)与 Extism(外包 ABI)。实现:nico-wasm 新 crate(发布期编译+每调用独立 store+fuel 入账;ABI 推送式字节进出,零长度=隐式 Continue,refuse 动作携带文档编译的 Rejection——模块决定是否、文档决定形状;无 WASI/时钟/网络);nico-plugins WasmFactory+full_registry(不带 wasm feature 时 kind:wasm 得到与拼错 kind 相同的发布拒绝);server serve() 改用 full_registry,feature 默认关。fixture 手写 .wat(wat crate 测试期编译,CI 保持纯 Rust)。E2E 3 项(refuse→403 plugin_refused/continue→透传/fuel 耗尽→500 进程存活);dependency_boundaries 钉住 core/http 零认知。踩坑记录:wasmi Instance 绑 store(实例化必须每调用重建);输出坐标与输入缓冲区重叠会读回输入(ABI 文档化非重叠规则)。

### Git Commits

| Hash | Message |
|------|---------|
| `e1de456` | feat(plugins): host WASM plugins in a wasmi sandbox behind kind: wasm |

### Status

[OK] **Completed**


## Session 24: WASM 里程碑 AC4 补证:混合链 E2E
<!-- trellis-session: v=2 fp=15f7aca2eb5d156f -->

**Date**: 2026-11-23
**Task**: WASM 里程碑 AC4 补证:混合链 E2E
**Branch**: `main`

### Summary

补证 11-23-wasm-plugins 的 AC4(混合链):新增 E2E two_wasm_instances_and_a_builtin_run_one_chain_in_document_order——jwt(authenticate 相位)+ 两个 WASM 实例(first continue/second refuse)同链按文档序执行;断言无凭据 401+www-authenticate(WASM 未越过 authenticate 相位)、有效凭据后 403+plugin_refused(文档序保持,拒绝携带 wasm kind 编译的展示)。新增 fixture 构建器 Plugin::wasm。WASM 里程碑六项 AC 全部有证据闭环。

### Git Commits

| Hash | Message |
|------|---------|
| `b4b0ea5` | chore: record journal |

### Status

[OK] **Completed**


## Session 25: 完成 G4 缓冲与 header 控制
<!-- trellis-session: v=2 fp=bf901d6f55f1877b -->

**Date**: 2026-11-25
**Task**: 完成 G4 缓冲与 header 控制
**Branch**: `feat/g4-buffering-headers`

### Summary

完成 G4 有界响应内存缓冲、路由级 proxy_set_header/proxy_del_header、Pingora request buffering 差异文档化，以及超 500 行 Rust 模块拆分。全量 workspace tests、clippy、fmt、rustdoc、cargo deny、feature matrix 与 G4 定向测试均通过。

### Git Commits

| Hash | Message |
|------|---------|
| `6ac2537` | feat(http): add bounded response buffering and route header controls |

### Status

[OK] **Completed**


## Session 26: 完成虚拟 key 与租户 token 预算
<!-- trellis-session: v=2 fp=3ab81e8462af813b -->

**Date**: 2026-11-26
**Task**: 完成虚拟 key 与租户 token 预算
**Branch**: `feat/virtual-key-tenant-quota`

### Summary

完成 API key tenant 映射、principal 与 tenant 分离的原子 identity、同 route tenant 共享 token budget、WASM 只读 tenant facts，以及双 virtual key 预算 E2E。全量 workspace tests、clippy、fmt、rustdoc、cargo deny、feature matrix 和 500 行预算检查均通过。

### Git Commits

| Hash | Message |
|------|---------|
| `4ebb025` | feat(auth): share token budgets across tenant keys |

### Status

[OK] **Completed**


## Session 27: 完成 reload.rs 拆分与 README 状态校正
<!-- trellis-session: v=2 fp=ced953c8310c75e2 -->

**Date**: 2026-11-26
**Task**: 完成 reload.rs 拆分与 README 状态校正
**Branch**: `feat/reload-split`

### Summary

完成 11-26-reload-split:把 Publication/ReloadLimits/ReloadSettings 三个 reloader 输入类型从 497 行的 reload.rs 移入新模块 reload/settings.rs,公开路径与行为不变,主文件回到 415 行;附带修正 README 中 resources.yaml 配置源的陈旧表述。任务已归档(分支 feat/reload-split 非 base,按惯例 --no-commit --skip-branch-validation)。

### Main Changes

- reload/settings.rs(111 行):三个类型带模块级文档;Publication/ReloadSettings 组装所需字段改 pub(super),crate 外不可见;ReloadSettings 新增 limits() 访问器,ReloadLimits 字段可见性未扩大
- reload.rs 497→415 行:mod settings + pub use 保持 nico_server::reload 公开路径;with_llm 先取 limits() 再解构其余字段(修复 partial move);消费循环改用 debounce()/max_wait() 访问器;模块文档 # Modules 补 settings 条目
- README.md:124 「当前仅本地文件」→「由配置源提供(local 文件或 etcd)」,消除与 etcd 章节的矛盾
## Session 28: 完成跨副本共享 token budget（etcd/Redis adapter）
<!-- trellis-session: v=2 fp=6e0210c9df7839fa -->

**Date**: 2026-11-27
**Task**: 完成跨副本共享 token budget（etcd/Redis adapter）
**Branch**: `feat/shared-token-budget`

### Summary

完成 11-26-shared-token-budget:BudgetStore 升级为公开 async domain contract(typed store error、幂等 charge id、wall-clock 窗口),本地 LRU 为默认;新 crate nico-quota-storage 承载后端 seam(原子 check/charge 语义、确定性 fake)与 etcd/Redis 两个 adapter——每次 admission/charge 都是服务端事务或脚本,绝不做客户端读改写;bootstrap 新增可选 quota_store section,共享后端必须声明 on_unavailable 策略;serve_with 构建失败即启动拒绝。多副本契约测试钉死承诺:两个独立 client 共享同一 tenant/subject 窗口,并发 charge 不丢增量,重试 charge 只计一次。任务已归档。

### Main Changes

- nico-http quota.rs:pub trait BudgetStore(async check/charge、SystemTime、CheckResult 与 BudgetStoreError 分离、Charge{id,input,output,at});HttpStateHandle::with_budget_store 注入入口;HttpError::BudgetStoreUnavailable→503 quota_store_unavailable(Internal,与 429 分离);InProcessBudgetStore 迁移新契约默认不变
- nico-quota-storage:seam 纯函数(apply_check/apply_charge、WindowRecord、64 条 charge id 有界历史、BackendError→into_domain)、fake 确定性后端(故障注入)、etcd compare-and-put Txn(8 次重试、JSON DTO、记录内 expiry)、redis Lua 脚本(CORRUPT 回复、TTL 刷新、ConnectionManager)、replica 多副本契约测试
- bootstrap quota_store section(省略=Local、etcd/redis 必带 on_unavailable fail-closed|fail-open、key_prefix/endpoints/TLS/auth 校验、feature 未编译拒绝);quota_build async 装配(一次性 runtime 握手,失败启动拒绝);password 引用 env:/file: 不 trim 不进日志

### Git Commits

| Hash | Message |
|------|---------|
| `fe9aea6` | refactor(server): split the reload settings into their own module |

### Testing

- [OK] cargo +nightly fmt --all -- --check、clippy --workspace --all-targets --all-features --locked -D warnings、cargo test --workspace --all-features --locked(PIPELINE_EXIT=0)、RUSTDOCFLAGS=-D warnings cargo doc、cargo deny check 全绿
- [OK] feature 矩阵 5 项通过:no-default-features / traffic check / role_traffic 测试(3 passed) / llm / all-features;行预算检查无输出(reload.rs 415、settings.rs 111);pre-commit 钩子 172 单测全绿
| `413d8da` | feat(quota): share token budgets across replicas through etcd or redis |

### Testing

- [OK] 全量 workspace tests --all-features(89 suites 全 ok)、fmt/clippy -D warnings/rustdoc -D warnings/cargo deny 四项全绿
- [OK] feature 矩阵 no-default/traffic/role_traffic(3 passed)/llm/all-features 全过;行预算无越界;nico-http 431、nico-server 151、quota-storage 20;依赖边界 nico-http 树无 etcd/redis

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;下一任务候选:跨副本共享 token budget(先定原子 check/charge 与故障语义)、TLS 证书热加载或 config-nacos(按部署场景二选一)
- push 待用户下令;fail-open 路径的 degraded 指标与 hook 策略接线(装配已返回 policy)可作后续小任务;README/docs 补 quota_store 配置文档


## Session 29: 完成 quota fail-open 策略接线与 degraded 指标
<!-- trellis-session: v=2 fp=ebdd48584b2f10b1 -->

**Date**: 2026-11-27
**Task**: 完成 quota fail-open 策略接线与 degraded 指标
**Branch**: `feat/quota-failopen-wiring`

### Summary

完成 11-27-quota-failopen-wiring:UnavailablePolicy 统一定义在 nico-http::quota(bootstrap re-export 同一 enum,消除双枚举漂移),HttpStateHandle 携带 policy 并与 store 同源传入 HttpContext,upstream_peer 按策略分支——fail-closed 保持 503 quota_store_unavailable,fail-open 放行并计数 quota_store_degraded_total{policy} 加 warn 日志;任何策略都不把存储故障渲染成 429。任务已归档。

### Main Changes

- nico-http:UnavailablePolicy{name(),Default=FailClosed}、HttpStateHandle.budget_policy、with_budget_store(store,policy)、HttpContext 传递、hook 分支+指标+warn 日志
- nico-server:quota_store.rs re-export domain enum(解析函数 pub(super));serve_with 消费 policy;README token budget 一节补 quota_store/on_unavailable 两值说明

### Git Commits

| Hash | Message |
|------|---------|
| `431e81f` | feat(quota): wire the stated on_unavailable policy into the request path |

### Testing

- [OK] fmt/clippy -D warnings(修 1 处 unreachable_pub)、全量 workspace tests 89 suites 全 ok、rustdoc -D warnings、cargo deny、行预算全绿;新增 3 条单测(failing store 折叠、policy 命名、handle 携带策略);http_canary 一次 E2E 抖动单独重跑与全量重跑均通过,非回归

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;README 完整 quota_store 配置示例可作后续文档任务;候选队列:TLS 证书热加载/config-nacos(按部署场景二选一)、上游主动健康检查、WASM artifact 签名


## Session 30: 完成上游主动健康检查
<!-- trellis-session: v=2 fp=3f9930e531a3a9e8 -->

**Date**: 2026-11-27
**Task**: 完成上游主动健康检查
**Branch**: `feat/active-health-check`

### Summary

完成 11-27-active-health-check:upstreams[].health_check 可选块(method/path/expect non_5xx|2xx/interval/timeout/no_traffic_interval/fall-rise 阈值,缺省关闭);主动状态机独立于被动 ejection(fall/rise 计数、单探测槽、CheckFingerprint 配置变更重置),成员可选性取交集;探测执行器复用 Pingora Connector/HttpPeer(同 TLS 信任根与 SNI),不带凭据/绕过插件/quota/请求日志;upstream-health BackgroundService 1s tick 遍历当前代;跨 500 行文件按边界拆分(validate/materialize、pools/state)。主动探测方案经 NGINX Plus/Envoy 官方语义对照修订(全成员周期探测而非只探测 ejected、独立 fall/rise),Pingora outbound client 能力验证通过后实施。

### Main Changes

- nico-core:HealthCheck/ProbeMethod/ExpectedStatus 模型与 RawHealthCheck schema,semantic 校验(interval/timeout 1..=600000、阈值 1..=100、path 字符集、deny_unknown_fields);validate.rs 518 行拆为 validate/main.rs 409 + materialize.rs 128
- nico-http:ActiveHealth 独立状态机(fall/rise/单槽/ResetFingerprint)、MemberState.available/admit 取 active/passive 交集、probe 执行器(judge 分类/Host 端口省略/due 槽位)、gateway_upstream_probe_total 指标与 fell/rose 日志;pools.rs 502 行拆为 pools.rs 239 + state/mod.rs 289
- nico-server:upstream-health BackgroundService(与 config-reload 同构,1s tick + per-member interval 遍历当前代,shutdown 取消);nico_http::run_health_pass 公开入口
- README:health_check 配置示例与主动检查事实行,指标表补 gateway_upstream_probe_total

### Git Commits

| Hash | Message |
|------|---------|
| `f651f12` | feat(upstream): add optional active health checks |

### Testing

- [OK] fmt/clippy -D warnings、全量 workspace tests 90 suites 全 ok、rustdoc -D warnings、cargo deny、feature 矩阵(no-default/traffic/role_traffic 3 passed)、行预算无越界
- [OK] 新增:8 条 schema 测试、10 条 active 状态机测试、26 条 probe 执行器测试;nico-core 261/nico-http 452/nico-server 188

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;E2E(mock upstream 零流量剔除/恢复全链路)为后续补强;候选队列:WASM artifact 签名、TLS 证书热加载/config-nacos(按部署场景)


## Session 31: 完成主动健康检查 E2E 补强
<!-- trellis-session: v=2 fp=c11580a6271a4509 -->

**Date**: 2026-11-27
**Task**: 完成主动健康检查 E2E 补强
**Branch**: `feat/health-check-e2e`

### Summary

完成 11-27-health-check-e2e:两个集成场景用生产装配对真实 mock origin 运行,零客户端请求即证明主动健康检查全链路——场景 1 驱动故障成员走完 fall 阈值(probe 计数上升、被动 ejection 计数保持零)、同地址复活后 rise 返回轮转(客户端流量再次到达两成员);场景 2 跨 reload 翻转 expect 读数(同一 404 在 2xx 下是 mismatch、在 non_5xx 下是 ok)。Resources builder 增 health_check 步骤,跨限文件按边界拆出 upstream_builders.rs。任务已归档。

### Main Changes

- upstream_health.rs 两场景:零流量剔除/恢复(probe_total result 标签断言 + MockUpstop/stop/start_at 同地址复活 + observation 验证 GET /health 与逻辑 Host)、expect 读数 reload 前后翻转
- harness:UpstreamEntry::with_health_check + Resources::health_check builder 步骤;resources.rs 520 行越界拆出 upstream_builders.rs(112 行)

### Git Commits

| Hash | Message |
|------|---------|
| `e93ebdf` | test(upstream): prove active health checks end to end without client traffic |

### Testing

- [OK] 全量 workspace tests 91 suites 全 ok(新增 1 suite/2 E2E)、E2E 定向 2 passed 5.56s、fmt/clippy -D warnings(修 4 处)、行预算无越界

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;候选队列:WASM artifact 签名、TLS 证书热加载/config-nacos(按部署场景二选一)


## Session 32: 完成 WASM artifact 签名与供应链治理
<!-- trellis-session: v=2 fp=5e2aa38688a3b013 -->

**Date**: 2026-11-28
**Task**: 完成 WASM artifact 签名与供应链治理
**Branch**: `feat/wasm-artifact-signing`

### Summary

完成 11-27-wasm-artifact-signing:kind:wasm 的 config 新增 sha256(摘要 pin)/signature(HMAC-SHA256)/key_ref(签名密钥 env:/file: 引用)三个可选字段;发布期按固定顺序验证(读取 artifact → sha256 → signature → 编译),摘要失败不读密钥;两个比较均用 subtle 常时时间;验证失败拒绝发布(LKG 保持)并点名 plugins[].config.<field>,绝不引用 artifact/密钥字节或计算摘要。README 补 wasm 节文档。任务已归档。

### Main Changes

- nico-plugins:wasm.rs 拆出 wasm/verify.rs(107 行)承载 supply_chain 与 parse_hex;WasmConfig 三新字段;credentials::materialize_all 读签名密钥(原始字节,不 trim);wasm.rs 317 行
- 测试:verify/tests.rs 11 条(匹配/篡改/错钥/摘要优先不读钥/key_ref 单独/hex 格式/SecretRef 形状/无字段全通过);http_wasm.rs 签名 E2E(合法签名服务+篡改摘要 reload 拒绝,LKG 保持);README wasm 节

### Git Commits

| Hash | Message |
|------|---------|
| `2bf7b7b` | feat(plugins): verify the wasm artifact's digest and signature at publication |

### Testing

- [OK] 全量 workspace tests 91 suites 全 ok、fmt/clippy -D warnings、行预算无越界;http_canary 单次抖动重跑通过(既有记录)

### Status

[OK] **Completed**

### Next Steps

- 任务 B:TLS 证书热加载;push 待用户下令


## Session 33: 完成 WASM artifact 签名与 TLS 证书热加载
<!-- trellis-session: v=2 fp=1fe33f21b7848881 -->

**Date**: 2026-11-29
**Task**: 完成 WASM artifact 签名与 TLS 证书热加载
**Branch**: `feat/tls-cert-hot-reload`

### Summary

目标两项任务全部交付。(1) 2bf7b7b WASM artifact 签名与供应链治理:plugins[].config 新增 sha256(摘要 pin)/signature(HMAC-SHA256)/key_ref(签名密钥引用),发布期按固定顺序验证(摘要先行,失败不读密钥),subtle 常时比较,任何失败拒绝发布(LKG 保持),错误绝不引用 artifact/密钥/摘要字节;wasm.rs 拆出 wasm/verify.rs;11 条单测 + E2E(合法签名 artifact 加载服务、篡改摘要后 LKG 保持服务)。(2) 93d3d3c TLS 证书热加载:tls 块可选 reload: true(数据面 listener 条目与 metrics 条目同语义,默认 false 字节兼容);StaticCertResolver 升级 DynamicCertResolver(ArcSwapOption 槽位,每次握手查询),CertReloader poll-and-digest(字节 digest 未变 NoChange、新有效身份 Swapped、读失败/不配对返回错误保留旧身份,下轮自动重试);nico-server 新 tls-cert-reload BackgroundService 1s tick 遍历启用身份;gateway_tls_cert_reload_total{listener,result} 指标与 info/warn 日志;E2E 证明 leaf A→leaf B 新握手呈新证书、中途写坏文件旧证书继续服务。两个任务均已归档。

### Main Changes

- WASM 签名:verify_supply_chain 固定顺序(sha256→signature)、parse_hex 拒大写/错长、key_ref 无 signature 拒绝、credential 物化复用;wasm.rs 311 + verify.rs 116;README 补 kind: wasm 节
- TLS 热加载:DynamicCertResolver(ArcSwapOption)、CertReloader.poll-digest、reload: bool schema(listener+metrics,缺省 false,非 bool 拒绝)、tls-cert-reload service、metrics listener reloader 传递、README 示例/事实行/指标表

### Git Commits

| Hash | Message |
|------|---------|
| `2bf7b7b` | feat(plugins): verify the wasm artifact's digest and signature at publication |
| `93d3d3c` | feat(tls): hot-reload inbound certificate identities |

### Testing

- [OK] 全量 workspace tests 92 suites 全 ok(新增 wasm 签名 11 条 + tls reload E2E)、fmt/clippy -D warnings、rustdoc -D warnings(修 2 处失效链接)、cargo deny、feature 矩阵、行预算全绿

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;SNI 多证书/mTLS/证书链信任根热加载为明确排除项(独立任务)


## Session 34: 完成会话粘性 M3
<!-- trellis-session: v=2 fp=45cd889eaf15f484 -->

**Date**: 2026-11-30
**Task**: 完成会话粘性 M3
**Branch**: `feat/session-affinity`

### Summary

完成 11-29-session-affinity:pool 级 sticky opt-in(upstream_sticky/providers_sticky + ttl 覆盖,1..=86400000 缺省 600s);affinity 域契约(AffinityTable async trait、BoundMember、sticky_key 认证身份优先→地址回退、domain-separated hash)独立于 BudgetStore;选择集成命中直选(受健康门约束)未命中走原策略后尽力 bind,失败请求不留亲缘;bootstrap session_store 独立配置节(per-type,on_unavailable 仅 fail-open——粘性是优化不是可用性边界,fail-closed 解析期拒绝);nico-quota-storage 新 affinity 模块(etcd/redis/fake);gateway_session_affinity_total 与 session_store_degraded_total 指标;跨 500 行拆分(context/stores、pool/sticky)。任务已归档。

### Main Changes

- nico-core:Pool/UpstreamPool sticky+sticky_ttl_ms 字段与访问器、semantic 校验、RawRoute 前缀字段;reference/tests/pool 545 行拆出 sticky.rs
- nico-http:affinity/mod.rs+local.rs(契约+进程内 LRU/TTL)、context.rs 505 行拆出 stores.rs、destination/select_member async 化、member_selectable/select_bound、指标与 fail-open
- nico-server:affinity_build.rs(选错即启动拒绝)、session_store.rs(per-type 解析,fail-closed 拒绝)、serve_with 与 quota 同一 runtime 构建
- nico-quota-storage:affinity/{etcd,redis,fake} adapters(GET/PUT+记录 expiry、GET/SET EX Redis TTL)

### Git Commits

| Hash | Message |
|------|---------|
| `3c56e6a` | feat(routes): add session stickiness to pooled member selection |

### Testing

- [OK] 全量 workspace tests 92 suites 全 ok(新增 affinity 5 条+sticky schema 2 条)、fmt/clippy -D warnings、rustdoc/cargo deny、feature 矩阵、行预算全绿

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;跨副本强一致(CAS)与显式粘性头为后续可选参数

## Session 35: SNI 多证书、双向 mTLS 与跨副本粘性 CAS
<!-- trellis-session: v=2 fp=sni-mtls-upstream-cas -->

**Date**: 2026-12-01
**Task**: 11-30-sni-mtls、11-30-mtls-client-auth、12-01-upstream-mtls、12-01-sticky-cas（四任务合一提交）
**Branch**: `main`

### Summary

一次会话完成四个 TLS/粘性任务。SNI 多证书:tls.sni 按握手主机名精确匹配(ASCII 小写归一,未命中回落默认证书,重复 host 拒绝),DynamicCertResolver 扩为 default ArcSwap + host HashMap,CertReloader 拆 inbound/reload.rs 并整批换装(一个 SHA-256 摘要覆盖全部文件,任一失败整批保持)。入站 mTLS:tls.client_ca_file 经 WebPkiClientVerifier 启用客户端证书验证(rustls ServerConfig.verifier 为 pub(super) 无换装途径,CA 启动期定型与 proxy.tls.ca_file 同语义);验证通过的证书成为 Identity{subject:指纹hex, source:"mtls"},request_filter 读 ssl_digest.cert_digest 注入,插件链之前 first-writer-wins;请求日志新增 authn.subject。上游 mTLS:upstreams[].tls.client_cert 文档层纯引用(ClientCertRef),发布期材料化(upstream_cert.rs,读文件+配对,失败拒绝发布 LKG 保持),HttpPeer.client_cert_key 挂载(connector 每握手动态构建),probe 同挂;出示证书随文档 reload/信任根重启级的口径写入 README;明文 upstream 配 tls 语义拒绝;core upstream.rs 504 超预算拆 upstream/health.rs。粘性 CAS:bind 改 first-writer-wins——etcd Txn create-only(version==0,失败即目标达成无重试)、Redis SET EX NX、进程内与 fake 同规则,契约文档单一定义;mock etcd 升级多键 KV+create-only txn(StoreState HashMap<key,History>、MockKv range 按请求 key、txn one-compare 校验外响亮拒绝),affinity 适配器从不可测变真实 gRPC 覆盖(双连接抢一 server 首绑获胜)。任务全部归档。

### Main Changes

- nico-core:Upstream.client_cert(ClientCertRef 纯引用)、semantic 明文+tls 拒绝、HealthCheck 词表拆 upstream/health.rs(504 行预算)
- nico-http:inbound/{sni,reload}.rs(SniCert/lookup_host、CertReloader 整批)、InboundTls.client_ca_file、tls/cert.rs(ClientCertMaterial::from_files 配对校验)、Selected/Resolved 携带 client_cert、build/probe 挂 CertKey、record 宏 authn.subject、affinity bind first-writer-wins+契约
- nico-server:bootstrap sni/client_ca 解析(重复 host/坏 CA 拒绝)、upstream_cert.rs 发布期材料化(publish+startup 两路)、bootstrap/tests 拆 sni.rs+client_ca.rs、request_filter mtls 身份注入
- nico-quota-storage:affinity/{etcd,redis,fake} first-writer-wins
- nico-config-etcd:mock server 多键 KV+txn(store.rs 重写、rpc.rs range/txn 实现)
- fixtures:client.pem/.key(test-root 签发)
- 测试基建:TlsOrigin::start_requiring_client_cert、Resources::tls_upstream_with_client_cert、TlsClient::connect_with_client_cert
- E2E 新套件:tls_sni(2 场景)、tls_mtls(3 场景)、tls_upstream 扩展(2 场景)、etcd_bootstrap CAS(1 场景)

### Git Commits

| Hash | Message |
|------|---------|
| `e40d800` | feat(tls+affinity): SNI multi-cert, mutual TLS both directions, first-writer-wins stickiness |

### Testing

- [OK] 全量 cargo test --workspace --all-features 零失败(fmt/clippy --all-features --all-targets、traffic role、文件预算全绿)
- [OK] 提交时 pre-commit gate 修两处:nightly/stable rustfmt imports 分组冲突(改用 cargo +nightly fmt)、pools/tests.rs 451→538 行超预算(拆 tests/inheritance.rs)
- [WARN] 全量并行 workspace 测试存在 flaky:三次观察到不同二进制(http_realip/upstream_health/http_g4)20s 端口探测超时,干净树复现,隔离全绿,根因未查

### Status

[OK] **Completed**

### Next Steps

- push 待用户下令;sticky-cas 归档变更在工作树待提交;后续候选:CRL/OCSP、mtls 授权插件、nacos 配置源(需依赖选型)、并行 flaky 根因
