# mtls 客户端证书授权插件 — 设计

## 1. 不变量

- **认证与授权分工**：`authn=mtls` 身份由 request_filter 在链前建立（连接层事实，插件无法伪造
  也无法重写）；本插件只做准入判定——身份在名单里放行，不在名单里拒绝。它永不写 identity。
- **两种拒绝两种回答**：连接方没出示证书（identity 缺失或 source 非 `mtls`）→ `401
  auth_missing` 形状——这是认证缺口；出示了但指纹不在名单 → `403`——这是授权拒绝。
- **指纹即名单项**：SHA-256 hex 小写是身份模型 subject 的既有形状；配置校验与 WASM 签名的
  parse_hex 同规则（拒大写、拒错长），文档在编译期就拒绝打错字的名单。

## 2. 形状

```
kind: mtls
config:
  fingerprints:            # 必填非空，小写 hex 64 字符
    - "<subject fingerprint>"
    - "..."
```

- `MtlsPlugin { instance, fingerprints: HashSet<String>, rejections }`——HashSet 使名单大小与
  判定成本无关。
- request 阶段：
  ```
  let Some(identity) = ctx.identity() else { 401 auth_missing };
  identity.source() == "mtls" else { 401 auth_missing };
  fingerprints.contains(identity.subject()) else { 403 };
  Outcome::Continue
  ```
- 401/403 的拒绝形状复用 `AuthRejections`/`Rejection`——`403` 形状需核实错误码表是否有既有的
  forbidden 形状可复用（`http_g4`/错误码表），无则按同模式新增。

## 3. 文件落点

- `crates/nico-plugins/src/mtls.rs`（新）— spec 编译 + plugin 实现 + 指纹校验；
- `crates/nico-plugins/src/lib.rs` — builtin registry 注册 `mtls` kind；
- `crates/nico-plugins/src/spec.rs`（或 compile）— `kind: mtls` 的 config 字段映射；
- 测试（单测 + E2E `tls_mtls.rs` 扩展）+ README 插件表。

## 4. 测试

- 单元：名单内 Continue、名单外 403、无身份 401、非 mtls 来源 401、配置校验（大写/错长/空拒）。
- E2E（tls_mtls.rs 扩展）：route 挂 `kind: mtls` 插件——client-valid（在名单）200、
  client.pem（不在名单，尽管链验证通过）403。
