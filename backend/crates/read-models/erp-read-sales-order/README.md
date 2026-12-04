# erp-read-sales-order

| 场景 | 调用要求 |
| --- | --- |
| 销售单列表、详情和导出 | 使用 [SalesOrderReadService](src/sales_center/order/mod.rs)。列表和导出共用授权范围、分页版本及交付复验，详情按可见权限补齐采购与审批信息。 |
| 销售变更 | 使用 [SalesChangeReadService](src/sales_center/review/mod.rs)。基于变更审批及采购读取权限交付明细和处理进度。 |
| 审批资料和抄送 | 通过[审批资料入口](src/sales_center/approval_materials.rs)校验实例或抄送权限，再读取对应版本的销售提交和来源资料。 |
