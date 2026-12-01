//! Bounded HTTP exchange using socket operations available on Horizon.
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

pub fn exchange(address: SocketAddr, token: &str, payload: &Value) -> Result<Value, String> {
    post_json(address, token, "telemetry", payload)
}

pub fn post_json(
    address: SocketAddr,
    token: &str,
    endpoint: &str,
    payload: &Value,
) -> Result<Value, String> {
    if !matches!(endpoint, "telemetry" | "launcher" | "startup") {
        return Err("invalid endpoint".into());
    }
    let stream = connect(address).map_err(|e| format!("connect: {e}"))?;
    // Horizon's SOC service has no SO_RCVTIMEO/SO_SNDTIMEO. Nonblocking I/O
    // with an application deadline keeps failures bounded without those options.
    stream
        .set_nonblocking(true)
        .map_err(|e| format!("nonblocking: {e}"))?;
    let body = serde_json::to_vec(payload).map_err(|e| format!("encode: {e}"))?;
    let mut request = format!(
        "POST /s/{token}/{endpoint} HTTP/1.0\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ).into_bytes();
    request.extend_from_slice(&body);
    let response =
        transfer(stream, &request, Duration::from_secs(8)).map_err(|e| format!("transfer: {e}"))?;
    if !response.starts_with(b"HTTP/1.0 200 ") && !response.starts_with(b"HTTP/1.1 200 ") {
        return Err("HTTP status was not 200".into());
    }
    let split = response
        .windows(4)
        .position(|s| s == b"\r\n\r\n")
        .ok_or("missing HTTP headers")?
        + 4;
    serde_json::from_slice(&response[split..]).map_err(|e| format!("response JSON: {e}"))
}

/// Fetch only a validated content-addressed object from the configured host.
pub fn get_object(
    address: SocketAddr,
    token: &str,
    artifact: &crate::protocol::Artifact,
) -> Result<Vec<u8>, String> {
    artifact.validate()?;
    let stream = connect(address).map_err(|e| e.to_string())?;
    stream.set_nonblocking(true).map_err(|e| e.to_string())?;
    let request = format!(
        "GET /s/{token}/objects/{} HTTP/1.0\r\nHost: {address}\r\nConnection: close\r\n\r\n",
        artifact.sha256
    );
    let response = transfer_limited(
        stream,
        request.as_bytes(),
        Duration::from_secs(60),
        artifact.bytes + 4096,
    )
    .map_err(|e| e.to_string())?;
    if !response.starts_with(b"HTTP/1.0 200 ") && !response.starts_with(b"HTTP/1.1 200 ") {
        return Err("object HTTP status was not 200".into());
    }
    let split = response
        .windows(4)
        .position(|s| s == b"\r\n\r\n")
        .ok_or("missing headers")?
        + 4;
    let data = response[split..].to_vec();
    artifact.verify(&data)?;
    Ok(data)
}

#[cfg(not(target_os = "horizon"))]
fn connect(address: SocketAddr) -> io::Result<TcpStream> {
    TcpStream::connect_timeout(&address, Duration::from_secs(2))
}

#[cfg(target_os = "horizon")]
fn connect(address: SocketAddr) -> io::Result<TcpStream> {
    use std::os::fd::FromRawFd;
    unsafe extern "C" {
        fn vibe_connect_ipv4(address: u32, port: u16, timeout_ms: i32) -> i32;
    }
    let SocketAddr::V4(address) = address else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "IPv4 required"));
    };
    // The helper uses SDK headers and returns ownership of a nonblocking socket.
    // It preserves errno and closes the descriptor on every failure path.
    let fd = unsafe {
        vibe_connect_ipv4(
            u32::from_ne_bytes(address.ip().octets()),
            address.port(),
            2000,
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { TcpStream::from_raw_fd(fd) })
    }
}

fn transfer(stream: TcpStream, request: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
    transfer_limited(stream, request, timeout, 8192)
}

fn transfer_limited(
    mut stream: TcpStream,
    request: &[u8],
    timeout: Duration,
    limit: usize,
) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let mut written = 0;
    let mut response = Vec::new();
    let mut buffer = [0u8; 2048];
    loop {
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let result = if written < request.len() {
            stream.write(&request[written..]).inspect(|&n| {
                written += n;
            })
        } else {
            stream.read(&mut buffer).inspect(|&n| {
                response.extend_from_slice(&buffer[..n]);
            })
        };
        match result {
            Ok(0) if written == request.len() => return Ok(response),
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(_) if response.len() > limit => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "response exceeds limit",
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn accepts_fragmented_http_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            assert!(request.starts_with(b"POST /s/test/telemetry HTTP/1.0"));
            let mut body = [0; 2];
            socket.read_exact(&mut body).unwrap();
            assert_eq!(&body, b"{}");
            socket.write_all(b"HTTP/1.0 200 OK\r\n\r\n").unwrap();
            thread::sleep(Duration::from_millis(5));
            socket.write_all(br#"{"command":null}"#).unwrap();
        });
        assert_eq!(
            exchange(address, "test", &serde_json::json!({})).unwrap(),
            serde_json::json!({"command":null})
        );
        server.join().unwrap();
    }

    #[test]
    fn silent_peer_cannot_stall_forever() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (_peer, _) = listener.accept().unwrap();
        client.set_nonblocking(true).unwrap();
        assert_eq!(
            transfer(client, b"request", Duration::from_millis(10))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn rejects_oversized_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        client.set_nonblocking(true).unwrap();
        let writer = thread::spawn(move || {
            let _ = peer.write_all(&[b'x'; 10_000]);
        });
        assert_eq!(
            transfer(client, b"", Duration::from_secs(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        writer.join().unwrap();
    }
}
