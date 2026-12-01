# 上游 mTLS 客户端证书

## Goal

网关向上游（outbound）出示客户端证书：`upstreams[].tls.client_cert` 块（`cert_file`/`key_file`）
存在时，该上游的每个 TLS 握手带上证书；服务端验证它。补齐双向 mTLS 的另一半。

## Background（仓库事实）

- Pingora 0.9.1（rustls 后端）支持 **peer 级**客户端证书：`HttpPeer.client_cert_key:
  Option<Arc<CertKey>>` 公开字段；connector 握手时读 `peer.get_client_cert_key()` 动态构建
  `ClientConfig`（`with_client_auth_cert`）。不同上游可持不同证书，无需进程级切换。
- `CertKey::new(Vec<Vec<u8>>, Vec<u8>)` 以 DER 字节构造，`assert!` 非空——空证书集是 panic，
  必须在 bootstrap 校验期拦住。
- nico 的 peer 构造集中在 `upstream::build`（`crates/nico-http/src/upstream.rs:189`），这是唯一
  挂点。
- 文档模型 `Upstream`（nico-core）只带逻辑身份（scheme/host/port/strategy/endpoints），无任何
  TLS 字段；`RawUpstream`/`RawEndpoint` 均 `deny_unknown_fields`。
- 上游信任根（`proxy.tls.ca_file`）是**启动期定型**：进程级、reload 不重读、改 CA 需重启。
- fixtures：`client.pem/.key`（test-root 签发）已存在；E2E 已有 mTLS 服务端验证套件
  （`tls_mtls.rs` 的 TlsClient 客户端证书支持）可反向复用。

## Requirements（草案，待审阅）

### R1 upstream 级客户端证书

- `upstreams[].tls.client_cert` 可选块：`{ cert_file, key_file }`；存在即该上游全部 TLS 连接
  （数据面 + 主动健康检查探测）出示证书。
- 块仅在 `scheme: https` 的 upstream 合法——明文 upstream 写 `tls` 是配置错误（没有握手可出示）。
- 文件启动期读取校验：可读、证书链非空、与私钥配对；失败拒绝启动，错误点名
  `upstreams[i].tls.client_cert.*`。
- 证书字节**随文档 reload**（见 design；与信任根的启动期定型不同，理由在 design §3）。

### R2 进程级默认（可省）

- `proxy.tls.client_cert` 可选块，形状同上：未声明自己证书的 https upstream 回落用它。
- upstream 级声明**覆盖**进程级；两级都没有 = 不出示（现状不变）。

### R3 健康检查一致性

- 主动健康检查探测复用同一证书（probe 的 `HttpPeer` 挂同一 `client_cert_key`）：要求 mTLS 的
  上游，探测也必须能通过握手，否则健康检查会误判。

## Acceptance Criteria

- [ ] schema：`upstreams[].tls.client_cert` 与 `proxy.tls.client_cert` 解析校验、明文 upstream
      配 `tls` 拒绝、坏文件/不配对拒绝启动。
- [ ] 数据面：配置证书的 https upstream 握手出示证书（E2E 用要求 mTLS 的 mock upstream 验证
      200）；未配置证书的客户端证书验证失败路径同样覆盖。
- [ ] 健康检查：探测连接出示同一证书。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- 证书吊销（CRL/OCSP）。
- endpoint 级证书（一个上游一套身份是文档模型的既有边界）。
- 对 provider（LLM）路由的证书：provider 目标另有 base_url 模型，另行任务。

## Open Questions

（无。证书随文档 reload 的理由在 design §3，作为设计原则陈述。）
