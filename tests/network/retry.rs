use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn request(method: Method, status: &str, second: u16) -> u16 {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("http://{}/catalog", socket.local_addr().unwrap());
    let serve = async {
        for code in [status.to_string(), second.to_string(), "500".into()] {
            let (mut stream, _) = socket.accept().await.unwrap();
            let mut input = [0; 1024];
            assert_ne!(stream.read(&mut input).await.unwrap(), 0);
            let data = format!("HTTP/1.1 {code}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
            stream.write_all(data.as_bytes()).await.unwrap();
        }
        std::future::pending::<()>().await
    };
    tokio::select! {
        response = get(client.request(method, url)) => response.unwrap().status().as_u16(),
        _ = serve => unreachable!(),
        _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("request timed out"),
    }
}

#[tokio::test]
async fn only_idempotent_transient_failures_are_retried_once() {
    assert_eq!(request(Method::GET, "502", 200).await, 200);
    assert_eq!(request(Method::HEAD, "504", 503).await, 503);
    assert_eq!(
        request(Method::GET, "503\r\nRetry-After: 30", 200).await,
        503
    );
    assert_eq!(request(Method::POST, "503", 200).await, 503);
    for code in [401, 403, 404, 429] {
        assert_eq!(request(Method::GET, &code.to_string(), 200).await, code);
    }
}
