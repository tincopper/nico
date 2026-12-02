# 显式粘性头 — 实施清单

## 阶段 1：配置（nico-core）

- [ ] `raw.rs`/`route.rs`：`sticky_header` 字段 + 校验（仅 sticky 池、头名 token 非空）。
- [ ] 单元测试：schema 与两条拒绝。

## 阶段 2：数据面（nico-http）

- [ ] `route_pool.rs`：`RoutePoolState.sticky_header` + `sticky_header()` 访问器。
- [ ] `context.rs`：`capture_sticky_value`/`sticky_value`。
- [ ] `affinity/mod.rs`：`sticky_key(ctx, sticky_value)` 优先级（头 → 身份 → 地址，tag b'H'）。
- [ ] `forward.rs`/`request.rs`：读取 route 池的 sticky_header、capture、传递。
- [ ] 单元测试：优先级与回退。

## 阶段 3：E2E + README

- [ ] E2E：同 IP 不同头值落不同成员；无头走既有键序。
- [ ] README 配置样例与要点。

## 验收

- [ ] fmt/clippy/feature 矩阵/文件预算全绿
