# SNI 多证书与 mTLS

## Goal

把入站 TLS 从"每 listener 一张证书"扩展为**按 SNI 名称选择证书**，并支持 mTLS（客户端
证书验证）。两者共享同一个动态 resolver 地基（TLS 热加载任务已交付 `DynamicCertResolver`
+ `CertReloader` 的 poll-and-digest 换装）——本任务把它升级为**名称→身份的映射表**，
让一个 listener 上的多个主机名各自呈自己的证书，客户端证书成为认证事实。

## Background（仓库事实）

- 现状：`InboundTls { cert_file, key_file, reload }` 单证书；`DynamicCertResolver` 是
  `ArcSwapOption<CertifiedKey>` 单槽——按 SNI 查询需要**名称→身份的映射表**，单槽不够。
- Pingora `TlsSettings::set_cert_resolver(Arc<dyn ResolvesServerCert>)` 按握手查询 resolver；
  rustls 的 `ClientHello.server_name()` 提供 SNI 名。
- bootstrap `tls` 块（bootstrap/tls.rs）与 listener 条目 `tls` 块（inbound_tls.rs）是两个
  解析点；`proxy.tls` 是上游信任根，与入站无关。
- fixtures/tls 有两个 leaf（`localhost` 与 `wrong-name`）与两个 CA——SNI 场景可直接复用。
- 指标：`gateway_tls_cert_reload_total{listener, result}` 已存在（单证书语义）。

## Requirements（草案，待审阅）

### R1 SNI 多证书映射

- `tls` 块支持 `certificates: []` 列表（每条 `{ host, cert_file, key_file }`），与单证书
  `cert_file/key_file` 互斥（两者同时出现拒绝）；
- resolver 按 `ClientHello.server_name()` 精确匹配选择；无匹配 SNI → 回退 default 证书
  （列表中第一条）或握手失败（行为待审阅确认，Envoy 默认拒绝）；
- `reload: true` 时映射表随 poll-and-digest 整体换装（每 SNI 名称一个键：`{prefix}/{host}`）；
- `metrics.tls` 同语义同实现（`metrics.tls.certificates` 同形状）。

### R2 mTLS（客户端证书验证）

- `tls.client_ca_file` 可选块存在时启用客户端证书验证：握手要求客户端证书，验证链到
  `client_ca_file` 的信任根；
- 客户端证书事实进日志/认证：subject DN 摘要（不是完整 DN 字节）进请求记录的
  `client.subject` 字段；**证书字节与私钥不进日志**；
- 认证插件的 identity 写入不变：mTLS 身份是 `source = "mtls"` 的第三种来源
  （first-writer-wins 不变），可选 `client_cert` 独立认证插件。

### R3 证书链信任根热加载

- 上游信任根（`proxy.tls.ca_file`）维持"启动期定型"不变（upstream 方向已支持）；
- 客户端 CA（`client_ca_file`）热加载：文件变更原子换装，验证失败保持旧根。

### R4 兼容与边界

- 单证书写法（`cert_file/key_file`）与 `certificates: []` 互斥（两者同时出现拒绝）；
- `reload` 语义不变：默认 false，`reload: true` 才启动 poll；
- 无 SNI 匹配 → 回退 default（列表第一条）；无 default 且 SNI 不匹配 → 握手失败。

## Acceptance Criteria

- [ ] schema：`certificates: []` 与单证书互斥、字段校验、reload 语义两处一致。
- [ ] resolver：SNI 精确匹配、无匹配回退 default、无匹配且无 default → 握手失败。
- [ ] mTLS：`client_ca_file` 存在时握手要求客户端证书；验证失败连接拒绝；客户端证书
      subject 摘要进请求记录 `client.subject` 字段。
- [ ] E2E：两个 SNI 主机各自证书正确服务；reload 后新证书生效；坏文件旧证书继续服务。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- 证书链信任根热加载（`proxy.tls.ca_file` 仍启动期定型）、主动驱逐既有连接。
- 跨进程协调（多副本各自监视各自文件）。
- OCSP stapling、证书透明日志。

## Open Questions

（无。期望状态/映射/回退由 NGINX/Envoy 语义与现有 resolver 结构决定。）
