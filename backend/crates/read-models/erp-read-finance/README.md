# erp-read-finance

`erp-http-trade` 通过本库读取成本台账与销售单附加费用。

| 查询 | 服务入口 | 读取范围 |
| --- | --- | --- |
| 成本列表 | `CostReadModel::list` | 按成本列表权限读取，先裁剪可见份额，再计算总数和分页。 |
| 成本详情 | `CostReadModel::detail` | 按成本详情权限读取指定成本及可见分配行。 |
| 成本分配列表 | `CostReadModel::allocations` | 按成本分配列表权限返回符合筛选条件的可见分配行。 |
| 销售单附加费用 | `SalesExtraCostReadModel::list` | 在同一事务校验成本列表资格和销售单详情范围，合并财务登记与采购费用行，复验凭证后返回待发生、已发生合计。 |

成本台账按可见销售单的成本分配展示金额。读取整笔及未分配成本须具备该笔成本的财务整账资格。交付前须在独立事务复核授权及完整候选事实版本。列表续页须回传 `scope_version`，范围发生变化时从首页重查。[成本台账](src/cost.rs)

销售单附加费用按指定销售单归集。财务过账、采购审批与经营盈亏直接复用共享费用事实。[附加费用查询](src/extra_cost.rs) · [共享费用事实](../erp-read-models/src/finance/extra_cost.rs)
