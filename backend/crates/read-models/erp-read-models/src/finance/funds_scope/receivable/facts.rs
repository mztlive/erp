//! 同一应收快照的核销净额与当前页分录事实。

mod order_guard;
mod overdue;

use std::collections::{BTreeSet, HashMap};

use erp_core::common::time::BusinessDate;
use erp_core::ids::{ReceivableAccountId, ReceivableEntryId};
use erp_core::money::Amount;
use erp_finance::dto::receivable::ReceivableEntryView;
use erp_finance::entity::receivable::{EntryDirection, ReceiptAllocation, ReceivableEntry};
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use persistence_core::Executor;

use super::super::authorization::FundsAccess;
use super::super::receivable_display::entry_view;
use crate::Result;

/// 每个子账的净核销额和逾期额；只有当前页保留分录视图以限制内存占用。
#[derive(Default)]
pub(super) struct ReceivableFacts {
    overdue_by_account: HashMap<String, Amount>,
    shares: HashMap<String, Amount>,
    entries: HashMap<String, Vec<ReceivableEntryView>>,
}

impl ReceivableFacts {
    // 处理应收子账时，合并当前页之外的子账事实；调用方保证每个子账只装载一批。
    #[cfg(test)]
    pub(super) fn extend(&mut self, other: Self) {
        self.overdue_by_account.extend(other.overdue_by_account);
        self.shares.extend(other.shares);
        self.entries.extend(other.entries);
    }

    // 处理应收子账时，给出该子账净额；无分录或无核销分配均为零。
    //
    // 调用参数：
    // * `account_id` - 应收子账主键。
    //
    // 已装载的净核销额；没有记录时返回零金额。
    pub(super) fn share(&self, account_id: &str) -> Amount {
        self.shares.get(account_id).copied().unwrap_or_else(Amount::zero)
    }

    pub(super) fn overdue(&self, account_id: &str) -> Amount {
        self.overdue_by_account.get(account_id).copied().unwrap_or_else(Amount::zero)
    }

    // 处理应收子账时，取走当前页分录，沿用按来源序号稳定排序的展示口径。
    //
    // 调用参数：
    // * `account_id` - 应收子账主键。
    //
    // 移出该子账的分录视图，并按 `source_sequence` 排序；没有分录时为空。
    pub(super) fn take_entries(&mut self, account_id: &str) -> Vec<ReceivableEntryView> {
        let mut entries = self.entries.remove(account_id).unwrap_or_default();
        entries.sort_by_key(|entry| entry.source_sequence);
        entries
    }

    // 组装应收子账时，单子账原查询结果按原返回顺序逐笔折叠，不按动作或分录重组运算。
    fn append_allocations(&mut self, account_id: &str, allocations: Vec<ReceiptAllocation>) {
        let mut net = Amount::zero();
        for allocation in allocations {
            net = allocation.allocation_action.apply_to_net(net, allocation.allocated_amount);
        }
        self.shares.insert(account_id.to_string(), net);
    }

    // 组装应收子账时，同批分配按原返回流归入其真实子账，保持每个子账的逐笔金额顺序。
    fn append_batch_allocations(
        &mut self,
        account_ids: &[String],
        entries: &[ReceivableEntry],
        allocations: Vec<ReceiptAllocation>,
    ) -> BTreeSet<String> {
        let account_of = entries
            .iter()
            .map(|entry| (entry.base.id.as_str(), entry.receivable_account_id.as_ref()))
            .collect::<HashMap<_, _>>();
        let mut grouped: HashMap<String, Vec<ReceiptAllocation>> = HashMap::new();
        for allocation in allocations {
            if let Some(account) = account_of.get(allocation.receivable_entry_id.as_ref()) {
                grouped.entry((*account).to_owned()).or_default().push(allocation);
            }
        }

        let mut fallback = BTreeSet::new();
        for account in account_ids {
            let allocations = grouped.remove(account).unwrap_or_default();
            if order_guard::order_independent(
                allocations.iter().map(|allocation| allocation.allocated_amount),
            ) {
                self.append_allocations(account, allocations);
            } else {
                fallback.insert(account.clone());
            }
        }
        fallback
    }

    // 组装应收子账时，当前页的批量分录按仓储返回顺序保留，稳定排序仅在生成展示时执行。
    fn append_entries(&mut self, entries: Vec<ReceivableEntry>, display_ids: &BTreeSet<String>) {
        for entry in entries {
            if display_ids.contains(entry.receivable_account_id.as_ref()) {
                self.entries
                    .entry(entry.receivable_account_id.to_string())
                    .or_default()
                    .push(entry_view(entry));
            }
        }
    }
}

// 处理应收子账时，逐子账收集完整分录集合，保留批量返回流的子账内顺序，不扩大核销查询边界。
fn entry_ids_by_account(entries: &[ReceivableEntry]) -> HashMap<String, Vec<ReceivableEntryId>> {
    let mut ids: HashMap<String, Vec<ReceivableEntryId>> = HashMap::new();
    for entry in entries {
        ids.entry(entry.receivable_account_id.to_string())
            .or_default()
            .push(ReceivableEntryId::new(entry.base.id.clone()));
    }
    ids
}

impl FundsAccess {
    // 处理应收子账时，本次事务批量装载分录，核销按同批完整分录一次查询；页行与汇总共享事实。
    //
    // 调用参数：
    // * `account_ids` - 已授权、已筛选的全部子账
    // * `display_ids` - 需要返回分录的当前页子账
    // * `executor` - 本次快照事务，不跨快照复用
    //
    // 返回全部子账净额和当前页分录；分录每批最多 500 个子账，核销每批一次读取。
    //
    // 读取失败时返回仓储错误；金额溢出语义沿用原逐笔折叠。
    pub(super) async fn receivable_facts(
        &self,
        account_ids: &[String],
        display_ids: &BTreeSet<String>,
        executor: &mut dyn Executor,
    ) -> Result<ReceivableFacts> {
        let mut facts = ReceivableFacts::default();
        let today = BusinessDate::today();
        for chunk in account_ids.chunks(500) {
            let ids = chunk.iter().map(ReceivableAccountId::new).collect::<Vec<_>>();
            let entries = self.db.receivable_entries().find_entries_by_accounts(&ids, executor).await?;
            let ids = entry_ids_by_account(&entries);
            let keys =
                chunk.iter().filter_map(|account| ids.get(account)).flatten().cloned().collect::<Vec<_>>();
            let allocations =
                self.db.receipt_allocations().find_allocations_by_entries(&keys, executor).await?;

            let decreases = entries
                .iter()
                .filter(|entry| entry.direction == EntryDirection::Decrease)
                .map(|entry| ReceivableEntryId::new(&entry.base.id))
                .collect::<Vec<_>>();
            let offsets =
                self.db.receivable_entry_offsets().find_offsets_by_decreases(&decreases, executor).await?;
            facts.overdue_by_account.extend(
                overdue::by_account(&entries, &allocations, &offsets, today)
                    .into_iter()
                    .map(|(account, amount)| (account.to_owned(), amount)),
            );

            let fallback = facts.append_batch_allocations(chunk, &entries, allocations);
            for account in chunk.iter().filter(|account| fallback.contains(*account)) {
                let keys = ids.get(account).map(Vec::as_slice).unwrap_or_default();
                let original =
                    self.db.receipt_allocations().find_allocations_by_entries(keys, executor).await?;
                facts.append_allocations(account, original);
            }

            facts.append_entries(entries, display_ids);
        }
        Ok(facts)
    }
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_core::common::stable::StableBase;
    use erp_core::common::time::{BusinessDate, Instant};
    use erp_core::ids::{CustomerAccountId, CustomerReceiptId, PartyId, ReceiptAllocationId, SalesOrderId};
    use erp_finance::entity::receivable::{
        AllocationAction, EntryDirection, ReceivableAccountStatus, ReceivableEntryType,
    };
    use erp_finance::repository::receivable::ReceivableAccountRow;
    use erp_sales::entity::sales_order::{BusinessType, OriginSystem, SalesOrder, SalesOrderData};

    use super::super::super::repository::accounts::{AccountPageRow, AccountSource, AccountSummaryRow};
    use super::super::list::{receivable_page_rows, receivable_summary};
    use super::*;

    // 处理应收子账时，测试使用真实分配金额进入生产顺序证明。
    fn guard_for_test(rows: &[ReceiptAllocation]) -> bool {
        order_guard::order_independent(rows.iter().map(|row| row.allocated_amount))
    }

    // 处理应收子账时，生成来自仓储的有效分录事实。
    fn entry(id: &str, account: &str, sequence: u32) -> ReceivableEntry {
        ReceivableEntry {
            base: BaseModel { id: id.into(), ..BaseModel::fake() },
            receivable_account_id: ReceivableAccountId::new(account),
            entry_type: ReceivableEntryType::Original,
            direction: EntryDirection::Increase,
            amount: "100".parse().unwrap(),
            due_date: BusinessDate::from_ymd(2026, 10, 1).unwrap(),
            source_fact_type: "sales_order".into(),
            source_document_id: "so-1".into(),
            source_revision_id: "rev-1".into(),
            source_sequence: sequence,
            posted_at: Instant::from_unix_secs(1),
        }
    }

    // 处理应收子账时，生成正向或反向分配，不改变存储金额符号。
    fn allocation(entry: &str, action: AllocationAction, amount: &str) -> ReceiptAllocation {
        ReceiptAllocation {
            base: BaseModel::fake(),
            customer_receipt_id: CustomerReceiptId::new("r-1"),
            receivable_entry_id: ReceivableEntryId::new(entry),
            allocation_seq: 1,
            allocation_action: action,
            allocated_amount: amount.parse().unwrap(),
            allocated_at: Instant::from_unix_secs(1),
            reverses_allocation_id: (action == AllocationAction::Reverse)
                .then(|| ReceiptAllocationId::new("original")),
        }
    }

    // 处理应收子账时，生成实际分页组装所需的仓储投影行。
    fn account(id: &str, order: &str, gross: &str) -> ReceivableAccountRow {
        let zero = Amount::zero();
        ReceivableAccountRow {
            id: id.into(),
            stable: StableBase::new(ReceivableAccountStatus::Open, "register"),
            sales_order_id: order.into(),
            account_seq: 1,
            customer_id: "customer".into(),
            counterparty_party_id: "party".into(),
            gross_total: gross.parse().unwrap(),
            settled_total: zero,
            open_total: gross.parse().unwrap(),
            over_settled_total: zero,
            invoiceable_total: gross.parse().unwrap(),
            invoiced_total: zero,
            open_invoiceable_total: gross.parse().unwrap(),
            over_invoiced_total: zero,
            version: 7,
            created_at: 1,
        }
    }

    // 处理应收子账时，生成已通过授权的真实销售来源实体。
    fn order(id: &str, owner: &str) -> SalesOrder {
        SalesOrder::new(
            SalesOrderId::new(id),
            SalesOrderData {
                sales_owner_user_id: owner.into(),
                business_org_unit_id: "org".into(),
                order_no: format!("SO-{id}"),
                business_type: BusinessType::GoodsService,
                origin_system: OriginSystem::Erp,
                source_identity_id: None,
                customer_id: CustomerAccountId::new("customer"),
                contract_id: None,
                settlement_party_id: PartyId::new("party"),
                source_status_code: None,
            },
            owner,
        )
        .unwrap()
    }

    // 验证应收子账：页行取走分录后，汇总仍使用同一净额并覆盖全部匹配行。
    #[test]
    fn batched_receivable_facts_page_and_summary_share_net_amounts_without_reloading() {
        let rows = [account("a", "so-a", "100"), account("b", "so-b", "60")];
        let orders: HashMap<String, SalesOrder> =
            HashMap::from([("so-a".into(), order("so-a", "owner")), ("so-b".into(), order("so-b", "owner"))]);
        let mut facts = ReceivableFacts::default();
        facts.append_allocations(
            "a",
            vec![
                allocation("a-1", AllocationAction::Apply, "70.01"),
                allocation("a-1", AllocationAction::Reverse, "20"),
            ],
        );
        facts.append_entries(vec![entry("a-1", "a", 1)], &BTreeSet::from(["a".into()]));

        let page_rows = rows
            .iter()
            .map(|row| {
                let order = &orders[&row.sales_order_id];
                AccountPageRow {
                    row: row.clone(),
                    source: AccountSource {
                        id: order.base.id.clone(),
                        owner_user_id: Some(order.sales_owner_user_id.clone()),
                        business_org_unit_id: order.business_org_unit_id.clone(),
                        version: order.base.version,
                        document_no: order.order_no.clone(),
                    },
                }
            })
            .collect::<Vec<_>>();
        let summary_rows = rows
            .iter()
            .map(|row| AccountSummaryRow {
                id: row.id.clone(),
                order_id: row.sales_order_id.clone(),
                owner_user_id: Some(orders[&row.sales_order_id].sales_owner_user_id.clone()),
                gross_total: row.gross_total,
                settled_total: row.settled_total,
                open_total: row.open_total,
            })
            .collect::<Vec<_>>();

        let page = receivable_page_rows(&page_rows[..1], &mut facts);
        let mut rest = ReceivableFacts::default();
        rest.append_allocations("b", vec![allocation("b-1", AllocationAction::Apply, "20.02")]);
        facts.extend(rest);
        let summary = receivable_summary(&summary_rows, &facts, "v").unwrap();

        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, "a");
        assert_eq!(page[0].sales_order_no, "SO-so-a");
        assert_eq!(page[0].sales_owner_user_id.as_deref(), Some("owner"));
        assert_eq!(page[0].visible_settled_share, "50.01".parse().unwrap());
        assert_eq!(page[0].gross_total, Some("100".parse().unwrap()));
        assert_eq!(page[0].entries.len(), 1);

        assert_eq!(summary.grouped[0].visible_share, "70.03".parse().unwrap());
        assert_eq!(summary.whole_total, Some("160".parse().unwrap()));
        assert_eq!(summary.scope_version, "v");
        assert_eq!(summary.unassigned, Amount::zero());
    }

    // 验证应收子账：未开票、全额开票与红票冲减后的净额均沿用子账事实，不从应收余额推算。
    #[test]
    fn receivable_page_preserves_invoice_totals_in_response() {
        for (invoiced, remaining) in [("0.00", "165.00"), ("165.00", "0.00"), ("125.00", "40.00")] {
            let mut row = account("a", "so-a", "200.00");
            row.invoiceable_total = "165.00".parse().unwrap();
            row.invoiced_total = invoiced.parse().unwrap();
            row.open_invoiceable_total = remaining.parse().unwrap();
            let source = AccountSource {
                id: "so-a".into(),
                owner_user_id: Some("owner".into()),
                business_org_unit_id: "org".into(),
                version: 1,
                document_no: "SO-A".into(),
            };
            let page =
                receivable_page_rows(&[AccountPageRow { row, source }], &mut ReceivableFacts::default());
            let response = serde_json::to_value(&page[0]).unwrap();
            assert_eq!(response["invoiceable_total"], "165.00");
            assert_eq!(response["invoiced_total"], invoiced);
            assert_eq!(response["open_invoiceable_total"], remaining);
            assert_eq!(response["open_total"], "200.00");
        }
    }

    #[test]
    fn receivable_page_returns_excess_totals_and_return_reduction_entry() {
        let mut row = account("a", "so-a", "60.00");
        row.stable = StableBase::new(ReceivableAccountStatus::OverSettled, "register");
        row.settled_total = "100.00".parse().unwrap();
        row.open_total = Amount::zero();
        row.over_settled_total = "40.00".parse().unwrap();
        row.invoiced_total = "90.00".parse().unwrap();
        row.open_invoiceable_total = Amount::zero();
        row.over_invoiced_total = "30.00".parse().unwrap();

        let source = AccountSource {
            id: "so-a".into(),
            owner_user_id: Some("owner".into()),
            business_org_unit_id: "org".into(),
            version: 1,
            document_no: "SO-A".into(),
        };
        let reduction = ReceivableEntry {
            entry_type: ReceivableEntryType::SalesReturnReduction,
            direction: EntryDirection::Decrease,
            amount: "40.00".parse().unwrap(),
            source_fact_type: "sales_return_case".into(),
            source_document_id: "return-a".into(),
            source_revision_id: "return-a".into(),
            ..entry("credit-a", "a", 1)
        };
        let mut facts = ReceivableFacts::default();
        facts.append_entries(vec![reduction], &BTreeSet::from([row.id.clone()]));

        let page = receivable_page_rows(&[AccountPageRow { row, source }], &mut facts);
        let response = serde_json::to_value(&page[0]).unwrap();
        assert_eq!(response["status"], "over_settled");
        assert_eq!(response["over_settled_total"], "40.00");
        assert_eq!(response["over_invoiced_total"], "30.00");
        assert_eq!(response["entries"][0]["entry_type"], "sales_return_reduction");
        assert_eq!(response["entries"][0]["source_document_id"], "return-a");
    }

    // 验证应收子账：单子账核销查询输入只含其完整分录，批量分录读取不合并核销边界。
    #[test]
    fn batched_receivable_facts_keep_complete_single_account_allocation_query_keys() {
        let entries =
            vec![entry("a-2", "a", 2), entry("b-1", "b", 1), entry("a-1", "a", 1), entry("b-2", "b", 2)];
        let mut keys = entry_ids_by_account(&entries);
        let a = keys.remove("a").unwrap();
        let b = keys.remove("b").unwrap();
        assert_eq!(a.iter().map(AsRef::as_ref).collect::<Vec<&str>>(), ["a-2", "a-1"]);
        assert_eq!(b.iter().map(AsRef::as_ref).collect::<Vec<&str>>(), ["b-1", "b-2"]);
        assert!(!keys.contains_key("missing"));
        assert!(entry_ids_by_account(&[]).is_empty());
    }

    // 验证应收子账：单子账净额与当前页分录共享事实，同来源序号保持仓储顺序。
    #[test]
    fn batched_receivable_facts_group_shares_and_keep_page_entries() {
        let mut facts = ReceivableFacts::default();
        facts.append_allocations(
            "a",
            vec![
                allocation("a-1", AllocationAction::Apply, "60.12"),
                allocation("a-2", AllocationAction::Apply, "0.01"),
                allocation("a-1", AllocationAction::Reverse, "10.11"),
            ],
        );
        facts.append_allocations("b", vec![allocation("b-1", AllocationAction::Apply, "40")]);
        facts.append_entries(
            vec![
                entry("a-tie-first", "a", 2),
                entry("b-1", "b", 1),
                entry("a-1", "a", 1),
                entry("a-tie-second", "a", 2),
            ],
            &BTreeSet::from(["a".into()]),
        );
        assert_eq!(facts.share("a"), "50.02".parse().unwrap());
        assert_eq!(facts.share("b"), "40".parse().unwrap());

        let entries = facts.take_entries("a");
        assert_eq!(
            entries.iter().map(|entry| entry.id.as_str()).collect::<Vec<_>>(),
            ["a-1", "a-tie-first", "a-tie-second"]
        );
        assert_eq!(entries[0].amount, "100".parse().unwrap());
        assert_eq!(entries[0].offset_total, Amount::zero());
        assert!(facts.take_entries("b").is_empty());
        assert_eq!(facts.share("a"), "50.02".parse().unwrap());
    }

    // 验证应收子账：批量查询结果按真实分录归账，交错正反流不能混入另一子账。
    #[test]
    fn batch_allocations_group_by_real_entry_and_keep_each_account_order() {
        let mut facts = ReceivableFacts::default();
        let fallback = facts.append_batch_allocations(
            &["a".into(), "b".into(), "empty".into()],
            &[entry("a-1", "a", 1), entry("b-1", "b", 1)],
            vec![
                allocation("a-1", AllocationAction::Apply, "70.01"),
                allocation("b-1", AllocationAction::Apply, "20.02"),
                allocation("a-1", AllocationAction::Reverse, "20"),
                allocation("missing", AllocationAction::Apply, "1000"),
            ],
        );
        assert!(fallback.is_empty());
        assert_eq!(facts.share("a"), "50.01".parse().unwrap());
        assert_eq!(facts.share("b"), "20.02".parse().unwrap());
        assert_eq!(facts.share("empty"), Amount::zero());
        assert_eq!(facts.shares.len(), 3);
    }

    // 验证应收子账：极值不进入新批流折叠，必须由调用方回读原单账 find；常规金额仍批量。
    #[test]
    fn batch_guard_falls_back_before_any_extreme_decimal_operation() {
        let maximum = "79228162514264337593543950335";
        let extreme = vec![
            allocation("e", AllocationAction::Apply, maximum),
            allocation("e", AllocationAction::Reverse, "1"),
            allocation("e", AllocationAction::Apply, "1"),
        ];
        assert!(!guard_for_test(&extreme));
        let mut facts = ReceivableFacts::default();
        let fallback = facts.append_batch_allocations(&["a".into()], &[entry("e", "a", 1)], extreme);
        assert_eq!(fallback, BTreeSet::from(["a".into()]));
        assert!(!facts.shares.contains_key("a"));

        assert!(guard_for_test(&[]));
        assert!(guard_for_test(&[
            allocation("e", AllocationAction::Apply, "12.3400"),
            allocation("e", AllocationAction::Reverse, "0.01")
        ]));
        assert!(guard_for_test(&[allocation(
            "e",
            AllocationAction::Apply,
            "792281625142643375935439503.35"
        )]));
        assert!(!guard_for_test(&[
            allocation("e", AllocationAction::Apply, "792281625142643375935439503.35"),
            allocation("e", AllocationAction::Reverse, "0.01")
        ]));
    }

    // 验证应收子账：空事实、缺失子账和完全反向仍返回零额。
    #[test]
    fn batched_receivable_facts_empty_missing_and_full_reverse_are_zero() {
        let mut facts = ReceivableFacts::default();
        facts.append_allocations("empty", Vec::new());
        facts.append_entries(Vec::new(), &BTreeSet::new());
        assert_eq!(facts.share("empty"), Amount::zero());

        facts.append_allocations(
            "a",
            vec![
                allocation("a-1", AllocationAction::Apply, "9.99"),
                allocation("a-1", AllocationAction::Reverse, "9.99"),
            ],
        );
        assert_eq!(facts.share("a"), Amount::zero());
        assert_eq!(facts.share("missing"), Amount::zero());
        assert!(facts.entries.is_empty());
    }

    // 验证应收子账：单子账核销保留原查询返回顺序，极值边界不按正反动作重组。
    #[test]
    fn batched_receivable_facts_preserve_single_account_order_near_amount_limit() {
        let max = "79228162514264337593543950335";
        let mut facts = ReceivableFacts::default();
        facts.append_allocations(
            "a",
            vec![
                allocation("a-1", AllocationAction::Apply, max),
                allocation("a-1", AllocationAction::Reverse, "1"),
                allocation("a-1", AllocationAction::Apply, "1"),
            ],
        );
        facts.append_allocations(
            "b",
            vec![
                allocation("b-1", AllocationAction::Apply, max),
                allocation("b-1", AllocationAction::Reverse, "1"),
            ],
        );
        assert_eq!(facts.share("a"), max.parse().unwrap());
        assert_eq!(facts.share("b"), max.parse::<Amount>().unwrap().checked_sub("1".parse().unwrap()));
    }

    // 验证应收子账：中间值溢出保持原逐笔运算的失败语义。
    #[test]
    #[should_panic]
    fn batched_receivable_facts_keep_existing_overflow_behavior() {
        let mut facts = ReceivableFacts::default();
        facts.append_allocations(
            "a",
            vec![
                allocation("a-1", AllocationAction::Apply, "79228162514264337593543950335"),
                allocation("a-1", AllocationAction::Apply, "1"),
                allocation("a-1", AllocationAction::Reverse, "1"),
            ],
        );
    }
    #[test]
    fn overdue_balance_respects_due_day_settlements_reversals_and_offsets() {
        use erp_finance::entity::receivable::ReceivableEntryOffset;

        let today: BusinessDate = "2026-10-12".parse().unwrap();
        let mut old = entry("old", "account", 1);
        old.due_date = "2026-10-11".parse().unwrap();
        let mut current = entry("current", "account", 2);
        current.due_date = today;
        let mut future = entry("future", "account", 3);
        future.due_date = "2026-10-13".parse().unwrap();
        let mut decrease = entry("decrease", "account", 4);
        decrease.direction = EntryDirection::Decrease;
        decrease.due_date = old.due_date;

        let offsets = vec![ReceivableEntryOffset {
            base: BaseModel::fake(),
            decrease_entry_id: ReceivableEntryId::new("decrease"),
            increase_entry_id: ReceivableEntryId::new("old"),
            offset_sequence: 1,
            offset_amount: "10.01".parse().unwrap(),
        }];
        let allocations = vec![
            allocation("old", AllocationAction::Apply, "30"),
            allocation("old", AllocationAction::Reverse, "5"),
        ];
        let entries = [old.clone(), current, future, decrease];
        assert_eq!(
            overdue::by_account(&entries, &allocations, &offsets, today),
            HashMap::from([("account", "64.99".parse().unwrap())])
        );
        assert_eq!(old.overdue_balance(today, "100".parse().unwrap(), Amount::zero()), Amount::zero());
        assert_eq!(old.overdue_balance(today, "100".parse().unwrap(), "10".parse().unwrap()), Amount::zero());
        assert!(overdue::by_account(&[], &[], &[], today).is_empty());
    }

    #[test]
    fn receivable_balances_include_matches_beyond_the_display_page() {
        let rows = vec![
            AccountSummaryRow {
                id: "first".into(),
                order_id: "order".into(),
                owner_user_id: None,
                gross_total: "100.01".parse().unwrap(),
                settled_total: "20".parse().unwrap(),
                open_total: "80.01".parse().unwrap(),
            },
            AccountSummaryRow {
                id: "other-page".into(),
                order_id: "order".into(),
                owner_user_id: None,
                gross_total: "65".parse().unwrap(),
                settled_total: "5".parse().unwrap(),
                open_total: "60".parse().unwrap(),
            },
            AccountSummaryRow {
                id: "over-settled".into(),
                order_id: "order".into(),
                owner_user_id: None,
                gross_total: "20.00".parse().unwrap(),
                settled_total: "25.00".parse().unwrap(),
                open_total: Amount::zero(),
            },
        ];
        let facts = ReceivableFacts {
            overdue_by_account: HashMap::from([
                ("other-page".into(), "65.00".parse().unwrap()),
                ("over-settled".into(), "20.00".parse().unwrap()),
            ]),
            ..ReceivableFacts::default()
        };
        let result = receivable_summary(&rows, &facts, "v").unwrap();
        assert_eq!(result.balance_total, Some("140.01".parse().unwrap()));
        assert_eq!(result.overdue_total, Some("60".parse().unwrap()));

        assert_eq!(
            receivable_summary(&[], &ReceivableFacts::default(), "v").unwrap().balance_total,
            Some(Amount::zero())
        );
    }
}
