# mtls 客户端证书授权插件 — 实施清单

## 阶段 1：插件（nico-plugins）

- [ ] `mtls.rs`：spec 编译（指纹小写 hex 64 校验、空名单拒绝）+ `MtlsPlugin`（request 阶段
      判定）+ 拒绝形状。
- [ ] `lib.rs`：builtin registry 注册 `mtls`。
- [ ] 单元测试：Continue/403/401 两形状/配置校验。

## 阶段 2：E2E + 文档

- [ ] E2E（tls_mtls.rs 扩展）：名单内 200、名单外 403。
- [ ] README：插件表与 `kind: mtls` 样例。

## 验收

- [ ] fmt/clippy/feature 矩阵/文件预算全绿
