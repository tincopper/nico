# SNI 多证书 — 设计

## 1. 不变量

- **单一身份事实**：一个 `InboundTls` 仍是一个 listener 的完整 TLS 事实；SNI 多证书是它
  内部从"一对文件"到"一个主映射 + 若干 SNI 条目"的扩展，不引入平行的配置路径。
- **启动期定形，运行期可换内容**：证书集合在启动时确定（哪些 SNI 名称存在是文档静态
  声明的）；热加载只换**内容**（文件的字节），不换集合的形状。运行期增减 SNI 条目仍走
  配置变更（文档重载），与本 crate 其余热路径一致。
- **回退显式化**：无 SNI 匹配时的行为由映射表本身携带（default 证书或拒绝），而不是
  resolver 里的隐式兜底。
- **错误词汇沿用**：`ServerIdentityError` / `IdentityReadError` / `ReloadFailure` 保持
  现有变体语义，新增变体不改动旧有字段。

## 2. 解析结果结构

`InboundTls` 保持为对外类型，内部从单证书扩展为"默认身份 + 可选 SNI 追加"：

```
InboundTls {
    cert_file, key_file,          // 现有：作为 default 证书（SNI 未命中时回退）
    sni: Vec<SniCert>,            // 新增：按 host 的精确覆盖；host 重复 → 解析期拒绝
    reload: bool,
}

SniCert { host: String, cert_file: PathBuf, key_file: PathBuf }
```

- **default 证书必填**（保留 `cert_file/key_file` 必填语义）：它同时是握手无 SNI / SNI
  未命中时的回退，避免"哪个主机名都能建立一个无所属的 TLS 连接"的空档。SNI 多证书因此
  是**增量**配置而不是全量替换，现有单证书配置零改动兼容。
- resolver 查询顺序：`ClientHello.server_name()` 精确匹配（区分大小写不做，按 ASCII
  小写归一）→ 未命中回退 default。

## 3. 换装模型

热加载沿用"整批读取、整体换装"：

- `CertReloader` 的 watch 集合从"一对文件"扩展为"default + sni 各条"的并集；digest 仍是
  一个 SHA-256（对全部文件的字节按固定顺序串接后哈希）——任一文件变化都触发一轮换装。
- 换装时**重新读取并校验全部条目**：任何一条解析失败（文件消失、PEM 损坏）→ 整批保持
  旧状态、记录失败（fail-safe：坏滚动不影响好证书）。这是"映射表作为一个整体发布"的
  选择：部分更新会让 listener 同时持有两代事实。
- reload 指标 `gateway_tls_cert_reload_total{listener, result}` 语义不变（result 是
  unchanged/swapped/error 的整批结果）。

## 4. mTLS（客户端证书验证）——本任务排除

当前任务**不做** mTLS。理由：

- SNI 多证书是 resolver 侧的扩展，改动收敛在"证书选择"一条线上；mTLS 需要动
  `with_client_cert_verifier` 链路、认证身份模型（`source = "mtls"` 的身份来源）、以及
  请求记录字段——是另一条独立的线。
- 两者没有共享的中间产物（rustls 的 `ClientCertVerifier` 与 SNI 选择互不依赖），拆开
  交付不产生重复工作。

## 5. 配置面

`http.listeners[].tls` 与 `metrics.tls` 同形状（沿用现有两处同语义约定）：

```yaml
tls:
  cert_file: /etc/nico/fullchain.pem   # default 证书
  key_file: /etc/nico/key.pem
  sni:                                  # 可选，可多组
    - host: api.example.com
      cert_file: /etc/nico/api.pem
      key_file: /etc/nico/api.key
```

- `host` 非空、归一化为小写后存储；重复 host（含与 default 无关的重复）解析期拒绝。
- `metrics.tls` 若启用 sni，同规则。

## 6. 文件落点（nico-http crate 内）

- `crates/nico-http/src/inbound.rs` — `SniCert` 类型、digest/校验扩展（现有文件 461 行，
  接近预算，新增内容放子模块）。
- 新增 `crates/nico-http/src/inbound/sni.rs` — SNI 映射查询逻辑（resolver 的 lookup 部分）。
- `crates/nico-server/src/bootstrap/inbound_tls.rs` — 解析 `sni:` 节、host 归一化、重复检测。

## 7. 测试

- bootstrap：SNI 条目解析、host 重复拒绝、default 缺失拒绝、坏 PEM 拒绝（现有模式复用）。
- 单元：resolver 按名匹配、未命中回退 default；digest 变化触发换装、任一条失败整批保持。
- E2E（`http_tls` 既有套件扩展）：两个 SNI 主机各自证书可达；未配置的 host 走 default。
