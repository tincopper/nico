# 上游 mTLS 客户端证书 — 设计

## 1. 不变量

- **证书是上游身份的一部分**：一个 upstream = 一个逻辑服务 = 一套出示给它的客户端证书。证书在
  upstream 级声明，endpoint 不携带（与 scheme 同级——一个 endpoint 换协议是两个服务）。
- **peer 携带，connector 消费**：证书以 `HttpPeer.client_cert_key` 传递，Pingora connector 在
  每次握手读取并动态构建 `ClientConfig`。nico 不触碰进程级 connector 配置。
- **文档层不做 I/O**：`Document::parse` 是纯函数（`credential_ref` 的先例——引用进模型，读取在
  发布侧）。文档携带证书**引用**；字节在发布管线解析为材料，随快照发布。
- **出示的证书随文档 reload；信任的根启动期定型**：信任根（`proxy.tls.ca_file`）是进程连接器
  烤死的启动事实；客户端证书是 peer 字段，每个握手动态读取，快照换新 peer 即换新——框架给的
  能力，顺着用。操作语义：**换信任根（你信任谁）需要重启；换出示的证书（你是谁）是文档变更**。
- **坏证书拒绝发布而非拒绝请求**：发布期校验（读文件、PEM→DER、配对）让握手期不可能遇到不可用
  证书（Pingora `CertKey::new` 的 `assert!` 是最后一道防线，不是日常路径）。发布失败走 LKG。

## 2. 数据流（三段）

```
文档模型（nico-core）            发布（nico-server reload 管线）        数据面（nico-http）
RawUpstream.tls.client_cert →  Upstream.client_cert 引用    →   读取+解析材料（upstream_cert） →  build()/probe 挂
（纯引用，不做 I/O）              随快照发布                        ClientCertMaterial 随快照发布     client_cert_key
proxy.tls.client_cert（进程级默认，bootstrap 校验）→ serve_with 组装时作为未声明 upstream 的回落
```

### 2.1 文档模型（nico-core，纯引用）

- `RawUpstream` 增加 `tls: Option<RawUpstreamTls>`；`RawUpstreamTls { client_cert:
  Option<RawClientCert> }`；`RawClientCert { cert_file, key_file }`（均 `deny_unknown_fields`）。
- 语义层 `Upstream` 增加 `client_cert: Option<ClientCertRef>`；
  `ClientCertRef { cert_file: Arc<Path>, key_file: Arc<Path> }`——引用，不是字节。
- 语义校验（`semantic/upstreams.rs`）：`scheme: https` 才允许 `tls` 块；明文 upstream 写 `tls`
  是 `upstreams[].tls` 校验错误。文件的存在性/配对性不是文档层的规则（文档层不做 I/O）。

### 2.2 发布期材料化（nico-server reload 管线）

- 新小模块 `crates/nico-server/src/upstream_cert.rs`（`llm/credentials.rs` 的对等物）：
  遍历携带 `client_cert` 的 upstream，读两个文件、PEM→DER、按 `with_client_auth_cert` 的配对
  语义校验（复用 `nico_http::validate_server_identity` 的配对实现），产出
  `HashMap<upstream 名, Arc<ClientCertMaterial>>`。一个 trait（`CertResolver` 形状）隔离测试。
- **发布失败语义**：文件消失/换坏 → 该次发布拒绝，LKG 继续服务——与凭据解析失败同一语义。
- `ClientCertMaterial { certificates: Vec<Vec<u8>>, key: Vec<u8> }`（DER 字节，`Send + Sync`，
  随快照跨线程）。数据面从材料构造 Pingora `CertKey`。
- `proxy.tls.client_cert`（进程级默认）：bootstrap 解析校验（此处允许 I/O，与 `ca_file` 同层），
  产物随 serve_with 注入发布管线；未声明证书的 https upstream 回落用它。
  `TlsPolicy` 的注释已预言这个扩展（"will carry a client certificate"）。

### 2.3 数据面（nico-http）

- `upstream::build()`：destination 的 upstream 携带材料 →
  `peer.client_cert_key = Some(Arc::new(CertKey::new(...)))`。
- **probe**（`pools/probe/mod.rs:141`）同挂：探测 peer 用同一材料——要求 mTLS 的上游，探测必须
  能通过握手，否则健康检查误判。
- 回落融合发生在快照组装期（upstream 未声明时填进程默认），数据面只读最终值。

## 3. 文件落点

- `crates/nico-core/src/config/raw.rs` — `RawUpstreamTls`/`RawClientCert` 解析；
- `crates/nico-core/src/config/upstream.rs` — `ClientCertRef` + `Upstream.client_cert`
  （454 行预算：类型放此处，访问器最简）；
- `crates/nico-core/src/config/semantic/upstreams.rs` — 明文 upstream 配 tls 拒绝；
- `crates/nico-core/src/config/validate/materialize.rs` — 引用搬运；
- `crates/nico-server/src/upstream_cert.rs` — 发布期材料化（新）；
- `crates/nico-server/src/bootstrap/tls.rs` — `proxy.tls.client_cert` 解析；
- `crates/nico-server/src/server.rs` / 快照组装 — 默认回落注入；
- `crates/nico-http/src/upstream.rs` — `build()` 挂 `client_cert_key`；
- `crates/nico-http/src/upstream/pools/probe/mod.rs` — probe peer 同挂；
- README — 两级配置样例与"信任根重启级 / 出示证书随文档"口径。

## 4. 测试

- nico-core：schema 解析、明文+tls 拒绝、引用进模型。
- nico-server：材料化（好文件/坏文件/不配对/文件消失）、发布拒绝走 LKG、默认回落融合。
- nico-http：build() 挂载（peer 字段断言）、probe 同挂。
- E2E（`tls_upstream` 套件扩展）：要求 mTLS 的 mock upstream（rustls 服务端 verifier）——
  配证书的 gateway 200；不配证书握手被拒。
