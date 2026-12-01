# 跨副本粘性绑定 CAS

## Goal

共享后端的粘性绑定从 **last-write-wins** 升级为 **first-writer-wins**：同一调用方的并发首请求
（多副本同时处理）只有一个绑定获胜，消除"并发首请求各绑各的、会话在副本间抖动"的窗口。

## Background（仓库事实）

- 现状：`bind` 是无条件 put——etcd `client.put`、Redis `SET EX`（`nico-quota-storage/src/affinity/
  {etcd,redis}.rs`）。两个副本同时收到同一调用方的首请求时，各自策略选中的成员互相覆盖，
  会话的前几跳可能在副本间抖动，直到 TTL 内最后一次写胜出。
- **CAS 先例已就绪**：quota seam 的 `EtcdBudgetStore::txn_apply`（`Compare::version == 0` 创建、
  `Compare::value == previous` 更新、有限重试）就是同一适配器栈上的 compare-and-put 模式；
  Redis 有 `SET NX`（`EX NX`）原语。
- 数据面语义不变的前提：`AffinityTable::bind` 是 best-effort 写（fail-open，失败仅计 degraded）；
  本任务只改**谁获胜**，不改失败语义。
- 进程内实现（`InProcessAffinityTable`）单写者（Mutex 串行），天然 first-writer-wins，不动。
- 会话粘性既有契约（session-affinity 任务）：绑定是偏好不是命令、fail-open、TTL 唯一失效源。

## Requirements（草案，待审阅）

### R1 first-writer-wins 语义

- `bind` 仅在该键**尚无活绑定**时写入；已有绑定（无论绑定到哪个成员）保持不变。
- 刷新语义：TTL 内重复 `bind` 不改写已有绑定（成员不变时是幂等；成员变化说明上一绑定已失效，
  由 lookup 的 TTL 判定负责——此处不做 member 级覆盖）。
- 进程内实现语义对齐（本就如此），契约文档更新。

### R2 后端实现

- **etcd**：`Txn` + `Compare::version == 0`（create-only），CAS 失败 = 已有绑定 = 静默放弃
  （不是错误）。复用 quota seam 的 txn 模式；不需要重试循环——CAS 失败即目标达成（有绑定）。
- **Redis**：`SET key value EX ttl NX`——`NX` 失败（key 已存在）= 已有绑定 = 静默放弃。
- TTL：沿用现有（etcd 记录内 expiry / Redis `EX`），不变。

### R3 观测

- 新指标或现有指标扩展：绑定被拒绝（已有绑定）可观测——`gateway_session_affinity_total` 增加
  `result="kept"`（既有绑定保持）或者复用 bind 路径现有结构，具体在 design 定。

### R4 失败语义不变

- bind 失败仍是 best-effort：CAS/NX 的"已有绑定"不是失败；只有存储不可用/损坏才是失败。
- fail-open、degraded 计数、请求路径零改动（数据面调用 `bind` 的地方不感知获胜者变化）。

## Acceptance Criteria

- [ ] etcd：并发 bind 只有首个获胜（mock server 或 mock client 双写测试）。
- [ ] Redis：`SET NX EX` 语义（fake/集成）。
- [ ] 进程内实现与契约文档更新（first-writer-wins 一致表述）。
- [ ] 数据面既有粘性 E2E 全绿（行为不变性）。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- 显式粘性头/cookie（另一个可选项，不在此做）。
- 绑定的显式解绑 API。
- member 级绑定覆盖（迁移场景：成员失效由 lookup TTL/不可选自然处理）。

## Open Questions

（无。获胜规则由"绑定是会话建立事实，不是负载重分配指令"决定。）
