# erp-read-catalog

本库组合商品、供应商和供给的公开事实，支持可售查询、配送覆盖重算和询价模板的商品选择。商品中心独立查询建立授权快照，其他查询沿用调用方执行器。

- [商品中心](src/catalog_center/mod.rs) 读取可见商品、可售 SKU 和配送覆盖，按当前快照校验权限，支持采购负责人筛选。
- [商品与供给查询](../../orchestration/erp-supplier-catalog/src/catalog_supply/mod.rs) 提供公司商品和可售商品聚合。
- [配送覆盖](src/delivery_coverage.rs) 计算生效供给的覆盖范围及下一次变更日。
- [询价模板商品](src/catalog_center/inquiry_template.rs) 按勾选顺序整批校验可售资格，仅输出对客字段。
