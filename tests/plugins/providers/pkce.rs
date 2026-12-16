use super::*;
use std::net::SocketAddr;

const STATE: &str = "state_123";
const HOST: &str = "127.0.0.1:8989";

fn request(target: &str, host: &str) -> String {
    format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n")
}

#[test]
fn callback_rejects_noncanonical_targets_and_ambiguous_authorization() {
    for path in [
        "/favicon.ico",
        "/login/?code=x&state=state_123",
        "/path/../login?code=x&state=state_123",
        "http://127.0.0.1:8989/login?code=x&state=state_123",
        "//redirect.invalid/login?code=x&state=state_123",
        "/login?code=x&state=state_123#fragment",
        "/login?code=x&state=state_123&next=https://redirect.invalid/",
        "/login?state=state_123&code=x&code=y",
        "/login?state=state_123&code=x&error=access_denied",
        "/login?state=state_123&code=x&error_description=invalid",
        "/login?state=state_123&error=unknown&error=access_denied",
        "/login?state=state_123&error=unknown&error_description=a&error_description=b",
        "/login?code=x&state=state_123&state=state_123",
        "/login?code=x&state=state_123&%73tate=wrong",
        "/login?state=state_123&code=",
        "/login?code=x%0Ay&state=state_123",
        "/login?code=x%ff&state=state_123",
        "/login?code=x",
        "/login?state=state_123",
        "/login?error=access_denied&state=wrong",
        "/login?code=x&state=wrong",
        &format!("/login?code={}&state=state_123", "a".repeat(4097)),
    ] {
        assert!(parse(request(path, HOST).as_bytes(), HOST, STATE).is_none());
    }
}

#[test]
fn denial_with_an_optional_description_is_final_and_never_echoes_the_message() {
    let path = "/login?error=access_denied&error_description=secret&state=state_123";
    let result = parse(request(path, HOST).as_bytes(), HOST, STATE);
    assert_eq!(result, Some(Err(CANCELLED)));
    let path = "/login?error_description=secret&state=state_123&error=unauthorized_client";
    assert_eq!(
        parse(request(path, HOST).as_bytes(), HOST, STATE),
        Some(Err(FAILED))
    );
}

#[test]
fn callback_accepts_only_one_matching_host_and_bodyless_get() {
    let path = "/login?code=x&state=state_123";
    let good = request(path, HOST);
    for bad in [
        request(path, "localhost:8989"),
        request(path, "127.0.0.1:8990"),
        request(path, "127.0.0.1:8989.redirect.invalid"),
        request(path, "127.0.0.1:8989\r\nhost: 127.0.0.1:8989"),
        request(path, "127.0.0.1:8989\r\nContent-Length: 3"),
        request(path, "127.0.0.1:8989\r\nTransfer-Encoding: chunked"),
        format!("GET {path} HTTP/1.1\r\n\r\n"),
        good.replace("GET", "POST"),
        format!("{good}{good}"),
    ] {
        assert!(parse(bad.as_bytes(), HOST, STATE).is_none());
    }
}

async fn send(address: SocketAddr, path: &str) -> String {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let raw = request(path, &address.to_string());
    socket.write_all(raw.as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    response
}

#[tokio::test]
async fn loopback_accepts_the_real_callback_despite_unrelated_browser_connections() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let client = async {
        let _idle = TcpStream::connect(address).await.unwrap();
        for path in ["/favicon.ico", "/login?code=x&state=wrong"] {
            assert!(send(address, path).await.starts_with("HTTP/1.1 400"));
        }
        let reply = send(address, "/login?state=state_123&code=AQ-secret%3D").await;
        assert!(reply.starts_with("HTTP/1.1 200"));
        assert!(reply.ends_with("Response received. Return to Nightingale."));
        assert!(reply.contains("Cache-Control: no-store"));
        assert!(!reply.contains("AQ-secret"));
        assert!(!reply.contains(STATE));
    };
    let (result, ()) = tokio::join!(
        timeout(
            Duration::from_secs(5),
            callback(listener, STATE, Language::En)
        ),
        client
    );
    assert_eq!(result.unwrap().unwrap(), "AQ-secret=");
}

#[tokio::test]
async fn loopback_denial_finishes_without_reflecting_input() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let (result, reply) = tokio::join!(
        timeout(
            Duration::from_secs(5),
            callback(listener, STATE, Language::Ru)
        ),
        send(address, "/login?error=access_denied&state=state_123")
    );
    assert!(result.unwrap().unwrap_err().contains("отменён"));
    assert!(reply.ends_with("Вход не выполнен. Вернитесь в Nightingale."));
    assert!(!reply.contains("access_denied"));
    assert!(!reply.contains(STATE));
}
