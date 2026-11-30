# 实施：会话粘性（model-lb M3）

## 阶段 1：配置 schema（nico-core）

- [ ] `RawUpstreamPoolMember`/`RawPoolMember` 侧：pool 条目新增 `sticky: Option<bool>` 与
      `sticky_ttl_ms: Option<u32>`（deny_unknown_fields；仅 pool 条目，单 upstream 写法不适用）。
- [ ] `Pool`/`UpstreamPool` 模型：`sticky: bool` + `sticky_ttl_ms: Option<u32>` + 访问器；
      semantic 校验 `sticky_ttl_ms ∈ 1..=86_400_000`。
- [ ] bootstrap：`session_store` 节（per-type etcd/redis、key_prefix、on_unavailable 仅 fail-open、
      timeout；缺省整段 = 进程内）；复用 quota_store 的解析结构与测试模式。
- [ ] schema 测试：sticky 读写/缺省/非法、ttl 范围、session_store 全形状与拒绝路径。

**检查点 A**：`cargo test -p nico-core --lib` 全绿。

## 阶段 2：affinity 域契约（nico-http）

- [ ] 新 `affinity.rs`：`StickyKey`（domain-separated hash，route+kind-tag+identity|addr）、
      `BoundMember`、`AffinityStoreError`（Unavailable/Unauthorized/Corrupt/Invalid）、
      `AffinityTable` async trait（lookup/bind）。
- [ ] 进程内实现 `InProcessAffinityTable`（LruCache + TTL 惰性过期 + 有界）。
- [ ] `HttpStateHandle::with_affinity_table` 注入入口；缺省 None = 粘性关闭。
- [ ] 契约测试：绑定/命中/过期/淘汰/错误折叠（复用 quota-storage fake 的模式）。

**检查点 B**：`cargo test -p nico-http --lib` 全绿；被动/主动既有测试零回归。

## 阶段 3：选择集成（nico-http）

- [ ] `select_excluding` 前插粘性步骤：StickyKey 提取（auth 身份→addr 回退）、lookup、命中直选
      （admit 走正常路径）、未命中走原策略、选择成功后 bind（尽力而为）。
- [ ] `gateway_session_affinity_total{route, result}`（hit/miss/expired）与
      `session_store_degraded_total`（fail-open 计数）。
- [ ] 集成测试：命中直选、成员被剔除→miss 重绑、无身份回退、Unix socket 不粘、fail-open。

**检查点 C**：`cargo test -p nico-http --lib` 全绿；IpHash/weighted 零回归。

## 阶段 4：session_store 装配与共享后端（nico-server + nico-quota-storage）

- [ ] `nico-quota-storage` 新 `affinity` 模块：etcd adapter（GET/PUT + 记录内 expiry，JSON 记录
      `{name, address, port, bound_at}`）、Redis adapter（GET/SET EX）、fake。
- [ ] 共享契约套件：三实现一致性（绑定/命中/TTL/错误词表/并发绑定以先写入者为准）。
- [ ] nico-server `build_affinity_table` 装配（复用 quota_build 的 TLS/auth/password 模式）；
      `serve_with` 注入 `HttpStateHandle`；pipeline-only `serve()` 保持进程内默认。
- [ ] `on_unavailable: fail-closed` 解析期拒绝（粘性只支持 fail-open）。
- [ ] 多副本测试：两个 HttpStateHandle 共享 fake 后端，A 绑定 B 命中；后端不可用 fail-open。

**检查点 D**：`cargo test -p nico-server --all-features --lib` 全绿；依赖边界无新增运行时栈。

## 阶段 5：E2E 与文档

- [ ] E2E：真实两成员 upstream + sticky + 认证身份键 → 连续请求落同一成员；成员剔除后流量迁移
      且绑定失效；恢复后重绑；session_store 停机时请求正常服务（fail-open）。
- [ ] README：pool 级 `sticky` 示例、键优先级、TTL、session_store 节、fail-open 语义、
      "粘性不承诺强一致"边界、指标行。
- [ ] 指标表补 `gateway_session_affinity_total` / `session_store_degraded_total`。

## 验证命令

```bash
cargo test -p nico-core --lib
cargo test -p nico-http --lib
cargo test -p nico-quota-storage --features fake --locked
cargo test -p nico-server --all-features --lib
cargo test --workspace --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo deny check
cargo check --workspace --no-default-features --locked
cargo check -p nico-server --no-default-features --features traffic --locked
cargo test -p nico-server --no-default-features --features traffic --test role_traffic --locked
find crates -name '*.rs' | xargs wc -l | awk '$1 > 500 && $NF != "total" {print}'
```

## Rollback points

- 阶段 1/2：schema 与契约缺省关闭，回滚不影响现有文档。
- 阶段 3/4：删 pool 的 `sticky: true` 即回到原策略；删 session_store 节回到进程内（多副本失去
  共享粘性但服务不中断）。
- 共享后端键空间带 kind-tag + TTL，回滚后残留键自然过期，无迁移。
