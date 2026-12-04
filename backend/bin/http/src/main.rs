#[tokio::main]
async fn main() -> erp_runtime::Result<()> {
    erp_server::run().await
}
