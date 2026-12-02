# mtls 客户端证书授权插件

## Goal

`mtls` 认证插件 kind：按**客户端证书指纹白名单**做准入判定。消费 request_filter 阶段已注入的
`authn=mtls` 身份（subject = 证书 SHA-256 指纹），连接方的指纹不在名单内返回 `403`。

## Background（仓库事实）

- mtls 身份在插件链**之前**注入（`request_filter` 读 `ssl_digest.cert_digest`），first-writer-wins
  意味着插件不能重写它——本插件是**准入判定**（authorization over an existing identity），不是
  第二次认证。
- 既有插件模板：`jwt.rs`（request 阶段、`ctx.set_identity`、rejection 形状）与
  `api_key.rs`（条目列表 + materialized secrets）。
- `PluginContext` 未暴露连接 TLS 事实——但**不需要**：指纹已在 identity.subject 里，插件读
  `ctx.identity()` 即可。需确认 PluginContext 有 identity 读访问器（`identity()`）。
- 拒绝形状：`AuthRejections`（missing/invalid → 401 + `x-nico-error-code`）——本插件语义是
  "身份已知但不被授权"，对齐 `403 forbidden`（错误码表已有该形状需核实）。

## Requirements（草案，待审阅）

### R1 插件 kind

- `kind: mtls`，config：`fingerprints: [<sha256 hex, 小写>]`（必填非空）。
- request 阶段：`ctx.identity()` 为 `source == "mtls"` 且 subject 在名单 → `Continue`；
  identity 缺失或非 mtls → `401 auth_missing` 形状（连接方没出示证书；与"出示了但不被授权"
  区分）；subject 不在名单 → `403`。
- 首个建立身份者仍是 mtls 注入本身——本插件永不 `set_identity`。

### R2 配置校验

- 指纹必须是小写 hex、64 字符；编译期拒绝大写/错长（与 WASM 签名的 parse_hex 同规则）。
- 空 `fingerprints` 拒绝。

### R3 观测

- 拒绝走既有 rejection 指标/日志形状（与 jwt/api_key 一致），无新指标。

## Acceptance Criteria

- [ ] 插件注册进 builtin registry；schema 解析与指纹校验（大小写/长度）。
- [ ] 单元：名单内 Continue、名单外 403、无身份 401、非 mtls 来源 401。
- [ ] E2E：mtls listener + mtls 插件——名单内证书 200，名单外证书 403。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵全绿。

## Out of Scope

- DN/主题匹配（指纹已是不含 PII 的稳定标识）。
- 动态名单（reload 随文档发布自然更新）。

## Open Questions

（无。401/403 的分工由"没出示 vs 出示了但不被授权"决定。）
