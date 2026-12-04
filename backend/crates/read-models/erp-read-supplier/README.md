# erp-read-supplier

供应商供给、连接、履约及结算的查询使用 [supplier_center](src/supplier_center/mod.rs)。门户会话、商务资料、申请及目录查询使用 [supplier_portal](src/supplier_portal/mod.rs)。

调用方直接依赖本 crate。[门户目录](src/portal_catalog/mod.rs) 只返回当前供应商可见的 SKU 与生效图片。供给列表按商品域读取当前分类链，按采购域规则匹配负责人。工作项授权使用[工作项授权端口](../../domains/erp-workflow/src/ports/work_item_authorization.rs)。查询须沿调用方的执行器执行既有授权、筛选与交付复验。
