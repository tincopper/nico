# 跨副本粘性绑定 CAS — 实施清单

## 阶段 1：契约与进程内（nico-http）

- [ ] `affinity/mod.rs`：`bind` 契约文档改 first-writer-wins。
- [ ] `affinity/local.rs`：已有活绑定不覆盖；过期条目可重绑。
- [ ] 单元测试：双 bind 保首个、过期后重绑。

## 阶段 2：共享后端（nico-quota-storage）

- [ ] `affinity/fake.rs`：同规则 + 测试。
- [ ] `affinity/etcd.rs`：Txn create-only（`Compare::version == 0`），失败即 Ok。
- [ ] `affinity/redis.rs`：`SET EX NX`，nil 回复即 Ok。
- [ ] etcd mock client 测试：Txn 条件、CAS 失败路径。

## 阶段 3：验证

- [ ] 既有粘性 E2E 全绿（行为不变性）。
- [ ] 质量门：fmt/clippy/feature 矩阵/文件预算。
