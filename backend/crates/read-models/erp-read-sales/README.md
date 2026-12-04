# erp-read-sales

销售售前查询和跨域读取销售事实时，使用以下入口。销售单列表、详情和变更使用 [erp-read-sales-order](../erp-read-sales-order/README.md)。

| 场景 | 调用要求 |
| --- | --- |
| 销售询价与采购询价任务 | 使用 `InquiryReadService`。销售按询价可见范围读取销售视图，采购按责任任务读取采购视图。读取内部报价或费用依据时须校验对应权限，费用依据还须指定反馈轮次。[询价查询](src/inquiry/mod.rs) |
| 选品册与销售方案 | 使用 `SalesSelectionReadService` 查询选品册列表、详情及销售方案列表。销售方案详情调用销售域 `SalesSelectionService::proposal_detail`。在同一快照按对象授权读取数据，交付前复验原凭证。[选品查询](src/selection/mod.rs) |
| 选品参考价 | 将已授权的选品册详情和当前执行器传入 `enrich_selection_prices`。优先采用册内快照，历史册按原修订补齐，缺失参考价保留为空。[参考价读取](src/selection_pricing.rs) |
| 销售读取授权 | 调用[销售域授权服务](../../domains/erp-sales/src/service/sales_order/access.rs)取得销售单读取范围，并在交付前沿原执行器复验。按锁定 SKU 修订读取[目录参考价](../../domains/erp-catalog/src/repository/catalog/sku_revision.rs)，由[销售价格投影](../../domains/erp-sales/src/service/sales_order/prices.rs)补齐销售行。 |
| 权限检查与归属 | 使用 [访问检查](src/access_inspection.rs) 检查已接入的销售单资格。首次生效归属使用[销售归属](src/sales_attribution.rs)。 |
| 销售资金进度 | 编排命令调用 `sales_money_progress::load`，在原事务依次读取销售主单、各应收子账余额和未结售后状态，再把结果交给销售域刷新进度。[刷新输入](src/sales_money_progress.rs) · [销售写入](../../domains/erp-sales/src/service/sales_order/progress.rs) |
