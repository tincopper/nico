# 显式粘性头 — 设计

## 1. 不变量

- **头名是部署的声明，值是调用方的自述**：部署方配置头名（`sticky_header`），调用方携带的值
  决定它落在哪个成员。伪造值只改变伪造者自己的归属——与无认证部署伪造 XFF 同级风险，由部署
  方权衡；认证部署可完全不用此功能。
- **显式标识优先**：头的值是最具体的会话事实——它存在时压过认证身份与地址。认证身份仍次之
  （first-writer-wins 顺序不变），地址最后。
- **值不落盘**：头值与 trace_id 同规——粘性键是 hash 输入，摘要后的键出现在任何日志里也无法
  还原值本身；原始值不进请求记录。

## 2. 数据流

```
RawPoolMember.sticky_header → UpstreamPool.sticky_header（校验：仅 sticky 池、头名 token）
  → RoutePoolState.sticky_header（发布期携带）
  → forward::select_member 的 sticky 路径把头的值交给 sticky_key
  → affinity::sticky_key(ctx, header) 按优先级选键
```

- **头的读取点**：`select_member` 已持有 `session`（经由 ctx）——`HttpContext` 增加
  `capture_sticky_value(Option<&str>)`（`capture_client_host` 先例），request_filter 阶段按
  route 绑定的池配置读取。`Route::upstream_pool` 的 sticky 属性经 route 绑定即可查询：
  `selection.route_pool(route_id).sticky_header()`。
- `sticky_key(ctx)` 签名改为 `sticky_key(ctx, sticky_value: Option<&str>)`：值存在 →
  `mix_key(route, value, b'H')`；否则现有顺序（身份 → 地址）。tag 域分离保证不同来源的键不
  相互碰撞。
- 进程内/共享后端零改动：键只是字节，来源变化对它们透明。

## 3. 文件落点

- `crates/nico-core/src/config/route.rs` / `raw.rs` — `sticky_header` 字段 + 校验；
- `crates/nico-http/src/upstream/pools/route_pool.rs` — `RoutePoolState.sticky_header` +
  访问器 + 发布携带；
- `crates/nico-http/src/context.rs` — `capture_sticky_value` / `sticky_value` 访问器；
- `crates/nico-http/src/affinity/mod.rs` — `sticky_key` 签名与优先级；
- `crates/nico-http/src/proxy/forward.rs` — 读取并传递；
- `crates/nico-http/src/proxy/hooks/request.rs` — capture（需要拿到 route 的池配置；
  request_filter 里 route 绑定后即可查 selection）；
- 测试 + README。

## 4. 测试

- core：schema（非 sticky 池配 header 拒绝、坏头名拒绝）。
- http：sticky_key 优先级（头 > 身份 > 地址）、空值回退。
- E2E：同 IP 不同头值落不同成员（ip_hash 无法做到的场景，即本功能的存在理由）。
