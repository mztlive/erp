use std::sync::Mutex;

use erp_core::ids::{CustomerAccountId, PartyId};
use erp_core::money::Amount;
use erp_sales::entity::sales_order::{BusinessType, OriginSystem, SalesOrderData};
use persistence_core::ReadExecutor;

use super::*;

#[derive(Clone, Copy)]
enum Scenario {
    Existing,
    Missing,
    SalesError,
    FinanceError,
    ReturnError,
}

struct Sources {
    scenario: Scenario,
    reads: Mutex<Vec<(&'static str, usize)>>,
}

impl Sources {
    fn new(scenario: Scenario) -> Self {
        Self { scenario, reads: Mutex::new(Vec::new()) }
    }

    fn record(&self, name: &'static str, id: &SalesOrderId, executor: &mut dyn Executor) {
        assert_eq!(id.as_ref(), "order-1");
        self.reads.lock().unwrap().push((name, address(executor)));
    }
}

fn address(executor: &mut dyn Executor) -> usize {
    executor as *mut dyn Executor as *mut () as usize
}

#[async_trait]
impl ProgressSources for Sources {
    async fn order(&self, id: &SalesOrderId, executor: &mut dyn Executor) -> Result<Option<SalesOrder>> {
        self.record("sales", id, executor);
        match self.scenario {
            Scenario::Missing => Ok(None),
            Scenario::SalesError => Err(Error::Internal("sales".into())),
            _ => Ok(Some(SalesOrder::new(
                id.clone(),
                SalesOrderData {
                    order_no: "SO1".into(),
                    sales_owner_user_id: "owner".into(),
                    business_org_unit_id: "org".into(),
                    business_type: BusinessType::GoodsService,
                    origin_system: OriginSystem::Erp,
                    source_identity_id: None,
                    customer_id: CustomerAccountId::new("customer"),
                    contract_id: None,
                    settlement_party_id: PartyId::new("party"),
                    source_status_code: None,
                },
                "creator",
            )?)),
        }
    }

    async fn balances(
        &self,
        id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ReceivableMoneyProgressFact>> {
        self.record("finance", id, executor);
        if matches!(self.scenario, Scenario::FinanceError) {
            return Err(Error::Internal("finance".into()));
        }
        Ok(vec![balances(["0"; 6]), balances(["1", "2", "3", "4", "5", "6"])])
    }

    async fn open_returns(&self, id: &SalesOrderId, executor: &mut dyn Executor) -> Result<bool> {
        self.record("returns", id, executor);
        if matches!(self.scenario, Scenario::ReturnError) {
            return Err(Error::Internal("returns".into()));
        }
        Ok(true)
    }
}

fn balances(values: [&str; 6]) -> ReceivableMoneyProgressFact {
    let [
        open_total,
        settled_total,
        over_settled_total,
        open_invoiceable_total,
        invoiced_total,
        over_invoiced_total,
    ] = values.map(|value| value.parse::<Amount>().unwrap());
    ReceivableMoneyProgressFact {
        open_total,
        settled_total,
        over_settled_total,
        open_invoiceable_total,
        invoiced_total,
        over_invoiced_total,
    }
}

#[tokio::test]
async fn returns_the_order_each_balance_and_open_returns_in_one_execution() {
    let mut executor = ReadExecutor::default();
    let caller = address(&mut executor);
    let sources = Sources::new(Scenario::Existing);
    let result = load_from(&sources, &SalesOrderId::new("order-1"), &mut executor).await.unwrap();

    assert_eq!(*sources.reads.lock().unwrap(), [("sales", caller), ("finance", caller), ("returns", caller)]);
    assert_eq!(result.order.base.id, "order-1");
    assert!(result.has_open_sales_returns);
    let projected: Vec<_> = result
        .accounts
        .into_iter()
        .map(|row| {
            [
                row.open_total,
                row.settled_total,
                row.over_settled_total,
                row.open_invoiceable_total,
                row.invoiced_total,
                row.over_invoiced_total,
            ]
        })
        .collect();
    assert_eq!(projected, [[Amount::zero(); 6], ["1", "2", "3", "4", "5", "6"].map(|n| n.parse().unwrap())]);
}

#[tokio::test]
async fn each_read_failure_stops_before_the_next_source() {
    for (scenario, expected, message) in [
        (Scenario::Missing, &["sales"][..], "销售单不存在"),
        (Scenario::SalesError, &["sales"], "sales"),
        (Scenario::FinanceError, &["sales", "finance"], "finance"),
        (Scenario::ReturnError, &["sales", "finance", "returns"], "returns"),
    ] {
        let sources = Sources::new(scenario);
        let mut executor = ReadExecutor::default();
        let caller = address(&mut executor);
        let Err(error) = load_from(&sources, &SalesOrderId::new("order-1"), &mut executor).await else {
            panic!("来源读取应当失败");
        };
        match (scenario, error) {
            (Scenario::Missing, Error::NotFound(detail)) => assert_eq!(detail, message),
            (
                Scenario::SalesError | Scenario::FinanceError | Scenario::ReturnError,
                Error::Internal(detail),
            ) => assert_eq!(detail, message),
            (_, error) => panic!("意外的销售进度读取错误 {error}"),
        }
        let reads = sources.reads.lock().unwrap();
        assert_eq!(*reads, expected.iter().map(|event| (*event, caller)).collect::<Vec<_>>());
    }
}
