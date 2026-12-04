# erp-read-sales-order

| 场景 | 调用要求 |
| --- | --- |
| 销售单列表、详情和导出 | 使用 [SalesOrderReadService](src/sales_center/order/mod.rs)。列表和导出共用授权范围、分页版本及交付复验，详情按可见权限补齐采购与审批信息。 |
| 销售变更 | 使用 [SalesChangeReadService](src/sales_center/review/mod.rs)。基于变更审批及采购读取权限交付明细和处理进度。 |
| 采购费用来源销售单 | 使用 [ExpenseSourceReadService](src/sales_center/expense_source.rs) 检索可选销售单，并在提交事务内复验采购创建资格和销售单生效状态。 |

销售单详情和销售变更预判须在详情授权的执行器中读取销售、采购、库存、目录及退货记录，并按采购领域的覆盖规则计算结果。
