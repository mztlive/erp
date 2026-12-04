//! 销售单回款、开票及关闭状态的刷新。

use async_trait::async_trait;
use erp_core::common::time::Instant;
use erp_core::money::Amount;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::entity::sales_order::{CollectionProgress, FulfillmentProgress, InvoiceProgress, SalesOrder};
use crate::repository::SalesOrderExt;

/// 单个应收子账的余额。零余额子账参与计算，空列表表示尚无子账。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivableBalanceFact {
    pub open_total: Amount,
    pub settled_total: Amount,
    pub over_settled_total: Amount,
    pub open_invoiceable_total: Amount,
    pub invoiced_total: Amount,
    pub over_invoiced_total: Amount,
}

/// 命令在同一事务取得的销售单版本、应收余额和未结售后状态。
#[derive(Debug)]
pub struct MoneyProgressInput {
    pub order: SalesOrder,
    pub accounts: Vec<ReceivableBalanceFact>,
    pub has_open_sales_returns: bool,
}

/// 将资金与履约进度应用到输入的销售单版本。仅当进度或关闭状态变化时按原版本写回。
pub async fn update_sales_order_money_progress(
    db: &Database,
    input: MoneyProgressInput,
    actor_id: String,
    fulfillment: Option<FulfillmentProgress>,
    executor: &mut dyn Executor,
) -> Result<()> {
    refresh_money_progress(db, input, actor_id, fulfillment, executor, Instant::now).await
}

#[async_trait]
trait SalesProgressStore: Send + Sync {
    async fn update(&self, order: &mut SalesOrder, executor: &mut dyn Executor) -> Result<()>;
}

#[async_trait]
impl SalesProgressStore for Database {
    async fn update(&self, order: &mut SalesOrder, executor: &mut dyn Executor) -> Result<()> {
        self.sales_orders().update(order, executor).await?;
        Ok(())
    }
}

async fn refresh_money_progress(
    store: &impl SalesProgressStore,
    input: MoneyProgressInput,
    actor_id: String,
    fulfillment: Option<FulfillmentProgress>,
    executor: &mut dyn Executor,
    now: impl FnOnce() -> Instant + Send,
) -> Result<()> {
    let MoneyProgressInput { mut order, accounts, has_open_sales_returns } = input;
    let collection = CollectionProgress::from_receivable_balances(
        accounts
            .iter()
            .map(|account| (account.open_total, account.settled_total, account.over_settled_total)),
    );
    let invoice = InvoiceProgress::from_receivable_balances(accounts.iter().map(|account| {
        (account.open_invoiceable_total, account.invoiced_total, account.over_invoiced_total)
    }));

    if order.refresh_progress(fulfillment, collection, invoice, has_open_sales_returns, now(), actor_id) {
        store.update(&mut order, executor).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;
    use std::sync::Mutex;

    use erp_core::ids::{CustomerAccountId, PartyId, SalesOrderId};

    use super::*;
    use crate::Error;
    use crate::entity::sales_order::{
        BusinessType, CloseStatus, CommercialStatus, OriginSystem, ReviewStatus, SalesOrderData,
    };

    struct State {
        events: Vec<&'static str>,
        executors: Vec<usize>,
        order: SalesOrder,
        facts: Vec<ReceivableBalanceFact>,
        has_open_sales_returns: bool,
        fail_write: bool,
        writes: Vec<SalesOrder>,
    }

    struct Fixture(Mutex<State>);

    impl Fixture {
        fn new(order: SalesOrder, facts: Vec<ReceivableBalanceFact>) -> Self {
            Self(Mutex::new(State {
                events: Vec::new(),
                executors: Vec::new(),
                order,
                facts,
                has_open_sales_returns: false,
                fail_write: false,
                writes: Vec::new(),
            }))
        }

        async fn run(
            &self,
            executor: &mut dyn Executor,
            fulfillment: Option<FulfillmentProgress>,
            at: Instant,
        ) -> Result<()> {
            let input = {
                let state = self.0.lock().unwrap();
                MoneyProgressInput {
                    order: state.order.clone(),
                    accounts: state.facts.clone(),
                    has_open_sales_returns: state.has_open_sales_returns,
                }
            };
            refresh_money_progress(self, input, "actor-1".into(), fulfillment, executor, || {
                self.0.lock().unwrap().events.push("clock");
                at
            })
            .await
        }

        fn stored(&self) -> SalesOrder {
            self.0.lock().unwrap().order.clone()
        }

        fn assert_events(&self, expected: &[&str]) {
            assert_eq!(self.0.lock().unwrap().events, expected);
        }
    }

    #[async_trait]
    impl SalesProgressStore for Fixture {
        async fn update(&self, order: &mut SalesOrder, executor: &mut dyn Executor) -> Result<()> {
            let mut state = self.0.lock().unwrap();
            state.events.push("sales.write");
            state.executors.push(executor_address(executor));
            state.writes.push(order.clone());
            if state.fail_write {
                return Err(persistence_core::Error::OptimisticLockingError.into());
            }
            state.order = order.clone();
            Ok(())
        }
    }

    /// 非零大小执行器记录访问次数，不构建 MongoDB 客户端或会话。
    use persistence_core::ReadExecutor;

    fn executor_address(executor: &mut dyn Executor) -> usize {
        executor as *mut dyn Executor as *mut () as usize
    }

    fn order() -> SalesOrder {
        let mut order = SalesOrder::new(
            SalesOrderId::new("so-1"),
            SalesOrderData {
                sales_owner_user_id: "admin-1".to_string(),
                business_org_unit_id: "org-sales".to_string(),
                order_no: "SO-1".into(),
                business_type: BusinessType::GoodsService,
                origin_system: OriginSystem::Erp,
                source_identity_id: None,
                customer_id: CustomerAccountId::new("customer-1"),
                contract_id: None,
                settlement_party_id: PartyId::new("party-1"),
                source_status_code: None,
            },
            "creator-1",
        )
        .unwrap();
        order.commercial_status = CommercialStatus::Effective;
        order.stable.status = CommercialStatus::Effective;
        order.review_status = ReviewStatus::Approved;
        order
    }

    fn fact(open: &str, settled: &str, invoiceable: &str, invoiced: &str) -> ReceivableBalanceFact {
        ReceivableBalanceFact {
            open_total: Amount::from_str(open).unwrap(),
            settled_total: Amount::from_str(settled).unwrap(),
            over_settled_total: Amount::zero(),
            open_invoiceable_total: Amount::from_str(invoiceable).unwrap(),
            invoiced_total: Amount::from_str(invoiced).unwrap(),
            over_invoiced_total: Amount::zero(),
        }
    }

    #[tokio::test]
    async fn excess_invoicing_prevents_invoice_progress_completion_until_red_invoiced() {
        let mut over_invoiced = fact("0", "100", "0", "100");
        over_invoiced.over_invoiced_total = Amount::from_str("20").unwrap();
        let fixture = Fixture::new(order(), vec![over_invoiced]);

        fixture
            .run(
                &mut ReadExecutor::default(),
                Some(FulfillmentProgress::Completed),
                Instant::from_unix_secs(600),
            )
            .await
            .unwrap();

        let saved = fixture.stored();
        assert_eq!(saved.invoice_progress, InvoiceProgress::PartiallyInvoiced);
        assert_eq!(saved.collection_progress, CollectionProgress::Settled);
        assert_eq!(saved.close_status, CloseStatus::Closed);

        fixture.0.lock().unwrap().facts[0] = fact("0", "100", "0", "80");
        fixture.run(&mut ReadExecutor::default(), None, Instant::from_unix_secs(700)).await.unwrap();
        assert_eq!(fixture.stored().invoice_progress, InvoiceProgress::Completed);
    }

    #[tokio::test]
    async fn loaded_progress_uses_the_command_executor_and_original_version_for_writing() {
        let mut original = order();
        original.base.version = 23;
        let fixture = Fixture::new(original, vec![fact("0", "100", "0", "100")]);
        let mut executor = ReadExecutor::default();
        let expected_executor = executor_address(&mut executor);
        let at = Instant::from_unix_secs(600);
        fixture.run(&mut executor, Some(FulfillmentProgress::Completed), at).await.unwrap();

        fixture.assert_events(&["clock", "sales.write"]);
        assert_eq!(fixture.0.lock().unwrap().executors, vec![expected_executor]);

        let saved = fixture.stored();
        assert_eq!(saved.fulfillment_progress, FulfillmentProgress::Completed);
        assert_eq!(saved.collection_progress, CollectionProgress::Settled);
        assert_eq!(saved.invoice_progress, InvoiceProgress::Completed);
        assert_eq!(saved.close_status, CloseStatus::Closed);
        assert_eq!(saved.closed_at, Some(at));
        assert_eq!(saved.stable.updated_by, "actor-1");
        assert_eq!(saved.base.version, 23);
    }

    #[tokio::test]
    async fn excess_receipt_prevents_collection_settlement_until_refunded() {
        let mut over_settled = fact("0", "100", "0", "100");
        over_settled.over_settled_total = Amount::from_str("20").unwrap();
        let mut order = order();
        order.fulfillment_progress = FulfillmentProgress::Completed;
        order.collection_progress = CollectionProgress::Settled;
        order.invoice_progress = InvoiceProgress::Completed;
        order.close_status = CloseStatus::Closed;
        order.closed_at = Some(Instant::from_unix_secs(100));
        let fixture = Fixture::new(order, vec![fact("0", "50", "0", "50"), over_settled]);

        fixture.run(&mut ReadExecutor::default(), None, Instant::from_unix_secs(600)).await.unwrap();

        let saved = fixture.stored();
        assert_eq!(saved.collection_progress, CollectionProgress::PartiallyCollected);
        assert_eq!(saved.invoice_progress, InvoiceProgress::Completed);
        assert_eq!(saved.close_status, CloseStatus::Closeable);
        assert_eq!(saved.closed_at, None);

        fixture.0.lock().unwrap().facts[1] = fact("0", "80", "0", "100");
        let refunded_at = Instant::from_unix_secs(700);
        fixture.run(&mut ReadExecutor::default(), None, refunded_at).await.unwrap();

        let saved = fixture.stored();
        assert_eq!(saved.collection_progress, CollectionProgress::Settled);
        assert_eq!(saved.close_status, CloseStatus::Closed);
        assert_eq!(saved.closed_at, Some(refunded_at));
    }

    #[tokio::test]
    async fn changed_progress_write_failure_remains_a_conflict() {
        let original = order();
        let fixture = Fixture::new(original.clone(), vec![fact("0", "100", "0", "100")]);
        fixture.0.lock().unwrap().fail_write = true;
        let error =
            fixture.run(&mut ReadExecutor::default(), None, Instant::from_unix_secs(600)).await.unwrap_err();
        assert!(matches!(error, Error::ConflictError(message)
            if message == "当前资料已有更新版本，请刷新核对后再试"));
        fixture.assert_events(&["clock", "sales.write"]);
        let state = fixture.0.lock().unwrap();
        assert_eq!(state.writes.len(), 1);
        assert_eq!(state.writes[0].collection_progress, CollectionProgress::Settled);
        assert_eq!(state.order, original);
    }

    #[tokio::test]
    async fn unchanged_progress_does_not_write_or_touch_the_order() {
        let mut original = order();
        original.fulfillment_progress = FulfillmentProgress::Completed;
        original.collection_progress = CollectionProgress::Settled;
        original.invoice_progress = InvoiceProgress::Completed;
        original.close_status = CloseStatus::Closed;
        original.closed_at = Some(Instant::from_unix_secs(100));
        let fixture = Fixture::new(original.clone(), vec![fact("0", "100", "0", "100")]);
        fixture.run(&mut ReadExecutor::default(), None, Instant::from_unix_secs(600)).await.unwrap();
        fixture.assert_events(&["clock"]);
        assert!(fixture.0.lock().unwrap().writes.is_empty());
        assert_eq!(fixture.stored(), original);
    }

    #[tokio::test]
    async fn balance_matrix_preserves_empty_zero_partial_complete_and_independent_progress() {
        let cases = [
            (Vec::new(), CollectionProgress::NotCollected, InvoiceProgress::NotInvoiced),
            (vec![fact("0", "0", "0", "0")], CollectionProgress::Settled, InvoiceProgress::Completed),
            (
                vec![fact("100", "0", "100", "0"), fact("0", "0", "0", "0")],
                CollectionProgress::NotCollected,
                InvoiceProgress::NotInvoiced,
            ),
            (
                vec![fact("100", "0", "100", "0")],
                CollectionProgress::NotCollected,
                InvoiceProgress::NotInvoiced,
            ),
            (
                vec![fact("50", "50", "50", "50")],
                CollectionProgress::PartiallyCollected,
                InvoiceProgress::PartiallyInvoiced,
            ),
            (
                vec![fact("0", "100", "0", "100"), fact("0", "30", "0", "30")],
                CollectionProgress::Settled,
                InvoiceProgress::Completed,
            ),
            (
                vec![fact("0", "100", "50", "50")],
                CollectionProgress::Settled,
                InvoiceProgress::PartiallyInvoiced,
            ),
            (
                vec![fact("50", "50", "0", "100")],
                CollectionProgress::PartiallyCollected,
                InvoiceProgress::Completed,
            ),
        ];

        for (facts, collection, invoice) in cases {
            let fixture = Fixture::new(order(), facts);
            fixture
                .run(
                    &mut ReadExecutor::default(),
                    Some(FulfillmentProgress::PartiallyFulfilled),
                    Instant::from_unix_secs(600),
                )
                .await
                .unwrap();
            let saved = fixture.stored();
            assert_eq!(saved.collection_progress, collection);
            assert_eq!(saved.invoice_progress, invoice);
            assert_eq!(saved.fulfillment_progress, FulfillmentProgress::PartiallyFulfilled);
            assert_ne!(saved.close_status, CloseStatus::Closed);
            assert!(saved.closed_at.is_none());
        }
    }

    #[tokio::test]
    async fn zero_gross_and_settled_plus_zero_accounts_auto_close_when_fulfilled() {
        let at = Instant::from_unix_secs(600);
        // 100% 退货/退款/红冲归零子账在履约完成后应自动关闭（与 closure.rs 零额兜底一致）。
        let zero_only = Fixture::new(order(), vec![fact("0", "0", "0", "0")]);
        zero_only.run(&mut ReadExecutor::default(), Some(FulfillmentProgress::Completed), at).await.unwrap();
        let saved_zero = zero_only.stored();
        assert_eq!(saved_zero.collection_progress, CollectionProgress::Settled);
        assert_eq!(saved_zero.invoice_progress, InvoiceProgress::Completed);
        assert_eq!(saved_zero.close_status, CloseStatus::Closed);
        assert_eq!(saved_zero.closed_at, Some(at));

        // 已结清子账 + 归零子账同样开放余额全为零，履约完成后应自动关闭。
        let mixed = Fixture::new(order(), vec![fact("0", "100", "0", "100"), fact("0", "0", "0", "0")]);
        mixed.run(&mut ReadExecutor::default(), Some(FulfillmentProgress::Completed), at).await.unwrap();
        let saved_mixed = mixed.stored();
        assert_eq!(saved_mixed.collection_progress, CollectionProgress::Settled);
        assert_eq!(saved_mixed.invoice_progress, InvoiceProgress::Completed);
        assert_eq!(saved_mixed.close_status, CloseStatus::Closed);
        assert_eq!(saved_mixed.closed_at, Some(at));

        // 尚无应收子账的订单不得因空列表误判已结清或关闭。
        let empty = Fixture::new(order(), Vec::new());
        empty.run(&mut ReadExecutor::default(), Some(FulfillmentProgress::Completed), at).await.unwrap();
        let saved_empty = empty.stored();
        assert_eq!(saved_empty.collection_progress, CollectionProgress::NotCollected);
        assert_eq!(saved_empty.invoice_progress, InvoiceProgress::NotInvoiced);
        assert_eq!(saved_empty.close_status, CloseStatus::Closeable);
        assert!(saved_empty.closed_at.is_none());
    }

    #[tokio::test]
    async fn reopening_closed_order_clears_stale_closed_at_and_reclose_records_new_time() {
        let first_close = Instant::from_unix_secs(600);
        let reopen_at = Instant::from_unix_secs(800);
        let second_close = Instant::from_unix_secs(1000);

        let fixture = Fixture::new(order(), vec![fact("0", "100", "0", "100")]);
        fixture
            .run(&mut ReadExecutor::default(), Some(FulfillmentProgress::Completed), first_close)
            .await
            .unwrap();
        assert_eq!(fixture.stored().close_status, CloseStatus::Closed);
        assert_eq!(fixture.stored().closed_at, Some(first_close));

        // 售后退货/退款重开销售单：close_status 退回 Closeable，closed_at 必须清空。
        fixture
            .run(&mut ReadExecutor::default(), Some(FulfillmentProgress::PartiallyFulfilled), reopen_at)
            .await
            .unwrap();
        let reopened = fixture.stored();
        assert_eq!(reopened.close_status, CloseStatus::Closeable);
        assert!(reopened.closed_at.is_none());

        // 再次满足结案条件（100% 退货退款后归零）：记录新的 closed_at。
        fixture.0.lock().unwrap().facts = vec![fact("0", "0", "0", "0")];
        fixture
            .run(&mut ReadExecutor::default(), Some(FulfillmentProgress::Completed), second_close)
            .await
            .unwrap();
        let reclosed = fixture.stored();
        assert_eq!(reclosed.close_status, CloseStatus::Closed);
        assert_eq!(reclosed.closed_at, Some(second_close));
    }

    #[tokio::test]
    async fn open_sales_return_reopens_fulfilled_settled_order_until_return_closes() {
        let mut original = order();
        original.fulfillment_progress = FulfillmentProgress::Completed;
        original.collection_progress = CollectionProgress::Settled;
        original.close_status = CloseStatus::Closed;
        original.closed_at = Some(Instant::from_unix_secs(100));
        let fixture = Fixture::new(original, vec![fact("0", "100", "0", "100")]);
        fixture.0.lock().unwrap().has_open_sales_returns = true;
        fixture.run(&mut ReadExecutor::default(), None, Instant::from_unix_secs(600)).await.unwrap();

        let reopened = fixture.stored();
        assert_eq!(reopened.collection_progress, CollectionProgress::Settled);
        assert_eq!(reopened.close_status, CloseStatus::Closeable);
        assert!(reopened.closed_at.is_none());

        let completed_at = Instant::from_unix_secs(800);
        fixture.0.lock().unwrap().has_open_sales_returns = false;
        fixture.run(&mut ReadExecutor::default(), None, completed_at).await.unwrap();
        assert_eq!(fixture.stored().close_status, CloseStatus::Closed);
        assert_eq!(fixture.stored().closed_at, Some(completed_at));
    }

    #[tokio::test]
    async fn absent_fulfillment_keeps_current_value_and_uninvoiced_accounts_do_not_block_closing() {
        let mut original = order();
        original.fulfillment_progress = FulfillmentProgress::Completed;
        let fixture = Fixture::new(original, vec![fact("0", "100", "100", "0")]);
        let at = Instant::from_unix_secs(600);
        fixture.run(&mut ReadExecutor::default(), None, at).await.unwrap();
        let saved = fixture.stored();
        assert_eq!(saved.fulfillment_progress, FulfillmentProgress::Completed);
        assert_eq!(saved.invoice_progress, InvoiceProgress::NotInvoiced);
        assert_eq!(saved.close_status, CloseStatus::Closed);
        assert_eq!(saved.closed_at, Some(at));
    }

    #[tokio::test]
    async fn later_invoice_updates_preserve_the_first_closed_at() {
        let mut original = order();
        original.fulfillment_progress = FulfillmentProgress::Completed;
        let fixture = Fixture::new(original, vec![fact("0", "100", "100", "0")]);
        let first = Instant::from_unix_secs(600);
        fixture.run(&mut ReadExecutor::default(), None, first).await.unwrap();

        fixture.0.lock().unwrap().facts = vec![fact("0", "100", "0", "100")];
        fixture.run(&mut ReadExecutor::default(), None, Instant::from_unix_secs(900)).await.unwrap();

        let saved = fixture.stored();
        assert_eq!(saved.invoice_progress, InvoiceProgress::Completed);
        assert_eq!(saved.closed_at, Some(first));
        assert_eq!(fixture.0.lock().unwrap().writes.len(), 2);
    }
}
