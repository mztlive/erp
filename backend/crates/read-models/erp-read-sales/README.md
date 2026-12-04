# erp-read-sales

销售售前的 HTTP 查询、询价报价导入及选品改价编排直接使用以下入口。

| 场景 | 调用要求 |
| --- | --- |
| 销售询价与采购询价任务 | 使用 `InquiryReadService`。销售按询价可见范围读取销售视图，采购按责任任务读取采购视图。读取内部报价或费用依据时须校验对应权限，费用依据还须指定反馈轮次。[询价查询](src/inquiry/mod.rs) |
| 选品册与销售方案 | 使用 `SalesSelectionReadService` 查询列表和详情。在同一快照按对象授权读取数据，交付前复验原凭证。[选品查询](src/selection/mod.rs) |
| 选品参考价 | 将已授权的选品册详情和当前执行器传入 `enrich_selection_prices`。优先采用册内快照，历史册按原修订补齐，缺失参考价保留为空。[参考价读取](src/selection_pricing.rs) |
