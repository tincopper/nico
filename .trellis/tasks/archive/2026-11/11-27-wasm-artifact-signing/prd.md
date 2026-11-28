# WASM artifact 签名与供应链治理

## Goal

让 `kind: wasm` 的 artifact 加载可被部署方**验证后再编译**：摘要 pin 与 HMAC-SHA256 签名在发布期
校验，任何验证失败拒绝发布（LKG 保持服务），签名密钥经既有 credential 引用（`env:`/`file:`）作为
信任根——补上 WASM 里程碑 R4 明确另立的"签名与供应链校验"。

## Background

- M1 PRD（11-23-wasm-plugins R4）明确把"签名与供应链校验（路径+哈希 pin 已够 M1，签名另立）"
  排除；当前 `WasmFactory::build` 直接 `fs::read(config.module)` 编译，无任何验证。
- 设计文档 §11 约束：版本/签名/权限/资源限制由 `nico-wasm` 层负责，不污染 `nico-core`/`nico-http`。
- 可复用既有件：`sha2`/`hmac`/`subtle` 已在 nico-plugins（JWT HS256 同款）；credential 引用读取
  （`env:`/`file:`）在 `compile/credentials.rs`（materialize 语义与错误形状）；验证失败 → 发布拒绝
  （LKG 保持）是插件域既有规则。
- 测试 fixture：`.wat` 经 `wat` crate 测试期编译（CI 保持纯 Rust），编译产物字节即签名对象。

## Requirements

### R1 配置面（`plugins[].config` 新增三个可选字段）

- `sha256`：64 字符小写 hex 摘要 pin。存在时发布期对 artifact 字节计算 SHA-256 并比较，
  不匹配拒绝发布。
- `signature`：256 字符小写 hex 的 HMAC-SHA256 签名（对 artifact 全字节）。存在时要求同 mapping
  内 `key_ref`。
- `key_ref`：签名密钥引用（`env:`/`file:`），复用 `compile/credentials` 的 materialize 语义
  （含 MAX_SECRET_BYTES 上界、固定错误句、值绝不进日志）。仅在 `signature` 存在时读取；
  两者同时出现时先验摘要后验签名（摘要失败即拒绝，不再读密钥）。
- 校验顺序固定：`module` 读取 → `sha256` → `signature` → `compile`。
- `deny_unknown_fields` 不适用（config 是透传 JSON mapping），未知字段仍按既有 spec 规则；
  新字段校验命名 `plugins[].config.sha256` / `.signature` / `.key_ref`。

### R2 验证语义

- hex 解析失败（长度错、非小写 hex）→ 发布拒绝点名字段，不作"未配置"处理。
- 摘要/签名比较用 `subtle` 常时时间比较（与 JWT/API-key 同规则）。
- HMAC key 是**原始字节**（不 trim、不 hex-decode），与 JWT credential 惯例一致。
- 验证失败错误只含字段名与失败类别，绝不包含 artifact 字节、密钥字节或计算出的摘要值。
- `key_ref` 无 `signature` 时是配置错误（key_ref 单独出现无法验证任何东西）→ 发布拒绝。

### R3 供应链边界

- 验证只在发布期一次（compile-once 模型不变，请求路径零新增开销）。
- 签名密钥随 publication 物化，跨 reload 继承由既有 PluginRuntime 规则决定（本任务不改变）。
- 验证失败的失败形状与"artifact 读不到/编译失败"一致：发布拒绝、LKG 保持服务。

## Acceptance Criteria

- [ ] `sha256` 匹配通过 / 不匹配拒绝并点名 `plugins[].config.sha256`。
- [ ] `signature` + `key_ref` 有效签名通过；篡改 artifact 一个字节即拒绝点名
      `plugins[].config.signature`；密钥引用读不到拒绝（固定句，无值泄漏）。
- [ ] hex 格式错误拒绝；`key_ref` 无 `signature` 拒绝；顺序（摘要失败不读密钥）有断言。
- [ ] 常时时间比较（`subtle`）用于两个比较。
- [ ] E2E：合法签名 artifact 的插件正常加载服务（沿用现有 wasm E2E 形状加签名字段）。
- [ ] 全树 ≤500 行、五条基线、feature 矩阵（wasm on/off）全绿。

## Out of Scope

- ed25519/证书链/透明日志等非对称方案（HMAC-SHA256 与现有对称密钥基建同构）。
- 请求期重验、artifact 热重载（compile-once 不变）。
- 远程 artifact 拉取。

## Open Questions

（无。方案由既有依赖与 credential 基建决定。）
