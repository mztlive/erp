# erp-read-inventory

库存调整详情通过 [InventoryAdjustmentReadService](src/inventory_center/detail.rs) 读取。在同一快照内校验授权，读取单据、明细、过账流水和审批事实。命令收据指定审批实例和主题版本时，须按该实例和版本读取。 提交资格由库存域校验，撤回资格和运行身份由工作流域校验。
