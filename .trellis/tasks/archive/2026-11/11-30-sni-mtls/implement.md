# SNI 多证书 — 实施清单

## 阶段 1：resolver 扩展（nico-http）

- [ ] `crates/nico-http/src/inbound.rs`：新增 `SniCert { host, cert_file, key_file }`
      公开类型；`InboundTls` 增加 `sni: Vec<SniCert>` 字段与 `with_sni()` 构造器；
      `reload: true` 时 sni 条目随现有 reload 语义一起生效。
- [ ] `crates/nico-http/src/inbound/sni.rs`：SNI 映射的 lookup（`ClientHello.server_name()`
      → 证书选择），未命中回退 default。
- [ ] `CertReloader`：watch 集合扩展为 default + sni 全部条目；换装失败整批保持旧状态。
- [ ] 单元测试：resolver 匹配/回退、digest 换装、坏条目不影响好证书。

## 阶段 2：bootstrap 解析（nico-server）

- [ ] `crates/nico-server/src/bootstrap/inbound_tls.rs`：`sni:` 节解析、host 归一化
      （ASCII 小写）、重复 host 拒绝、`metrics.tls` 同形状。
- [ ] bootstrap 测试：SNI 条目解析、重复拒绝、坏 PEM 拒绝。

## 阶段 3：E2E 与文档

- [ ] `http_tls` E2E 扩展：两个 SNI 主机各自证书可达；未配置 host 走 default。
- [ ] README 配置样例更新（`tls.sni` 节）。

## 验收

- [ ] `cargo fmt` / `cargo clippy --all-features --all-targets` 零告警
- [ ] feature 矩阵全绿（no-default / traffic / llm / all-features）
- [ ] 文件预算：全树 ≤500 行
- [ ] 探针测试覆盖新配置面（`tls.sni`）
