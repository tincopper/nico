# mTLS 客户端证书验证

## Goal

入站 TLS listener 支持 mTLS：`tls.client_ca_file` 存在时握手要求并验证客户端证书，客户端证书
成为认证事实——subject 摘要以 `source = "mtls"` 进入既有 `Identity` 模型，subject 摘要进请求
记录。

## Background（仓库事实）

- pingora 0.9.1（rustls 后端）`TlsSettings::set_client_cert_verifier(Arc<dyn ClientCertVerifier>)`
  可直接启用客户端证书验证；`WebPkiClientVerifier::builder(Arc<RootCertStore>).build()` 是标准构造。
- 握手后 peer 证书可达：rustls 后端在握手时捕获 `peer_certificates`，`SslDigest` 携带
  `cert_digest`/`organization`/`serial_number`；`TlsRef::peer_certificate_der()` 公开 DER 字节。
  请求路径经 `session.digest().ssl_digest` 已可读到（`x-forwarded-proto` 判定同走此路径）。
- 认证模型：`Identity { subject, tenant, source }`，`set_identity` 由认证插件写入
  （first-writer-wins）；请求记录 `authn = identity.source()`。
- TLS 热加载地基已交付：`CertReloader` poll-and-digest；SNI 多证书已交付（本任务同分支地基）。
- fixtures/tls 有 `test-root`（CA + key）可为客户端签发证书；现有测试客户端
  `TlsClient` 无客户端证书参数。

## Requirements（草案，待审阅）

### R1 客户端证书验证

- `tls.client_ca_file` 可选字段：存在时启用客户端证书验证（握手要求客户端证书，验证链到
  该信任根）；缺省行为完全不变（`with_no_client_auth`）。
- 客户端 CA 启动期读取校验（与服务器证书同等待遇）。
- 客户端 CA **启动期定型**：与 `proxy.tls.ca_file`（上游信任根）同语义——rustls
  `ServerConfig.verifier` 构建后无公开换装途径，CA 变更是重启级变更；`reload: true` 不重读它。

### R2 客户端证书身份

- 验证通过的客户端证书成为认证事实：`Identity { subject: 摘要, source: "mtls" }`，
  first-writer-wins 不变（认证插件仍可覆盖，顺序不变）。
- subject 取证书指纹（SHA-256 十六进制），不取完整 DN——DN 可含个人信息，指纹稳定且不含 PII。
- 请求记录 `authn = "mtls"`；证书字节、私钥、完整 DN 不进日志。

### R3 兼容与边界

- `client_ca_file` 缺省 = 无客户端证书验证（现状不变）。
- 握手验证失败的连接在 TLS 层拒绝（rustls 语义），不进 HTTP 层、不产生 5xx。
- `metrics.tls` 同形状同实现。

## Acceptance Criteria

- [ ] schema：`tls.client_ca_file` 可选字段，两处（listener/metrics）同形状。
- [ ] 握手：带有效客户端证书 → 连接成功；无证书/坏证书 → TLS 层拒绝（不是 HTTP 5xx）。
- [ ] 身份：验证通过的请求 `ctx.identity()` 为 `subject = 指纹, source = "mtls"`；
      认证插件 first-writer-wins 不变。
- [ ] 请求记录 `authn = "mtls"`；证书字节/私钥/完整 DN 不进日志。
- [ ] 客户端 CA 启动期定型：`reload` 不重读它（文档口径：所有信任根是重启级变更）。
- [ ] E2E：带有效客户端证书可达；无证书 TLS 层拒绝；身份/记录字段正确。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- 证书吊销（CRL/OCSP）。
- 基于客户端证书的路由/授权策略（身份进入模型后由插件消费）。
- `proxy.tls` 上游方向的 mTLS（客户端证书向上游出示）——另行任务。

## Open Questions

（无。验证语义/身份模型由现有认证模型与 rustls 语义决定。）
