# mTLS 客户端证书验证 — 实施清单

## 阶段 1：身份与验证（nico-http）

- [ ] `crates/nico-http/src/inbound.rs`：`client_ca_file: Option<PathBuf>` 字段 +
      `with_client_ca()` 构造器（已加）。
- [ ] `crates/nico-http/src/service.rs`：`client_ca_file` 存在时
      `WebPkiClientVerifier::builder(roots).build()` → `set_client_cert_verifier`（已加）。
      client_ca **不加入** reload 批次（verifier 构建后不可换装——rustls `ServerConfig.verifier`
      是 `pub(super)`；与 `proxy.tls.ca_file` 同为启动期定型语义）。

## 阶段 2：身份链路（nico-http 请求路径）

- [ ] 请求路径：`session.digest().ssl_digest` 携带 `cert_digest` 非空 →
      `ctx.set_identity(Identity::new(fingerprint_hex, "mtls"))`（插件链之前，first-writer-wins）。
- [ ] 请求记录 `authn = "mtls"`（既有机制自动携带）。

## 阶段 3：bootstrap 与测试

- [ ] `crates/nico-server/src/bootstrap/inbound_tls.rs`：`client_ca_file` 解析校验
      （`RootCertStore` 可加载、非空），两处（listener/metrics）同形状。
- [ ] fixtures：`test-root` 签发客户端证书（leaf + key）进 `fixtures/tls/`。
- [ ] E2E：带有效客户端证书可达 + `authn = "mtls"`；无证书 TLS 层拒绝；
      认证插件覆盖 mTLS 身份（first-writer-wins）。
- [ ] README：`client_ca_file` 配置样例与语义说明。

## 验收

- [ ] `cargo fmt` / `cargo clippy --all-features --all-targets` 零新增告警
- [ ] feature 矩阵全绿（no-default / traffic / llm / all-features）
- [ ] 文件预算：全树 ≤500 行
