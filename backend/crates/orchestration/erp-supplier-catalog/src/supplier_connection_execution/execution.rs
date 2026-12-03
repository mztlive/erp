//! 启动事务提交后调用网关，再单独结算网关结果。

use std::future::Future;

use crate::Result;

// 网关的结果作为结算入参，网关失败也须记录。
pub(super) async fn execute<S, O, I, F>(
    start: impl Future<Output = Result<S>>,
    invoke: impl FnOnce(S) -> I,
    finish: impl FnOnce(S, O) -> F,
) -> Result<()>
where
    I: Future<Output = (S, O)>,
    F: Future<Output = Result<()>>,
{
    let (started, outcome) = invoke(start.await?).await;
    finish(started, outcome).await
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_supply::entity::failure::SupplierFailureClass;
    use erp_supply::ports::supplier_api_gateway::ClassifiedError;

    use super::*;
    use crate::Error;

    #[derive(Default)]
    struct Trace {
        transaction_active: bool,
        calls: Vec<&'static str>,
        settled: Option<std::result::Result<(), ClassifiedError>>,
    }

    struct RecordingExecution {
        trace: Mutex<Trace>,
        fail_at: Option<&'static str>,
        outcome: std::result::Result<(), ClassifiedError>,
    }

    impl RecordingExecution {
        async fn run(&self, actor: &AuditActor) -> Result<()> {
            execute(
                self.start(),
                |started| self.invoke(started),
                |started, outcome| self.finish(started, outcome, actor),
            )
            .await
        }

        async fn start(&self) -> Result<u32> {
            let mut trace = self.trace.lock().unwrap();
            assert!(!trace.transaction_active);
            trace.transaction_active = true;
            trace.calls.push("start.begin");
            if self.fail_at == Some("start") {
                trace.transaction_active = false;
                trace.calls.push("start.abort");
                return Err(Error::ConflictError("start rejected".into()));
            }
            trace.calls.push("start.commit");
            trace.transaction_active = false;
            Ok(42)
        }

        async fn invoke(&self, started: u32) -> (u32, std::result::Result<(), ClassifiedError>) {
            let mut trace = self.trace.lock().unwrap();
            assert_eq!(started, 42);
            assert!(!trace.transaction_active, "网关不能持有启动或结果事务");
            assert_eq!(trace.calls.last(), Some(&"start.commit"));
            trace.calls.push("gateway");
            (started, self.outcome.clone())
        }

        async fn finish(
            &self,
            started: u32,
            outcome: std::result::Result<(), ClassifiedError>,
            actor: &AuditActor,
        ) -> Result<()> {
            let mut trace = self.trace.lock().unwrap();
            assert_eq!(started, 42);
            assert_eq!(actor.id(), "actor-1");
            assert!(!trace.transaction_active);
            assert_eq!(trace.calls.last(), Some(&"gateway"));

            trace.transaction_active = true;
            trace.calls.push("finish.begin");
            trace.settled = Some(outcome);
            if self.fail_at == Some("finish") {
                trace.transaction_active = false;
                trace.calls.push("finish.abort");
                return Err(Error::ConflictError("finish rejected".into()));
            }
            trace.calls.push("finish.commit");
            trace.transaction_active = false;
            Ok(())
        }
    }

    fn actor() -> AuditActor {
        AuditActor::new("actor-1".into(), "actor".into(), AccountKind::Admin)
    }

    fn port(
        fail_at: Option<&'static str>,
        outcome: std::result::Result<(), ClassifiedError>,
    ) -> RecordingExecution {
        RecordingExecution { trace: Mutex::new(Trace::default()), fail_at, outcome }
    }

    #[tokio::test]
    async fn gateway_is_between_committed_start_and_new_result_transaction() {
        let port = port(None, Ok(()));

        port.run(&actor()).await.unwrap();
        let trace = port.trace.lock().unwrap();
        assert_eq!(trace.calls, ["start.begin", "start.commit", "gateway", "finish.begin", "finish.commit"]);
        assert_eq!(trace.settled, Some(Ok(())));
        assert!(!trace.transaction_active);
    }

    #[tokio::test]
    async fn classified_gateway_failure_still_reaches_result_transaction_unchanged() {
        let failure = ClassifiedError {
            class: SupplierFailureClass::ResultUnknown,
            code: "OUTCOME_UNKNOWN".into(),
            summary: "结果未知".into(),
        };
        let port = port(None, Err(failure.clone()));

        port.run(&actor()).await.unwrap();
        let trace = port.trace.lock().unwrap();
        assert_eq!(trace.settled, Some(Err(failure)));
        assert_eq!(trace.calls, ["start.begin", "start.commit", "gateway", "finish.begin", "finish.commit"]);
    }

    #[tokio::test]
    async fn execution_preserves_first_transaction_error_without_later_steps() {
        for (failure, expected) in [
            ("start", vec!["start.begin", "start.abort"]),
            ("finish", vec!["start.begin", "start.commit", "gateway", "finish.begin", "finish.abort"]),
        ] {
            let port = port(Some(failure), Ok(()));
            let error = port.run(&actor()).await.unwrap_err();
            assert!(
                matches!(error, Error::ConflictError(message) if message == format!("{failure} rejected"))
            );
            let trace = port.trace.lock().unwrap();
            assert_eq!(trace.calls, expected);
            assert!(!trace.transaction_active);
        }
    }
}
