use super::*;
use erp_support::entity::scheduled_run::ScheduledRequest;

const TOKEN: &str = "test-token-123456";
const AUTH_FAILURE: &str = "执行器认证失败";
const INVALID_REQUEST: &str = "调度请求格式错误或超出大小限制";
const RECEIPT_UNAVAILABLE: &str = "原调度回执不存在或暂不可查询";

async fn post(app: Router, path: &str, token: Option<&str>, body: Option<String>) -> Value {
    let mut request = HttpRequest::builder().method("POST").uri(path);
    if let Some(token) = token {
        request = request.header("XXL-JOB-ACCESS-TOKEN", token);
    }
    if body.is_some() {
        request = request.header("Content-Type", "application/json");
    }
    let response = app.oneshot(request.body(Body::from(body.unwrap_or_default())).unwrap()).await.unwrap();
    assert_eq!(response.status().as_u16(), 200, "{path}");
    serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
}

async fn post_json(app: Router, path: &str, value: Value) -> Value {
    post(app, path, Some(TOKEN), Some(value.to_string())).await
}

fn assert_reply(reply: Value, code: u16, msg: Option<&str>) {
    assert_eq!(reply, json!({"code":code,"msg":msg,"content":null}));
}

fn trigger(now: i64, catalog: bool) -> Value {
    let (job_id, log_id, handler) =
        if catalog { (124, 102, "supplier_catalog_schedule") } else { (123, 101, "supplier_tracking_scan") };
    json!({"jobId":job_id,"executorHandler":handler,"executorParams":"",
        "executorBlockStrategy":"DISCARD_LATER","executorTimeout":0,"logId":log_id,
        "logDateTime":now,"glueType":"BEAN","broadcastIndex":0,"broadcastTotal":1})
}

fn fixture() -> (Router, Arc<Store>) {
    let store = Arc::new(Store::default());
    (router(executor_with_store(store.clone())), store)
}

fn saved(store: &Store) -> ScheduledRun {
    store.run.lock().unwrap().clone().expect("missing persisted receipt")
}

fn seed(log_id: i64, now: i64, completed: bool) -> (Router, Arc<Store>) {
    let request = ScheduledRequest {
        app: "erp-test".into(),
        job_id: 123,
        log_id,
        log_time: now,
        handler: ScheduledHandler::Tracking,
    };
    let (app, store) = fixture();
    let mut run = ScheduledRun::accepted(request);
    if completed {
        run.state = ScheduledState::Completed;
        run.handle_msg = "测试完成摘要".into();
    }
    *store.run.lock().unwrap() = Some(run);
    (app, store)
}

#[tokio::test]
async fn tc_1554_authenticated_heartbeat() {
    assert_reply(post(router(executor()), "/beat", Some(TOKEN), None).await, 200, None);
}

#[tokio::test]
async fn tc_1555_heartbeat_requires_token() {
    assert_reply(post(router(executor()), "/beat", None, None).await, 500, Some(AUTH_FAILURE));
}

#[tokio::test]
async fn tc_1556_stopped_executor_rejects_heartbeat() {
    let executor = executor();
    executor.request_stop();
    assert_reply(post(router(executor), "/beat", Some(TOKEN), None).await, 500, Some("执行器正在退出"));
}

#[tokio::test]
async fn tc_1557_idle_job() {
    assert_reply(post_json(router(executor()), "/idleBeat", json!({"jobId":123})).await, 200, None);
}

#[tokio::test]
async fn tc_1558_busy_job() {
    let (app, _) = seed(101, Utc::now().timestamp_millis(), false);
    assert_reply(
        post_json(app, "/idleBeat", json!({"jobId":123})).await,
        500,
        Some("任务正在执行或等待执行"),
    );
}

#[tokio::test]
async fn tc_1559_nonpositive_job_id() {
    assert_reply(
        post_json(router(executor()), "/idleBeat", json!({"jobId":0})).await,
        500,
        Some("jobId 必须为正整数"),
    );
}

#[tokio::test]
async fn tc_1560_accepts_and_persists_trigger() {
    let (app, store) = fixture();
    let now = Utc::now().timestamp_millis();
    assert_reply(post_json(app, "/run", trigger(now, false)).await, 200, None);
    let receipt = saved(&store);
    assert_eq!(receipt.base.id, "erp-test:101");
    assert_eq!(receipt.request.log_time, now);
    assert_eq!(receipt.request.job_id, 123);
    assert_eq!(receipt.request.handler, ScheduledHandler::Tracking);
    assert_eq!(receipt.state, ScheduledState::Accepted);
}

#[tokio::test]
async fn tc_1561_replay_preserves_original_receipt() {
    let (app, store) = fixture();
    let body = trigger(Utc::now().timestamp_millis(), false);
    assert_reply(post_json(app.clone(), "/run", body.clone()).await, 200, None);
    let original = serde_json::to_value(saved(&store)).unwrap();
    assert_reply(post_json(app, "/run", body).await, 200, None);
    assert_eq!(serde_json::to_value(saved(&store)).unwrap(), original);
}

#[tokio::test]
async fn tc_1562_reused_log_id_cannot_change_job() {
    let (app, store) = fixture();
    let mut body = trigger(Utc::now().timestamp_millis(), false);
    assert_reply(post_json(app.clone(), "/run", body.clone()).await, 200, None);
    let original = serde_json::to_value(saved(&store)).unwrap();
    body["jobId"] = json!(124);
    assert_eq!(post_json(app, "/run", body).await["code"], 500);
    assert_eq!(serde_json::to_value(saved(&store)).unwrap(), original);
}

#[tokio::test]
async fn tc_1563_rejects_partitioned_trigger() {
    let (app, store) = fixture();
    let mut body = trigger(Utc::now().timestamp_millis(), false);
    body["broadcastTotal"] = json!(2);
    let reply = post_json(app, "/run", body).await;
    assert_eq!(reply["code"], 500);
    assert!(reply["msg"].as_str().unwrap().contains("非分片执行"));
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_1564_rejects_old_first_trigger() {
    let (app, store) = fixture();
    assert_eq!(post_json(app, "/run", trigger(1000, false)).await["code"], 500);
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_1565_rejects_forced_kill_without_mutating_receipt() {
    let (app, store) = seed(101, Utc::now().timestamp_millis(), false);
    let original = serde_json::to_value(saved(&store)).unwrap();
    let reply = post_json(app, "/kill", json!({"jobId":123})).await;
    assert_eq!(reply["code"], 500);
    assert!(reply["msg"].as_str().unwrap().contains("不支持强制终止"));
    assert_eq!(serde_json::to_value(saved(&store)).unwrap(), original);
}

#[tokio::test]
async fn tc_1566_reads_pending_log_summary() {
    let now = Utc::now().timestamp_millis();
    let (app, _) = seed(101, now, false);
    let reply = post_json(app, "/log", json!({"logId":101,"logDateTim":now,"fromLineNum":1})).await;
    assert_eq!(reply["code"], 200);
    assert_eq!(reply["content"]["fromLineNum"], 1);
    assert_eq!(reply["content"]["toLineNum"], 1);
    assert_eq!(reply["content"]["isEnd"], false);
}

#[tokio::test]
async fn tc_1567_reads_completed_log_increment() {
    let now = Utc::now().timestamp_millis();
    let (app, _) = seed(101, now, true);
    let reply = post_json(app, "/log", json!({"logId":101,"logDateTim":now,"fromLineNum":2})).await;
    assert_eq!(reply["code"], 200);
    assert_eq!(
        reply["content"],
        json!({"fromLineNum":2,"toLineNum":2,"isEnd":true,"logContent":"测试完成摘要"})
    );
}

#[tokio::test]
async fn tc_1568_rejects_zero_log_cursor() {
    let now = Utc::now().timestamp_millis();
    assert_reply(
        post_json(router(executor()), "/log", json!({"logId":101,"logDateTim":now,"fromLineNum":0})).await,
        500,
        Some("日志参数错误"),
    );
}

#[tokio::test]
async fn tc_1569_rejects_mismatched_log_time() {
    let (app, _) = seed(101, Utc::now().timestamp_millis(), false);
    assert_reply(
        post_json(app, "/log", json!({"logId":101,"logDateTim":1,"fromLineNum":1})).await,
        500,
        Some(RECEIPT_UNAVAILABLE),
    );
}

#[tokio::test]
async fn tc_3413_rejects_wrong_token() {
    assert_reply(post(router(executor()), "/beat", Some("wrong-token"), None).await, 500, Some(AUTH_FAILURE));
}

#[tokio::test]
async fn tc_3414_authentication_precedes_json_parsing() {
    assert_reply(post(router(executor()), "/run", None, Some("{".into())).await, 500, Some(AUTH_FAILURE));
}

#[tokio::test]
async fn tc_3415_rejects_malformed_json() {
    assert_reply(
        post(router(executor()), "/run", Some(TOKEN), Some("{".into())).await,
        500,
        Some(INVALID_REQUEST),
    );
}

#[tokio::test]
async fn tc_3416_rejects_oversized_json() {
    let (app, store) = fixture();
    let body = format!("{}{}", trigger(Utc::now().timestamp_millis(), false), " ".repeat(16384));
    assert_reply(post(app, "/run", Some(TOKEN), Some(body)).await, 500, Some(INVALID_REQUEST));
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_3417_rejects_unknown_handler() {
    let (app, store) = fixture();
    let mut body = trigger(Utc::now().timestamp_millis(), true);
    body["executorHandler"] = json!("unregistered_test_handler");
    assert_reply(post_json(app, "/run", body).await, 500, Some(INVALID_REQUEST));
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_3418_rejects_nonzero_execution_timeout() {
    let (app, store) = fixture();
    let mut body = trigger(Utc::now().timestamp_millis(), true);
    body["executorTimeout"] = json!(30);
    let reply = post_json(app, "/run", body).await;
    assert_eq!(reply["code"], 500);
    assert!(reply["msg"].as_str().unwrap().contains("超时0"));
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_3419_persists_catalog_handler() {
    let (app, store) = fixture();
    assert_reply(post_json(app, "/run", trigger(Utc::now().timestamp_millis(), true)).await, 200, None);
    let receipt = saved(&store);
    assert_eq!(receipt.request.handler, ScheduledHandler::Catalog);
    assert_eq!(receipt.base.id, "erp-test:102");
}

#[tokio::test]
async fn tc_3420_rejects_future_first_trigger() {
    let (app, store) = fixture();
    let future = Utc::now().timestamp_millis() + 360_000;
    assert_eq!(post_json(app, "/run", trigger(future, true)).await["code"], 500);
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_3421_receipt_storage_failure_is_reported() {
    let store = Arc::new(Store { fail_find: true, ..Store::default() });
    let app = router(executor_with_store(store.clone()));
    assert_reply(
        post_json(app, "/run", trigger(Utc::now().timestamp_millis(), true)).await,
        500,
        Some("调度回执存储失败"),
    );
    assert!(store.run.lock().unwrap().is_none());
}

#[tokio::test]
async fn tc_3422_busy_lookup_failure_is_reported() {
    let store = Arc::new(Store { fail_busy: true, ..Store::default() });
    let app = router(executor_with_store(store));
    assert_reply(post_json(app, "/idleBeat", json!({"jobId":124})).await, 500, Some("任务状态暂不可确认"));
}

#[tokio::test]
async fn tc_3423_missing_job_id() {
    assert_reply(post_json(router(executor()), "/idleBeat", json!({})).await, 500, Some("任务参数错误"));
}

#[tokio::test]
async fn tc_3424_missing_log_receipt() {
    let now = Utc::now().timestamp_millis();
    assert_reply(
        post_json(router(executor()), "/log", json!({"logId":99999,"logDateTim":now,"fromLineNum":1})).await,
        500,
        Some(RECEIPT_UNAVAILABLE),
    );
}

#[tokio::test]
async fn tc_3425_completed_log_returns_empty_text_after_last_line() {
    let now = Utc::now().timestamp_millis();
    let (app, _) = seed(102, now, true);
    let reply = post_json(app, "/log", json!({"logId":102,"logDateTim":now,"fromLineNum":3})).await;
    assert_eq!(reply["code"], 200);
    assert_eq!(reply["content"], json!({"fromLineNum":3,"toLineNum":2,"isEnd":true,"logContent":""}));
}

#[tokio::test]
async fn tc_3427_idle_job_requires_token() {
    assert_reply(post(router(executor()), "/idleBeat", None, None).await, 500, Some(AUTH_FAILURE));
}

#[tokio::test]
async fn tc_3428_kill_requires_token() {
    assert_reply(post(router(executor()), "/kill", None, None).await, 500, Some(AUTH_FAILURE));
}

#[tokio::test]
async fn tc_3429_log_requires_token() {
    assert_reply(post(router(executor()), "/log", None, None).await, 500, Some(AUTH_FAILURE));
}
