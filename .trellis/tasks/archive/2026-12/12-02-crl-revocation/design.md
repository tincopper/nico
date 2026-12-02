# 客户端证书吊销检查（CRL）— 设计

## 1. 不变量

- **吊销检查与链验证同层同形**：CRL 交给 rustls 的 verifier builder，吊销的证书在握手层拒绝
  ——数据面零改动，没有"吊销后仍建立的连接"这个中间态。
- **CRL 从属于 mTLS**：`client_crl_file` 没有可检查的客户端证书时毫无意义，单独出现是配置
  错误（解析期拒绝），不是"静默忽略"。
- **保守默认**：rustls 的 `UnknownStatusPolicy::Deny` 保持——CRL 未覆盖的证书拒绝。吊销检查
  开启后，CRL 就成了"谁还能连"的权威清单；partial CRL 静默放行未覆盖者会漏掉被吊销的证书。
- **启动期定型**：CRL 与 client CA 同在 verifier 内，构建后不可换装——重启级变更，与既有
  口径一致。

## 2. 数据流

```
bootstrap（nico-server）                verifier 组装（nico-http service.rs）
tls.client_crl_file（引用）      →   client_cert_verifier() 读文件
  读文件、validate CRL 可解析         CertificateRevocationListDer::pem_file_iter
                                    → builder.with_crls(crls)
```

- `InboundTls` 增加 `client_crl_file: Option<PathBuf>`（`with_client_crl` / 访问器）——与
  `client_ca_file` 同形状。
- bootstrap `RawTlsIdentity` 增加 `client_crl_file`；校验：`client_ca_file` 缺席时拒绝；
  文件可读、PEM 可解析、至少一段 CRL。
- `client_cert_verifier(ca_path, crl_path: Option<&Path>)`：CRL 存在时
  `builder.with_crls(crls)`，其余不变。`ServiceBuildError::ClientCrl` 新变体（字段名+原因）。
- 校验逻辑放 `nico-http::validate_client_crl`（`validate_client_ca` 的对等物，bootstrap 复用）。

## 3. 文件落点

- `crates/nico-http/src/inbound.rs` — `client_crl_file` 字段 + `validate_client_crl`；
- `crates/nico-http/src/service.rs` — verifier 组装接 CRL、`ClientCrl` 错误变体；
- `crates/nico-server/src/bootstrap/inbound_tls.rs` — 解析 + 从属校验；
- `crates/nico-server/src/bootstrap/tests/client_ca.rs` 或新 `crl.rs` — 解析测试；
- `fixtures/tls/` — CRL fixture 与 openssl 配方；
- E2E（`tls_mtls.rs` 扩展）— 吊销证书拒绝、有效证书通过。

## 4. fixtures 生成

openssl 配方（追加进 fixtures/tls/README.md 的生成脚本）：

```
# CRL:吊销一张 test-root 签发的证书（用 client.pem 的序列号）
openssl ca -gencrl -keyfile test-root.key -cert test-root.pem -out test-root.crl.pem \
  -config <(printf '...')
```

实际生成一次性执行（与既有 leaf 一样"生成一次，测试不现场合成"），README 记录配方。

## 5. 测试

- 单元：validate_client_crl（好 CRL/坏文件/空文件/无 CA 拒绝）。
- bootstrap：解析、从属拒绝、坏文件点名。
- E2E：要求 mTLS+CRL 的 origin——吊销证书握手拒绝；签发一张未被吊销的新证书（或调整 CRL
  不含 client.pem）→ 连接成功。生成两张客户端证书（client.pem 吊销、client-valid.pem 未吊销）
  最直接。
