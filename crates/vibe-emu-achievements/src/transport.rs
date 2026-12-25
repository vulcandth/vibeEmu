//! Only the HTTP thread sees the encoded form and response. It has no
//! pointers into the emulator, the runtime, or a UI. Closing a game cancels
//! queued requests without waiting on DNS or a stalled connection.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};
use zeroize::Zeroizing;

pub(super) const ENDPOINT: &str = "https://retroachievements.org/dorequest.php";
const MAX_RESPONSE: u64 = 16 * 1024 * 1024;
pub(super) type Body = Zeroizing<Vec<u8>>;

pub(super) struct Reply {
    pub status: i32,
    pub body: Body,
}

impl Reply {
    pub fn failed(retry: bool) -> Self {
        // RC_API_SERVER_RESPONSE_[RETRYABLE_]CLIENT_ERROR
        Self {
            status: if retry { -2 } else { -1 },
            body: Body::default(),
        }
    }
}

pub(super) trait Transport: Send {
    fn submit(&self, form: Body) -> Receiver<Reply>;
}

type Job = (Body, SyncSender<Reply>);

pub(super) struct Online {
    tx: SyncSender<Job>,
    closed: Arc<AtomicBool>,
}

impl Online {
    pub fn open(agent: String) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel::<Job>(128);
        let closed = Arc::new(AtomicBool::new(false));
        let cancelled = closed.clone();
        thread::Builder::new()
            .name("achievements-http".into())
            .spawn(move || {
                let http = https(&agent);
                for (body, sender) in rx {
                    if cancelled.load(Ordering::Acquire) {
                        break;
                    }
                    let reply = send(&http, &body).unwrap_or_else(|_| Reply::failed(true));
                    let _ = sender.send(reply);
                }
            })?;
        Ok(Self { tx, closed })
    }
}

impl Drop for Online {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

impl Transport for Online {
    fn submit(&self, form: Body) -> Receiver<Reply> {
        let (tx, rx) = mpsc::sync_channel(1);
        // A full or disconnected queue drops the sender. The client can
        // retry these requests via the same path as a transport failure.
        let _ = self.tx.try_send((form, tx));
        rx
    }
}

pub(super) fn https(agent: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(agent)
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

fn send(http: &ureq::Agent, form: &[u8]) -> Result<Reply, ureq::Error> {
    let mut response = http
        .post(ENDPOINT)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(form)?;
    let status = i32::from(response.status().as_u16());
    if !(200..300).contains(&status) && !(400..600).contains(&status) {
        return Ok(Reply::failed(false));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE)
        .read_to_vec()?;
    Ok(Reply {
        status,
        body: Zeroizing::new(body),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_cannot_follow_a_redirect() {
        let agent = https("vibeEmu/0.0.1");
        let config = agent.config();
        assert!(config.https_only());
        assert_eq!(config.max_redirects(), 0);
    }
}
