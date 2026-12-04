# erp-read-catalog

本库组合商品、供应商和供给的公开事实，支持可售查询、配送覆盖重算、采购批量选源和供应商门户目录及图片。所有查询沿用调用方执行器。授权和写入由各自调用入口负责。

- [商品与供给查询](src/catalog_supply/mod.rs) 提供公司商品和可售商品聚合。
- [配送覆盖](src/delivery_coverage.rs) 计算生效供给的覆盖范围及下一次变更日。
- [采购选源事实](src/creation_basis/repository.rs) 批量读取有效供给、当前修订、可供状态和供应商事实。
- [供应商门户目录](src/portal_catalog/mod.rs) 读取定向开放的 SKU 及当前生效图片，投影对外可见字段。
