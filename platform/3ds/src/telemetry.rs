//! One in-flight telemetry exchange, kept off the emulation/audio thread.
use serde_json::Value;
use std::{
    net::SocketAddr,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub struct Reply {
    pub result: Result<Value, String>,
    pub elapsed: Duration,
}
pub struct Worker {
    sender: Option<mpsc::SyncSender<Value>>,
    receiver: mpsc::Receiver<Reply>,
    handle: Option<thread::JoinHandle<()>>,
    pending: bool,
}
impl Worker {
    pub fn new(address: SocketAddr, token: String) -> std::io::Result<Self> {
        let (sender, requests) = mpsc::sync_channel(1);
        let (replies, receiver) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("telemetry".into())
            .spawn(move || {
                while let Ok(payload) = requests.recv() {
                    let start = Instant::now();
                    let result = crate::network::exchange(address, &token, &payload);
                    if replies
                        .send(Reply {
                            result,
                            elapsed: start.elapsed(),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            receiver,
            handle: Some(handle),
            pending: false,
        })
    }
    pub fn pending(&self) -> bool {
        self.pending
    }
    pub fn submit(&mut self, payload: Value) -> bool {
        if self.pending {
            return false;
        }
        if self.sender.as_ref().unwrap().try_send(payload).is_ok() {
            self.pending = true;
            true
        } else {
            false
        }
    }
    pub fn poll(&mut self) -> Option<Reply> {
        let reply = self.receiver.try_recv().ok()?;
        self.pending = false;
        Some(reply)
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.sender.take();
        // Shut the network thread down before the caller drops the SOC service.
        // Transport timeouts bound an interrupted session's shutdown wait.
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };
    #[test]
    fn stalled_exchange_does_not_block_the_producer_or_accumulate_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.strip_prefix("Content-Length: ") {
                    length = value.trim().parse().unwrap();
                }
            }
            reader.read_exact(&mut vec![0; length]).unwrap();
            ready_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            socket
                .write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 16\r\n\r\n{\"command\":null}")
                .unwrap();
        });
        let mut worker = Worker::new(address, "test".into()).unwrap();
        assert!(worker.submit(serde_json::json!({"test":1})));
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(worker.pending());
        assert!(worker.poll().is_none());
        assert!(!worker.submit(serde_json::json!({"test":2})));
        release_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let reply = loop {
            if let Some(reply) = worker.poll() {
                break reply;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        };
        assert!(reply.result.unwrap()["command"].is_null());
        assert!(!worker.pending());
        server.join().unwrap();
    }
}
