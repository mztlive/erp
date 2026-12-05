# erp-read-inventory

[InventoryLedgerReadService](src/inventory_center/mod.rs) 提供库存余额列表和详情、流水、预占与库存调整列表。各入口在同一授权快照分页、计数和补齐仓库、SKU、采购收货单号或人员等展示事实，并在交付前复验授权。余额创建调整动作使用独立的仓库资格检查。

库存调整详情通过 [InventoryAdjustmentReadService](src/inventory_center/detail.rs) 读取。在同一快照内校验授权，读取单据、明细、过账流水和审批事实。命令收据指定审批实例和主题版本时按该实例和版本读取。提交资格由库存域校验，撤回资格和运行身份由工作流域校验。
