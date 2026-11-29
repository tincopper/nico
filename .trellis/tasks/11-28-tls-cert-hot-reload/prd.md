# TLS 证书热加载

## Goal

入站 TLS listener（数据面 `http.listeners[].tls` 与自报面 `metrics.tls`）的证书身份支持**热加载**：
部署方写 `reload: true` 后，网关监视证书/私钥文件，文件变更且新身份可用时原子换装——新握手即用
新证书，既有连接不受影响。验证失败保持旧身份（LKG 语义）并告警，不重启进程。

## Background

- 现状：`StaticCertResolver`（nico-http/src/inbound.rs:202）持一份启动期 `CertifiedKey`；README 与
  迁移文档把"证书热加载"列为不支持（"变更需要重启"）。
- Pingora 0.9.1 seam 已就位：`TlsSettings::set_cert_resolver(Arc<dyn ResolvesServerCert>)` 按握手
  查询 resolver——resolver 内部可变即可换装，listener 管道不变。
- `arc-swap` 已是 nico-http 依赖（snapshot 发布同款原子原语）。
- 后台任务先例：`upstream-health` BackgroundService（1s tick + CancellationToken）。
- `tls` 块解析：bootstrap/tls.rs（共享读取与配对）+ bootstrap/inbound_tls.rs（listener 条目）+
  bootstrap/metrics.rs（自报面）。
- fixtures/tls 有两个 CA/两份 leaf（`localhost` 与 `wrong-name`），可做旋转 E2E。

## Requirements

### R1 配置面（opt-in）

- `tls` 块新增可选 `reload: bool`（默认 `false`）：listener 条目与 metrics 条目同形状同语义。
- 默认关闭 = 既有部署字节兼容（不启动监视、行为不变）。
- 开启时启动仍读取并配对（现有两次读取规则不变）；热加载只覆盖**后续**的文件变更。

### R2 动态 resolver 与换装

- `StaticCertResolver` → `DynamicCertResolver`：`ArcSwapOption<CertifiedKey>`，`resolve()` 按握手
  读当前槽位；既有连接不受影响（rustls 每次握手查询）。
- `CertReloader`（nico-http 公开）：持 identity 路径与 resolver 句柄；
  `reload() -> ReloadOutcome`：
  - `NoChange`（字节 digest 未变）；
  - `Swapped`（新身份验证通过、已原子换装）；
  - `KeptPrevious`（读失败/验证失败/不配对——保留旧身份，错误携带字段信息，不引用 PEM/密钥字节）。
- 未启用 reload 的 listener 走原 resolver 路径（无 ArcSwap 开销、无后台服务条目）。

### R3 后台服务

- nico-server 新 `tls-cert-reload` BackgroundService：1s tick（与 upstream-health 同构），对每个
  启用 reload 的身份调用 `reload()`；`NoChange` 静默，`Swapped` 打 `info` 日志，`KeptPrevious` 打
  `warn`（含字段），下个 tick 自动重试。
- 身份集合来自 bootstrap：数据面 TLS listener 条目（名字 = listener 地址）+ metrics 条目。
- shutdown 取消；不新增 nico-http 的 tokio-util 依赖（服务由 nico-server 驱动，`run_health_pass`
  同款公开入口 `reload_tls_identities(&[(name, &CertReloader)])`）。

### R4 可观测

- 换装 `info!`：listener 名 + 两个文件路径；失败 `warn!`：listener 名 + 字段 + 固定句。
- 指标 `gateway_tls_cert_reload_total{listener, result}`，result ∈ `swapped`/`kept`（失败保留）；
  标签只取配置名。

### R5 边界

- 不做 SNI 多证书、mTLS、CA 热加载（upstream 信任根仍重启定型）。
- bootstrap 不重读：`reload: true/false` 变更仍需重启；热加载只覆盖证书字节。
- 既有连接不做主动驱逐（rustls 语义：新握手新证书）。

## Acceptance Criteria

- [ ] schema：`reload` 读写（listener 条目 + metrics 条目）、缺省 false、非 bool 拒绝。
- [ ] resolver：未启用 = 原路径；启用后换装前用旧证书、换装后新握手用新证书。
- [ ] reloader：字节未变 → NoChange；换成另一有效身份 → Swapped 且新握手生效；换成不配对/坏 PEM
      → KeptPrevious 且旧证书继续服务。
- [ ] E2E：tls_inbound 风格真实 TLS 客户端——启动用 leaf A，文件换 leaf B，新握手呈 leaf B；
      中途写坏文件不中断服务（旧证书继续）。
- [ ] metrics listener 同语义（配 `reload: true` 后文件变更生效）。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- SNI 多证书、mTLS、证书链信任根热加载、主动驱逐既有连接。
- 跨进程协调（多副本各自监视各自文件）。

## Open Questions

（无。opt-in 由"默认字节兼容"决定；轮询而非 notify 由"证书写入常为原子 rename + 变更频率极低"
决定，且与 bootstrap 的"进程事实"定位一致。）
