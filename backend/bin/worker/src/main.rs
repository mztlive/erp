#[tokio::main]
async fn main() -> erp_runtime::Result<()> {
    erp_worker::run().await
}
