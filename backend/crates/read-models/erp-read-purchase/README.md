# erp-read-purchase

[采购中心](src/purchase_center/mod.rs) 提供采购列表、详情、付款来源快照、创建依据与责任规则。列表在授权范围内过滤、排序、计数和分页，并批量补齐本页关联事实。后续页须携带范围版本，交付前复验原凭证及版本指纹。

编排层采集采购覆盖、付款和来源变更事实时，须传入当前执行器。采购来源材料仅开放当前采购内容关联的精确销售版本和已验证文件。

采购对象和付款申请沿同一执行器调用装配的 `RevisionMaterialsReader`，以当前采购行锁定的销售修订读取合同正文及冻结附件。

[采购选源](src/purchase_center/repository/creation_basis.rs) 按 SKU 批量读取有效供给、供应商商务资料和主体名称。

创建依据、配送选项、采购变更与历史直退须通过注入的 `ProcurementCoveragePort` 在调用方执行器中读取覆盖来源。
