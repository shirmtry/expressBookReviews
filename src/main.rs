use tower_http::normalize_path::NormalizePathLayer;
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "5000".into())
        .parse()?;
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let sock = tokio::net::TcpListener::bind((host, port)).await?;
    eprintln!("Bookshop listening on {}", sock.local_addr()?);
    let app = axum::Router::new()
        .fallback_service(bookshop::app())
        .layer(NormalizePathLayer::trim_trailing_slash());
    axum::serve(sock, app).await?;
    Ok(())
}
