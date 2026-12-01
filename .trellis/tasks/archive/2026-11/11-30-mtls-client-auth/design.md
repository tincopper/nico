# mTLS 客户端证书验证 — 设计

## 1. 不变量

- **验证在握手，身份在认证模型**：客户端证书链验证在 TLS 握手层完成（rustls
  `ClientCertVerifier`），失败连接在 TLS 层拒绝、不产生 HTTP 响应；验证*通过*后的身份进入既有
  `Identity` 模型，first-writer-wins 顺序不变。
- **单一身份事实**：mTLS 身份是 `Identity` 的第三种 `source`（`"mtls"`），与认证插件同模型、
  同 first-writer-wins 顺序（插件链在 mTLS 身份之后运行，可覆盖）。
- **指纹不是 DN**：subject 取证书 SHA-256 指纹（十六进制）。DN 可含个人信息且不稳定（续期后
  变化），指纹稳定且不含 PII。
- **秘密不进日志**：证书 DER 字节、私钥、完整 DN（可含 PII）不进任何日志或错误消息。

## 2. 验证链路（握手层）

- `InboundTls` 增加 `client_ca_file: Option<PathBuf>`；
- listener 组装（`listener_tls_with_reload`）：`client_ca_file` 存在时
  `WebPkiClientVerifier::builder(roots).build()` → `TlsSettings::set_client_cert_verifier(...)`；
  缺省保持 `with_no_client_auth`（现状不变）；
- 客户端 CA 启动期读取校验（`RootCertStore` 可加载、非空），失败拒绝启动。

### 2.1 客户端 CA 是启动期定型（与上游信任根同语义）

客户端 CA **不参与热加载**，`reload: true` 不重读它。这是框架约束决定的一致语义：

- rustls `ServerConfig.verifier` 是 `pub(super)`，无公开换装途径（对比 `cert_resolver` 是 `pub`，
  证书热换装正是走它）；tokio-rustls `TlsAcceptor` 只暴露只读 `config()`；pingora
  `TlsSettings::build()` 消费 self 后把 verifier 烤进 acceptor。CA 变更 = 重建整个 acceptor +
  重绑 listener，运行期不可达。
- 仓库已有同一先例：`proxy.tls.ca_file`（上游信任根）同为"启动期定型、改 CA 需要重启"。
- 操作语义统一为：**所有信任根（上游 + 客户端 CA）都是重启级变更；被出示的证书（服务器身份）
  支持热换装**。文档按此口径书写。

## 3. 身份链路（认证模型）

- 请求路径在 `request_filter` 读取连接 TLS 事实：`session.digest().ssl_digest` 携带
  `cert_digest`（rustls `hash_certificate` 对 leaf 证书的 SHA-256）；非空 → 客户端证书已验证
  （rustls 语义：未通过 verifier 的连接根本到不了请求路径）。
- 身份注入：`ctx.set_identity(Identity::new(fingerprint_hex, "mtls"))` 在插件链之前——
  first-writer-wins 顺序不变，认证插件（如 public-jwt）仍可覆盖 mTLS 身份。
- subject = 指纹十六进制（`SslDigest.cert_digest` 字节直接 hex）。完整 DN（含 organization/
  serial）不进 subject。
- 请求记录 `authn = "mtls"`（既有 `authn = identity.source()` 自动携带，无新字段）。

## 4. 配置面

`http.listeners[].tls` 与 `metrics.tls` 同形状：

```yaml
tls:
  cert_file: /etc/nico/tls/fullchain.pem
  key_file: /etc/nico/tls/key.pem
  client_ca_file: /etc/nico/tls/client-ca.pem   # 可选；存在即启用 mTLS（重启级变更）
```

## 5. 文件落点

- `crates/nico-http/src/inbound.rs` — `client_ca_file` 字段（已加）；
- `crates/nico-http/src/service.rs` — verifier 组装（已加 `client_cert_verifier()`）；
- `crates/nico-http/src/proxy/hooks/request.rs` — mTLS 身份注入；
- `crates/nico-server/src/bootstrap/inbound_tls.rs` — `client_ca_file` 解析校验。

## 6. 测试

- fixtures：`client.pem`/`.key`（test-root 签发，CN=test-client）已生成；
- 单元：verifier 组装、CA 加载校验失败拒绝启动；
- E2E：带有效客户端证书可达 + `authn = "mtls"`；无证书 TLS 层拒绝（不是 5xx）；
  认证插件覆盖 mTLS 身份（first-writer-wins）。
