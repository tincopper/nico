# 跨副本粘性绑定 CAS — 设计

## 1. 不变量

- **绑定是会话建立的事实，不是负载重分配的指令**：一个键的活绑定属于第一个为它绑定成员的
  副本；后续副本看到"已有绑定"就放弃写入——这不是失败，是目标已达成。
- **失败语义不变**：CAS/NX 未命中（已有绑定）不是存储错误；只有不可达/损坏走
  `AffinityStoreError`。数据面 best-effort、fail-open、degraded 计数全部不动。
- **TTL 是唯一失效源**：绑定一旦建立，成员变更只经由 TTL 过期 → lookup miss → 重新 bind 的
  自然路径，不存在"后来的写覆盖前来的写"的第二失效源。
- **契约单一定义**：`AffinityTable` 的文档从"replacing any previous binding"改为
  first-writer-wins 的一致表述；进程内实现本就如此（Mutex 串行 + 已有即保留），只补文档。

## 2. 各后端实现

### 2.1 etcd（`affinity/etcd.rs`）

```
bind:
  Txn::new()
    .when(vec![Compare::version(key, Equal, 0)])     // 仅当键不存在
    .and_then(vec![TxnOp::put(key, bytes, None)])
  succeeded == false → Ok(())   // 已有绑定：目标达成，静默放弃
  succeeded == true  → Ok(())
```

- 与 quota seam 的 `txn_apply` 不同点：**不需要重试循环**。CAS 失败的含义是"绑定已存在"，
  正是想要的终态；再重试只会空转。
- 记录仍带 `bound_at`（etcd 无 TTL，lookup 惰性判定），不变。

### 2.2 Redis（`affinity/redis.rs`）

```
SET key value EX <ttl_seconds> NX
  nil 回复 = 已有绑定 = Ok(())
  OK        = 新绑定写入 = Ok(())
```

- 现有实现是 `SET EX`（无条件覆盖）；只加 `NX` 参数。
- TTL 数值沿用现有硬编码 600s（与 fake 的 DEFAULT_TTL 对齐——如现有实现一致则不动）。

### 2.3 进程内（`nico_http::InProcessAffinityTable`）

- 现状：`bind` 无条件 `put`（LRU 覆盖）。改为"已有活绑定则不覆盖"：lookup 逻辑复用（过期条目
  视为不存在，可覆盖）。
- 单 Mutex 下 lookup+bind 原子，与跨副本语义一致。

### 2.4 fake（`nico-quota-storage::FakeAffinityBackend`）

- 与进程内同规则，测试用。

## 3. 契约与观测

- `nico_http::AffinityTable::bind` 文档更新：first-writer-wins；"已有活绑定时静默保留"。
- 数据面（`forward.rs` 的 bind 写回）零改动：调用方不关心写入是否发生。
- 观测：写入被拒（已有绑定）目前无可观测点。**新增**计数在存储适配器内做会引入 metrics 依赖
  （quota-storage 无 metrics 依赖）——保持适配器纯净，观测留给数据面已有
  `gateway_session_affinity_total{result=hit}`：并发首请求只有一个副本的后续请求 hit，
  其他副本 miss，这本身就是可观测的获胜事实。不加新指标。

## 4. 文件落点

- `crates/nico-quota-storage/src/affinity/etcd.rs` — Txn create-only bind；
- `crates/nico-quota-storage/src/affinity/redis.rs` — `SET EX NX`；
- `crates/nico-quota-storage/src/affinity/fake.rs` — 同规则；
- `crates/nico-http/src/affinity/mod.rs` — 契约文档；
- `crates/nico-http/src/affinity/local.rs` — 已有活绑定不覆盖 + 契约一致；
- 各自测试。

## 5. 测试

- fake：双 bind 只保留首个；过期后可重绑。
- 进程内：同上（nico-http 既有 affinity 测试扩展）。
- etcd：mock client（既有 seam mock）验证 Txn create-only 条件存在、CAS 失败路径返回 Ok。
- Redis：fake/单元验证 NX 参数与 nil 回复路径。
- 数据面：既有粘性 E2E（session affinity 套件）不变全绿。
