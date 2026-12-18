use qxv_exchange::app;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8084".to_string());
    let listener = TcpListener::bind(&addr).await?;
    println!("qxv-exchange listening on {}", addr);
    axum::serve(listener, app()).await?;
    Ok(())
}
