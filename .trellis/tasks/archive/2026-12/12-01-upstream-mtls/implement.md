# 上游 mTLS 客户端证书 — 实施清单

## 阶段 1：文档模型（nico-core）✅

- [x] `raw.rs`：`RawUpstreamTls`/`RawClientCert` 解析（deny_unknown_fields）。
- [x] `upstream.rs`：`ClientCertRef` + `Upstream.client_cert`（引用，不做 I/O）。
- [x] `semantic/upstreams.rs`：明文 upstream 配 `tls` 拒绝。
- [x] `materialize.rs`：引用搬运。
- [ ] 单元测试：schema、明文+tls 拒绝、引用进模型。

## 阶段 2：数据面挂载（nico-http）✅

- [x] `tls/cert.rs`：`ClientCertMaterial::from_files`（读文件+配对校验+DER 产物）、
      `CertMaterialError`。
- [x] `pools.rs`：`UpstreamClientCerts` 别名 + `Selected.client_cert` + `publish(certs)`。
- [x] `state/mod.rs`：`UpstreamState.client_cert` + `inherit(certs)` + `selected()` 携带 +
      `client_cert()` 访问器（probe 用）。
- [x] `forward.rs`：`Resolved { destination, client_cert, guard: Option }`（替代裸 Destination）。
- [x] `upstream.rs::peer/build`：`client_cert_key` 挂载（`pingora::utils::tls::CertKey`）。
- [x] `pools/probe/mod.rs`：探测 peer 同挂同一材料。
- [x] `lib.rs`：`CertMaterialError`/`ClientCertMaterial` crate 根导出。
- [x] 测试调用点适配（pools/proxy/state 测试 + `Resolved` 断言改 `.destination`）。

## 阶段 3：server 发布管线 ✅

- [x] `upstream_cert.rs`：`materialize(document)`（发布期读文件+配对）+ `CertPublishError`
      （`category()` = Client）。
- [x] `reload/publish.rs`：members 扩展后材料化；失败 refuse("upstream-tls")，LKG 保持。
- [x] `reload/startup.rs`：同材料化；失败 `NotReady`。
- [x] **proxy.tls.client_cert 进程级默认：范围缩小**——upstream 级已完整可用；进程级默认只有
      出现真实部署需求时再加。PRD 相应更新。

## 阶段 4：测试与文档

- [ ] nico-core 单元：schema/明文+tls 拒绝。
- [ ] nico-server 单元：材料化好/坏文件。
- [ ] E2E（`tls_upstream` 扩展）：要求 mTLS 的 mock upstream——配证书 200、不配证书拒绝。
- [ ] README：`upstreams[].tls.client_cert` 样例与"出示证书随文档"口径。

## 验收

- [ ] `cargo fmt` / `cargo clippy --all-features --all-targets` 零新增告警
- [ ] feature 矩阵全绿；文件预算 ≤500 行
