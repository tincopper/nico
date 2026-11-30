# 设计：会话粘性（model-lb M3）

## 1. 状态模型与不变量

粘性是**键→成员的路由亲缘**，与既有的两类成员状态正交：被动 ejection（真实请求失败）与主动健康
检查（周期探测）决定成员**可不可选**，粘性决定**优先选谁**。成员可选性仍取全集交集：

```text
select = (active Healthy or 未启用) AND passive available/admit
         AND (sticky 绑定命中且该成员在候选集 → 直选；否则原策略)
```

| 不变量 | 违反时的失败模式 |
|---|---|
| 粘性只影响"选谁"，不改变健康/失败语义 | 绑定成员不健康仍被直选，绕过剔除 |
| 绑定键到 MemberId 全等身份 | 地址变化的机器继承旧绑定，流量打到不是同一台机器 |
| 绑定写回在成员选择成功后 | 失败/被拒的请求留下亲缘，下次继续打故障成员 |
| TTL 与成员身份是仅有的失效源（+表淘汰） | 手工解绑/隐式清零造成粘性抖动 |
| session_store 不可用 = 本请求不粘（fail-open） | 粘性故障升格为可用性故障（新增 503） |
| 键来自认证事实或连接地址，不来自请求头伪造 | 伪造 x-request-id/cookie 换取成员亲缘 |
| 单副本默认进程内表 | 强制外部 KV 使单副本部署复杂化 |
| 标签只取配置名 | 路由/成员基数随文档而定，不受请求影响 |

## 2. 分层与依赖方向

```text
nico-http
  └── affinity domain contract (AffinityTable trait, StickyKey, MemberId 引用)
       ↑ implemented by
nico-quota-storage（扩展：affinity 模块，复用既有 etcd/Redis 连接与 seam 结构）
       ↑ assembled by
nico-server
  └── bootstrap session_store 节 + HttpStateHandle 装配
```

`nico-http` 拥有粘性域契约与选择集成；`nico-quota-storage` 新增 `affinity` 模块（进程内 fake/真实
后端 adapter），**连接与 TLS/auth 装配直接复用** quota_store 已建立的 session/tls/auth 结构——但
配置节、键空间与生命周期独立。

## 3. 域契约

```rust
/// 一个粘性绑定：键 → 上次服务该键的成员。
#[async_trait]
pub trait AffinityTable: Send + Sync + fmt::Debug {
    /// 返回该键当前绑定的成员，过期/不存在 = None。
    async fn lookup(&self, key: &StickyKey) -> Result<Option<BoundMember>, AffinityStoreError>;
    /// 绑定或刷新该键到成员（TTL 由配置随调用传入）。
    async fn bind(&self, key: &StickyKey, member: &BoundMember, ttl: Duration)
        -> Result<(), AffinityStoreError>;
}

pub struct StickyKey { /* (route_id, kind-tag, quota identity | client addr) 的固定宽度 hash */ }
pub struct BoundMember { name: Arc<str>, address: Arc<str>, port: u16 }
```

- `BoundMember` 用 MemberId 的三字段（name/address/port），**不含 upstream 名**——表按
  `(route, key)` 分域，upstream 由路由的池决定。
- `StickyKey` 用与 `budget_key` 同族的 domain-separated hash；kind-tag 区分 route。
- 错误词表独立：`Unavailable / Unauthorized / Corrupt / Invalid`（无 Exceeded——粘性没有"超限"）。
- 进程内实现：`Mutex<LruCache<StickyKey, (BoundMember, Instant)>>` + TTL 判定（lookup 时惰性过期），
  上限沿用 DEFAULT_BUDGET_KEYS 量级。
- 共享后端：etcd（Txn CAS-free 的 put/get + TTL 记录内 expiry，同 quota seam 模式）与 Redis
  （GET/SET EX + Lua 判 expiry），记录为 JSON `{name, address, port, bound_at}`。

## 4. 选择集成（nico-http）

`RoutePoolState::select_excluding` 前插粘性步骤（数据流）：

```text
request → 提取 StickyKey（auth 身份优先，回退 client addr；都无 → 跳过粘性）
        → lookup(key)
             ├─ 命中且成员在当前代候选集且健康可选 → metric hit → 直选（admit 走正常路径）
             ├─ 命中但成员不在候选集/不可选 → metric miss → 原策略选择 → bind 新成员
             └─ 未命中/过期/后端错误 → metric miss/expired → 原策略选择 → bind
        → bind 失败（后端错误）仅计数 degraded，不影响请求结果（fail-open）
```

- `lookup` 在 `upstream_peer` 阶段（身份已定、路由已匹配）；`bind` 在同钩子内选择完成后。
- 绑定写回是**尽力而为**：后端错误不改变请求结果，只记 degraded。
- 配置形状（route 级）：

```yaml
routes:
  - id: api
    upstreams:                    # 现有 pool 形状不变（成员列表）
      - name: canary
        upstream: canary-backend
    upstream_sticky: true         # opt-in；route 级字段（池的前缀命名）
    # upstream_sticky_ttl_ms: 600000   # 可选覆盖，1..=86_400_000（一天）
    strategy: weighted_random     # 未命中时的兜底策略，保持不变
```

- `upstream_sticky: true` 在 `strategy` 缺省（weighted_random）时也合法：未命中/失效走加权抽样再
  绑定。provider pool 用 `providers_sticky` / `providers_sticky_ttl_ms` 同形状——两个字段名是因为
  raw 的 route 是平面结构，两个池不能共享一个无前缀的键。

## 5. 配置与装配

bootstrap 新节（与 quota_store 平级、同 per-type 模式）：

```yaml
session_store:
  type: etcd            # etcd | redis；缺省整段 = 进程内表
  key_prefix: nico/session
  on_unavailable: fail-open   # 必填；粘性只支持 fail-open，fail-closed 是配置错误
  timeout_ms: 250
  etcd: { endpoints: [...], tls: {...}, auth: {...} }
```

- `on_unavailable` 只接受 `fail-open`：粘性不是可用性边界，fail-closed 在这里是语义错误——解析期
  拒绝，避免部署方误以为粘性可以像 quota 一样硬闸。
- 缺省整段 = 进程内有界 LRU（单副本默认，零外部依赖）。
- TTL：route 级 `sticky_ttl_ms` 覆盖 > 全局缺省 600s；校验 `1..=86_400_000`。
- 装配：`HttpStateHandle::with_affinity_table(Arc<dyn AffinityTable>)` 新注入入口（与
  `with_budget_store` 同构）；缺省构造 = None，粘性关闭。

## 6. 可观测

- `gateway_session_affinity_total{route, result}`，result ∈ `hit`/`miss`/`expired`；bind 失败计数在
  `session_store_degraded_total{result="bind_failed"}`（与 lookup 不可用合并为一个 degraded 族）。
- fail-open 的 lookup 失败打 `warn`（限频不必要——计数已可告警），不新增 503。

## 7. 兼容与回滚

- 不写 `sticky`、不写 `session_store` 的文档逐字节兼容：选择路径零新分支、无表、无后台服务。
- 粘性不承诺跨副本强一致：共享表下竞态窗口内两副本可能短暂绑定不同成员，以先写入者为准的
  eventual 一致（文档写明；强一致需要 CAS，是后续参数）。
- 回滚：从文档删除 `sticky: true` 即回到原策略；session_store 键空间带 kind-tag，回滚后残留键
  由 TTL 自然过期，无数据迁移。

## 8. Testing

- 域契约：进程内/fake/adapter 三实现共享套件（绑定/命中/TTL 过期/成员消失/错误词表）。
- 选择集成：命中直选（跳过策略）、命中但成员被剔除→miss 重绑、无身份回退地址、Unix socket 不粘。
- 配置：sticky/session_store 读写、缺省、非法值、on_unavailable=fail-closed 拒绝。
- E2E：两成员 upstream + sticky，客户端（带认证）连续请求落同一成员；该成员被剔除后流量迁移且
  旧绑定失效；恢复后新绑定。
- 多副本：两个独立 HttpStateHandle 共享 fake 后端，A 绑定 B 命中。
- 全量 gates、feature 矩阵、依赖边界（nico-http 不引入外部客户端）、行预算。
