# 客户端证书吊销检查（CRL）

## Goal

入站 mTLS 支持客户端证书吊销检查：`tls.client_crl_file` 可选配置——存在即把 CRL 交给
`WebPkiClientVerifier::with_crls`，吊销的客户端证书在 TLS 握手层拒绝（与链验证同一层、同一
拒绝形状）。

## Background（仓库事实）

- rustls 0.23.46 的 `ClientCertVerifierBuilder` 原生支持：`with_crls(iter)` + 默认
  `UnknownStatusPolicy::Deny`（CRL 未覆盖的证书**拒绝**）+ `RevocationCheckDepth::Chain`（全链
  检查）；`only_check_end_entity_revocation` 可收窄到叶子；`enforce_revocation_expiration` 可让
  过期 CRL 变错误（默认 Ignore）。
- `CertificateRevocationListDer::pem_file_iter` 支持 PEM 多段 CRL 读取（pki-types 1.16）。
- 挂点现成：`service.rs::client_cert_verifier()`（mTLS 任务的 verifier 组装处）——CRL 是同一
  builder 的下一步。
- 客户端 CA 同为启动期定型（verifier 不可换装），CRL 与 CA 同层——同一配置动态。
- mock server 侧：测试需要签发"带 CRL 分点+吊销一张证书"的 fixture。openssl 生成 CRL 需要一个
  CA 配置（openssl.cnf 片段），fixtures/tls 的生成配方可以扩展。

## Requirements（草案，待审阅）

### R1 CRL 配置与加载

- `tls.client_crl_file` 可选字段（PEM，可含多个 CRL 段）；存在即启用吊销检查。
- **仅在 `client_ca_file` 存在时有意义**：没有 mTLS 就没有客户端证书可吊销——`client_crl_file`
  单独出现是配置错误。
- 启动期读取校验：可读、至少一个 CRL 段、可解析；失败拒绝启动（点名字段）。
- 与 client CA 同为**启动期定型**（verifier 不可换装，reload 不重读）。

### R2 吊销语义

- rustls 默认策略保持：`UnknownStatusPolicy::Deny`（CRL 未覆盖的证书拒绝——保守；操作者可通过
  配置 CRL 覆盖所有签发的证书来放行全部合法客户端）。
- `RevocationCheckDepth::Chain` 默认（全链检查）。
- 吊销的证书在握手层拒绝——数据面零改动，与链验证失败同形状。

### R3 配置面

- `http.listeners[].tls.client_crl_file` 与 `metrics.tls.client_crl_file` 同形状。
- README 更新：字段语义、与 client_ca_file 的从属关系、保守默认的说明。

## Acceptance Criteria

- [ ] schema：client_crl_file 解析校验；单独出现（无 client_ca_file）拒绝；坏文件拒绝启动。
- [ ] 握手：吊销的客户端证书 TLS 层拒绝；未吊销的证书在配了 CRL 后仍可连接（CRL 覆盖正常
      客户端）。
- [ ] fixtures：openssl 配方生成 CRL（吊销一张 test 证书）。
- [ ] E2E：吊销证书被拒、有效证书通过。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- OCSP（在线协议，另需 HTTP 客户端与 responder；CRL 是文件式离线机制，先交付）。
- CRL 热更新（与 CA 同为启动期定型）。
- 上游方向（`proxy.tls`）的吊销检查。

## Open Questions

（无。保守默认 Deny 是 rustls 语义，也是吊销检查的通常意图。）
