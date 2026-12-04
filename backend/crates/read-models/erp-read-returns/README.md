# erp-read-returns

销售退货、采购退货、退款和冲正的跨域只读投影。

审批指派、客户结算覆盖和验收冲正保护仍留在 `erp-read-models`，供更早的编排 crate 使用。修改本 crate 的销售退货查询时，那些编排 crate 不必重编。
