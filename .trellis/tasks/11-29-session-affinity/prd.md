# 会话粘性（model-lb M3）

## Goal

为 provider pool 与 upstream pool 的成员选择实现**会话粘性**：带会话标识的请求在 TTL 内绑定到上次
服务它的成员，降低成员增删与加权抽样带来的抖动。M3 门槛（多副本部署 + 可共享外部存储）已由共享
token budget 任务（`nico-quota-storage`，etcd/Redis adapter + `BudgetStore` 域接口）交付，前置满足。

## Background

- model-lb R9 只留门：粘性需要多副本一致视图，"单进程 LRU 在多副本下变成每个副本各自粘性，比不做
  更糟"。共享 token budget 已交付统一配额领域接口与 etcd/Redis 双 adapter——但那是**计数器**语义，
  粘性需要的是**键→成员映射**语义；不能直接复用 BudgetStore 接口，需要独立的粘性表接口。
- 现有粘性形态：`PoolStrategy::IpHash`（调用方地址会合哈希）是无状态粘性——成员增删只迁移 1/n 键，
  但它绑定的是**地址**而非显式会话，且无 TTL/解绑语义。
- 请求侧已有会话键候选：auth 身份（`HttpContext::identity()` 的 subject/tenant，first-writer-wins）、
  `x-request-id` trace id（仅日志相关性，可伪造/短生命周期）。
- 成员身份：`(upstream, name, address, port)` 全等继承（MemberId），DNS 展开是发布期事实——粘性
  绑定必须键到 MemberId，成员消失时绑定自然失效。
- `quota_store` 配置节已建立"进程级共享存储后端 + 显式故障策略"的形状，粘性表可复用同一装配模式，
  但存储键空间/记录形状独立。

## Requirements（草案，待审阅确认）

### R1 粘性键（已定）

- 键优先级固定：认证身份优先——有 tenant 时 `(tenant, subject)`，否则 `subject`；无身份的请求回退
  到调用方地址（与 ip_hash 同规则，受信代理推导后的真实地址）；两者都没有（Unix socket peer）
  不粘，走原策略。
- 不引入显式粘性头/cookie：会话标识来自网关已有的认证事实，伪造键不能换取成员亲缘性。

### R2 粘性表与独立 session_store 配置节（已定）

- `AffinityTable` 域接口：`lookup(key) -> Option<MemberId>` / `bind(key, member_id, now)`；
- 进程内实现（bounded LRU + TTL，单副本默认）与共享后端实现（复用 quota-storage 的 etcd/Redis
  adapter 模式，TTL 过期即解绑）；
- **bootstrap 新增独立的 `session_store` 配置节**（不复用 `quota_store`）：两者的键空间、记录
  形状、TTL 语义与故障影响完全不同（quota 是计数边界、session 是路由亲缘），独立节点让部署方
  可以把两者放到不同集群、独立调 TTL 与故障策略；节点形状沿用 quota_store 的 per-type 模式
  （缺省 = 进程内表；etcd/redis 后端 + 必填 `on_unavailable`）；
- TTL：全局缺省 10 分钟（600s），可按 pool 覆盖；过期/成员消失 = 未绑定，走正常策略选择。

### R3 选择语义

- 配置 opt-in：pool 级 `sticky: true`（最小形状；TTL 覆盖若需要是后续参数，先不做）；
- 有有效绑定且成员在当前代候选集中 → 直选该成员（仍受被动/主动健康判定约束：不健康成员不粘）；
- 无绑定/失效/成员不在候选集 → 按池原策略选成员并**绑定**；
- 粘性不改变失败语义：绑定成员失败照常走 retry/fallback/健康剔除，绑定随之失效。
- **适用范围：provider pool 与 upstream pool 都支持**（IpHash 已在两侧存在，粘性是对它的
  显式会话版补充）。

### R4 可观测与故障

- 绑定命中/未命中计数（`gateway_session_affinity_total{route, result}`，result ∈ hit/miss/expired，
  标签只取配置名）；session_store 不可用时固定 **fail-open**（本请求不粘、走原策略、计数
  degraded 样本），不引入新的 503——粘性是优化，不是可用性边界。
- 粘性不承诺严格一致性：多副本下以共享表为准，竞态窗口内允许短暂不一致（文档写明）。

## Acceptance Criteria（草案）

- schema：pool `sticky: true` 读写与缺省关闭；`session_store` 节解析（缺省 = 进程内、etcd/redis
  per-type、on_unavailable 必填、非法拒绝）。
- 单副本进程内：绑定→命中→TTL 过期→重绑；成员从候选集消失→绑定失效→重选；
- 单副本：绑定→命中→TTL 过期→重绑；成员从候选集消失→绑定失效→重选；
- 多副本（fake backend）：副本 A 绑定、副本 B 命中同一成员；
- session_store 不可用 fail-open：请求正常服务且不粘，degraded 计数；
- IpHash/weighted 行为零回归；全树 ≤500 行、五条基线、feature 矩阵全绿。

## Key Decisions（用户已确认）

- 粘性键：认证身份优先（tenant, subject），无身份回退调用方地址；不引入粘性头/cookie。
- 存储：**bootstrap 新增独立 `session_store` 配置节**（不复用 quota_store），per-type 形状沿用
  quota_store 模式；单副本默认进程内表。
- TTL：全局缺省 10 分钟（600s），按 pool 可覆盖。
- 适用范围：provider pool 与 upstream pool 都支持。
