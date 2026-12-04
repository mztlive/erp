//! 正式采购接口发单与供应商履约补查的有界后台调度。
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use erp_app::Application;
use erp_supplier_wiring::{JdVopCredentialMaintenance, SupplierServices, SupplierWiring};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// 进程退出时停止领取新的供应商订单任务。
pub struct SupplierOrderWorker {
    stop: watch::Sender<bool>,
    join: JoinHandle<()>,
}

impl SupplierOrderWorker {
    // 查询常驻循环是否意外结束。
    // 后台句柄已经完成时为 true。
    pub(crate) fn is_finished(&self) -> bool {
        self.join.is_finished()
    }

    // 通知停止领取；已运行轮次由 stop 等待。
    // 已发送停止状态。
    // 接收端已退出时无需再次通知。
    pub(crate) fn request_stop(&self) {
        let _ = self.stop.send(true);
    }

    /// 停止调度并等待当前有界协议请求结束。
    /// 调度任务已退出。
    /// 任务取消只记入运行日志，不掩盖进程退出。
    pub async fn stop(self) {
        let _ = self.stop.send(true);
        if let Err(error) = self.join.await {
            tracing::warn!(error=%error,"供应商订单调度退出异常");
        }
    }
}

/// 启动正式订单发单与只读跟踪；未配置适配器的部署不执行外部请求。
/// `state` 为已装配真实协议客户端和加密器的应用状态。
/// 可用于优雅退出的任务句柄。
/// 不返回错误；单轮失败记录日志并继续后续调度。
pub fn spawn(state: Application, suppliers: SupplierWiring) -> SupplierOrderWorker {
    let (stop, receiver) = watch::channel(false);
    let join = tokio::spawn(async move {
        let services = suppliers.services(&state);
        let payment_tasks = erp_finance_posting::supplier_payment_tasks(
            state.db(),
            state.rbac(),
            state.authorization(),
            state.return_finance(),
        );
        tokio::join!(
            execution_workers(&services, receiver.clone()),
            after_sales_workers(&services, receiver.clone()),
            integration_workers(&services, receiver, payment_tasks),
        );
    });
    SupplierOrderWorker { stop, join }
}

async fn execution_workers(services: &SupplierServices<'_>, receiver: watch::Receiver<bool>) {
    let order_process = services.supplier_api_order_process();
    let tracking_process = services.supplier_order_tracking_process();
    tokio::join!(
        periodic(receiver.clone(), || async {
            if let Some(process) = &order_process
                && let Err(error) = process.run_once().await
            {
                tracing::warn!(error = %error, "供应商自动发单调度失败");
            }
        }),
        periodic(receiver, || async {
            if let Some(process) = &tracking_process {
                let result = process.run_callbacks().await;
                if let Err(error) = result {
                    tracing::warn!(error = %error, "供应商履约跟踪调度失败");
                }
            }
        }),
    );
}

async fn after_sales_workers(services: &SupplierServices<'_>, receiver: watch::Receiver<bool>) {
    let Some(process) = services.supplier_after_sales_process() else {
        return;
    };
    tokio::join!(
        periodic(receiver.clone(), || async {
            if let Err(error) = process.run_refunds_once().await {
                tracing::warn!(error = %error, "供应商退款调度失败");
            }
        }),
        periodic(receiver, || async {
            if let Err(error) = process.run_settlements_once().await {
                tracing::warn!(error = %error, "供应商结算来源调度失败");
            }
        }),
    );
}

async fn integration_workers(
    services: &SupplierServices<'_>,
    receiver: watch::Receiver<bool>,
    payment_tasks: Arc<dyn erp_supplier_orders::supplier_deposits::OrdersPaymentTasks>,
) {
    let catalog_callbacks = services.supplier_catalog_callback_process();
    let funds_worker = services.supplier_funds_worker(payment_tasks);
    let credentials = services.jd_vop_credential_maintenance();
    let message_worker = services.supplier_message_worker().map(|worker| {
        if let Some(funds) = &funds_worker { worker.with_funds_investigation(funds.clone()) } else { worker }
    });
    // 各自轮询；订单、消息和凭据维护不会互相占用请求等待时间。
    tokio::join!(
        periodic(receiver.clone(), || async {
            if let Some(worker) = &funds_worker
                && let Err(error) = worker.run_once().await
            {
                tracing::warn!(error = %error, "供应商资金调查调度失败");
            }
        }),
        periodic(receiver.clone(), || async {
            if let Some(worker) = &message_worker
                && let Err(error) = worker.run_once().await
            {
                tracing::warn!(error = %error, "供应商消息补查调度失败");
            }
        }),
        periodic(receiver.clone(), || async {
            if let Some(process) = &catalog_callbacks
                && let Err(error) = process.run_once().await
            {
                tracing::warn!(error = %error, "供应商商品回调调度失败");
            }
        }),
        credential_worker(receiver, credentials),
    );
}

async fn credential_worker(
    receiver: watch::Receiver<bool>,
    credentials: Option<Arc<JdVopCredentialMaintenance>>,
) {
    let Some(credentials) = credentials else {
        return;
    };
    periodic_at(receiver, Duration::from_secs(60), || async {
        if let Err(error) = credentials.run_once().await {
            tracing::warn!(code = %error.code, "京东账号授权维护受阻，请核对原续期状态");
        }
    })
    .await;
    if let Err(error) = credentials.settle_refresh().await {
        tracing::warn!(code = %error.code, "京东原续期尚未完成保存，请保留原凭据状态继续核对");
    }
}

async fn periodic<F, Fut>(receiver: watch::Receiver<bool>, run: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = ()>,
{
    periodic_at(receiver, Duration::from_secs(5), run).await;
}

async fn periodic_at<F, Fut>(mut receiver: watch::Receiver<bool>, period: Duration, run: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = ()>,
{
    let mut interval = tokio::time::interval(period);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            changed = receiver.changed() => {
                if changed.is_err() || *receiver.borrow() { break; }
            },
            _ = interval.tick() => {
                if *receiver.borrow() { break; }
                run().await;
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn stopping_or_dropping_scheduler_never_claims_new_work() {
        for already_stopped in [false, true] {
            let (sender, receiver) = watch::channel(already_stopped);
            if !already_stopped {
                drop(sender);
            }
            let calls = Arc::new(AtomicUsize::new(0));
            let observed = calls.clone();
            periodic(receiver, move || {
                observed.fetch_add(1, Ordering::SeqCst);
                ready(())
            })
            .await;
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }

    #[tokio::test]
    async fn credential_periodic_stops_after_current_check_and_does_not_start_another() {
        let (sender, receiver) = watch::channel(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        tokio::time::timeout(
            Duration::from_secs(1),
            periodic_at(receiver, Duration::from_secs(60), move || {
                observed.fetch_add(1, Ordering::SeqCst);
                sender.send(true).unwrap();
                ready(())
            }),
        )
        .await
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
