# 客户端证书吊销检查（CRL）— 实施清单

## 阶段 1：fixtures

- [ ] openssl 生成 `test-root.crl.pem`（吊销 client.pem 序列号）+ `client-valid.pem/.key`
      （未被吊销的第二张客户端证书）；README 配方同步。

## 阶段 2：数据面（nico-http）

- [ ] `inbound.rs`：`client_crl_file` 字段 + `validate_client_crl`。
- [ ] `service.rs`：`client_cert_verifier` 接 CRL（`with_crls`）、`ClientCrl` 错误变体。
- [ ] 单元测试：validate_client_crl 好坏路径。

## 阶段 3：bootstrap + E2E

- [ ] bootstrap `client_crl_file` 解析 + 无 CA 时拒绝。
- [ ] bootstrap 测试：解析/从属拒绝/坏文件。
- [ ] E2E（tls_mtls 扩展）：吊销证书拒绝、client-valid.pem 通过。
- [ ] README 更新。

## 验收

- [ ] fmt/clippy/feature 矩阵/文件预算全绿
