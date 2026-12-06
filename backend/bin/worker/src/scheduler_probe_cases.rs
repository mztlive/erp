use super::*;
use axum::body::to_bytes;

async fn probe(method: &str, path: &str, ready: bool, expected: StatusCode) {
    let request = Request::builder().method(method).uri(path);
    let request = if method == "POST" {
        request
            .header("content-type", "application/json")
            .body(Body::from(r#"{"account":"admin","password":"fixture-password","account_kind":"admin"}"#))
    } else {
        request.body(Body::empty())
    }
    .unwrap();
    let response = probes(Arc::new(AtomicBool::new(ready))).oneshot(request).await.unwrap();
    assert_eq!(response.status(), expected);
    assert!(to_bytes(response.into_body(), 1024).await.unwrap().is_empty());
}

#[tokio::test]
async fn tc_1551_worker_liveness() {
    probe("GET", "/health", true, StatusCode::OK).await;
}

#[tokio::test]
async fn tc_1552_ready_worker() {
    probe("GET", "/ready", true, StatusCode::OK).await;
}

#[tokio::test]
async fn tc_1553_draining_worker() {
    probe("GET", "/ready", false, StatusCode::SERVICE_UNAVAILABLE).await;
}

#[tokio::test]
async fn tc_3426_worker_does_not_mount_web_login() {
    probe("POST", "/login", true, StatusCode::NOT_FOUND).await;
}
