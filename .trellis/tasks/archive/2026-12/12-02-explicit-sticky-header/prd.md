# 显式粘性头

## Goal

粘性池支持显式会话标识头：`upstream_pool` 级 `sticky_header` 可选配置。请求携带该头时，其值
作为粘性键的最高优先来源（先于认证身份/客户端地址），使无认证部署也能按调用方自带的会话
标识精确控制成员归属。

## Background（仓库事实）

- 粘性键现状（`affinity::sticky_key`）：认证身份（tenant+subject）优先 → 客户端地址回退 →
  Unix socket 无键。设计当时的排除项："不引入显式粘性头——伪造键不能换取成员亲缘性"。
- **本任务重新引入但收窄风险**：头名由部署方配置（不是固定头），伪造键只影响伪造者自己的
  成员归属——与无认证部署里"伪造 XFF 换地址键"同级的风险，由部署方权衡。
- 配置位置：`RawPoolMember`（`upstream_pool` 块）已有 `sticky`/`sticky_ttl_ms`，`sticky_header`
  与其并排；数据面 `RoutePoolState` 已携带 `sticky`/`sticky_ttl_ms`，加一字段即可。
- `sticky_key` 需要读取头的值——`HttpContext` 需携带该头值（`capture_client_host` 有先例）或
  从 route 的绑定配置传入。

## Requirements（草案，待审阅）

### R1 配置

- `upstream_pool.sticky_header: <名字>` 可选；**仅在 `sticky: true` 的池合法**（没有粘性就
  没有键，写了是配置错误）。
- 头名校验：合法 HTTP 头名字符（token 规则）、非空；与既有 trusted_proxies 等头名同规则。

### R2 键选择优先级

- 请求携带配置的头且值非空 → 该值为粘性键来源（tag 域分离，与身份/地址键不同命名空间）。
- 头缺失/为空 → 现有顺序不变：认证身份 → 客户端地址。
- 头值不进日志（与 trace_id 同规：值是伪名，不落盘）。

### R3 数据面

- `RoutePoolState` 携带 `sticky_header: Option<Arc<str>>`；`sticky_key` 消费。
- 既有粘性测试全绿（默认无头时行为零变化）。

## Acceptance Criteria

- [ ] schema：sticky_header 解析、非 sticky 池配 header 拒绝、坏头名拒绝。
- [ ] E2E：带头的两个"调用方"（同 IP、不同头值）落在不同成员；无头请求走既有键序。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- Cookie 形态（Set-Cookie 由网关下发会话 ID——需要响应侧写，另任务）。
- 头值白名单/重写。

## Open Questions

（无。优先级顺序由"显式标识是最具体的会话事实"决定。）
