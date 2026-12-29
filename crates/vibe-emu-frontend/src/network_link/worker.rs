//! Background I/O for a single connection. The machine never waits for TCP.
use super::*;

/// Preserve partial packets across receive timeouts. In particular,
/// shutdown on another thread does not reliably interrupt a pending
/// Winsock read. Check that the consumer still exists on each timeout.
pub(super) fn read_frame<const N: usize>(
    stream: &mut impl Read,
    mut keep_waiting: impl FnMut() -> bool,
) -> io::Result<[u8; N]> {
    let mut buf = [0; N];
    let mut filled = 0;
    while filled < buf.len() {
        match stream.read(&mut buf[filled..]) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) && keep_waiting() =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(buf)
}

pub(super) fn read_packet(
    stream: &mut impl Read,
    keep_waiting: impl FnMut() -> bool,
) -> io::Result<BgbPacket> {
    Ok(BgbPacket::from_bytes(&read_frame(stream, keep_waiting)?))
}

pub(super) fn resolve_socket_addr(host: &str, port: u16) -> io::Result<SocketAddr> {
    let host = host.trim();
    let plain = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(ip) = plain.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    // Both frontends listen on IPv4. Prefer IPv4 for dual-stack names
    // (especially localhost), while supporting explicit IPv6 peers.
    (host, port)
        .to_socket_addrs()?
        .min_by_key(|addr| addr.is_ipv6())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                format!("No address for {host}"),
            )
        })
}

/// BGB 1.4 uses the same handshake in both directions. Send our own
/// status immediately after version negotiation, including a menu pause.
pub(super) fn negotiate(stream: &mut TcpStream, paused: bool) -> io::Result<(bool, bool)> {
    stream.set_nonblocking(false)?;
    let timeout = Some(Duration::from_secs(5));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    stream.write_all(&BgbPacket::version().to_bytes())?;
    let version = read_packet(stream, || false)?;
    if version.b1 != CMD_VERSION || version.b2 != 1 || version.b3 != 4 || version.b4 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected BGB link version 1.4.",
        ));
    }
    stream.write_all(&BgbPacket::status(paused).to_bytes())?;
    let status = read_packet(stream, || false)?;
    if status.b1 != CMD_STATUS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a BGB status packet.",
        ));
    }
    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    stream.set_write_timeout(Some(LINK_TRANSFER_TIMEOUT))?;
    Ok((
        status.b2 & STATUS_PAUSED != 0,
        status.b2 & STATUS_SUPPORT_RECONNECT != 0,
    ))
}

fn queue_packet(tx_queue: &mut VecDeque<u8>, packet: BgbPacket) {
    tx_queue.extend(packet.to_bytes());
}

pub(super) fn run(line: Shared, request: Request) {
    let result = connect(&line, request).and_then(|stream| session(&line, stream));
    let mut state = line.lock().unwrap();
    state.status = match result {
        Err(e) if !state.stopped => {
            warn!("Link: {e}");
            Status::Error(e)
        }
        _ => Status::Disconnected,
    };
}

fn session(line: &Shared, mut stream: TcpStream) -> Result<(), String> {
    let _ = stream.set_nodelay(true);
    let cancel = stream.try_clone().map_err(|e| e.to_string())?;
    let paused = {
        let mut state = line.lock().unwrap();
        if state.stopped {
            return Ok(());
        }
        state.handshake = Some(cancel);
        state.paused
    };
    let result = negotiate(&mut stream, paused);
    {
        let mut state = line.lock().unwrap();
        state.handshake = None;
        if state.stopped {
            return Ok(());
        }
        let (peer_paused, reconnect) =
            result.map_err(|e| format!("The BGB 1.4 handshake failed. {e}"))?;
        state.status = Status::Connected { peer_paused };
        state.remote_supports_reconnect = reconnect;
    }
    exchange(line, stream, paused)
}

fn connect(line: &Shared, request: Request) -> Result<TcpStream, String> {
    match request {
        Request::Listen(address) => {
            let listener = TcpListener::bind(address)
                .map_err(|e| format!("Could not listen on port {}. {e}", address.port()))?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            line.lock().unwrap().status = Status::Listening { port };
            while !line.lock().unwrap().stopped {
                match listener.accept() {
                    Ok((stream, _)) => return Ok(stream),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::park_timeout(Duration::from_millis(12))
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(format!("Could not accept a link connection. {e}")),
                }
            }
        }
        Request::Connect { host, port } => {
            return connect_peer(&host, port, || line.lock().unwrap().stopped);
        }
    }
    Err("Cancelled".into())
}

pub(super) fn connect_peer(
    host: &str,
    port: u16,
    stopped: impl Fn() -> bool,
) -> Result<TcpStream, String> {
    let addr =
        resolve_socket_addr(host, port).map_err(|e| format!("Could not find {host}. {e}"))?;
    let until = Instant::now() + CONNECT_RETRY_WINDOW;
    while !stopped() {
        match TcpStream::connect_timeout(&addr, CONNECT_ATTEMPT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(e) if Instant::now() >= until => {
                return Err(format!("Could not connect to {addr}. {e}"));
            }
            Err(_) => thread::park_timeout(CONNECT_RETRY_INTERVAL),
        }
    }
    Err("Cancelled".into())
}

/// The receiver blocks in the OS, which wakes it immediately for a packet.
/// Polling with even a short sleep can cost a full 16 ms timer tick on
/// Windows. BGB can send a synchronization packet every millisecond.
pub(super) enum Event {
    Update,
    Received(io::Result<BgbPacket>),
}

impl LinkState {
    pub(super) fn wake(&self) {
        if let Some(events) = &self.events {
            // A full channel already guarantees a check of the shared state.
            let _ = events.try_send(Event::Update);
        }
    }
}

fn exchange(line: &Shared, mut stream: TcpStream, paused: bool) -> Result<(), String> {
    let mut input = stream.try_clone().map_err(|e| e.to_string())?;
    let (tx, rx) = std::sync::mpsc::sync_channel(64);
    line.lock().unwrap().events = Some(tx.clone());
    let reader = thread::Builder::new()
        .name("BGB receive".into())
        .spawn(move || {
            loop {
                let packet = read_packet(&mut input, || {
                    !matches!(
                        tx.try_send(Event::Update),
                        Err(std::sync::mpsc::TrySendError::Disconnected(_))
                    )
                });
                let last = packet.is_err();
                if tx.send(Event::Received(packet)).is_err() || last {
                    break;
                }
            }
        })
        .map_err(|e| format!("Could not receive link data. {e}"))?;

    let result = transmit(line, &mut stream, rx, paused);
    // Wake pending reads on platforms where shutdown interrupts them.
    // Dropping the receiver in transmit also releases a full send queue.
    let _ = stream.shutdown(Shutdown::Both);
    let _ = reader.join();
    result.map_err(|e| format!("Link interrupted. {e}"))
}

/// BGB may start the next byte while the other emulator is between
/// frames. Keep at most one request until it arms SC. Never block the
/// emulator thread or let a missing receiver hold the link indefinitely.
#[derive(Default)]
pub(super) struct ReceiverSlot {
    pending: Option<BgbPacket>,
    deadline: Option<Instant>,
    shifting: bool,
}

const RECEIVER_WAIT: Duration = Duration::from_millis(34);

impl ReceiverSlot {
    pub(super) fn accept(&mut self, packet: BgbPacket, now: Instant) -> Option<BgbPacket> {
        if packet.b1 == CMD_SYNC1 {
            // Retransmission must neither replace the earlier data nor
            // restart the two-frame deadline.
            if self.pending.is_none() {
                self.pending = Some(packet);
                self.deadline = Some(now + RECEIVER_WAIT);
            }
            None
        } else {
            Some(packet)
        }
    }

    pub(super) fn ready(&mut self, state: &LinkState, now: Instant) -> Option<BgbPacket> {
        self.pending?;
        if state.suspended() {
            // Do not expire a byte (or spin on a past deadline) while
            // neither game can advance. Resume grants two running frames.
            self.deadline = None;
            return None;
        }
        // SYNC2 leaves the socket before the receiving Game Boy finishes
        // shifting that byte. A host stall must not use up the game's
        // two-frame window to rearm SC. Bound a stuck shift separately,
        // leaving time for a response before the sender gives up.
        let shifting = state.external.is_some();
        if self.shifting != shifting {
            self.shifting = shifting;
            self.deadline = None;
        }
        let wait = if shifting {
            LINK_TRANSFER_TIMEOUT / 2
        } else {
            RECEIVER_WAIT
        };
        if now >= *self.deadline.get_or_insert(now + wait)
            || matches!(state.master, Master::Waiting(_) | Master::Queued(_))
            || (state.slave_outgoing.is_some() && state.external.is_none())
        {
            self.deadline = None;
            self.shifting = false;
            return self.pending.take();
        }
        None
    }
}

fn transmit(
    line: &Shared,
    stream: &mut TcpStream,
    rx: std::sync::mpsc::Receiver<Event>,
    mut paused: bool,
) -> io::Result<()> {
    use std::sync::mpsc::RecvTimeoutError;
    let mut tx = VecDeque::new();
    let mut incoming = None;
    let mut slot = ReceiverSlot::default();
    let mut reply_due = None;
    loop {
        {
            let mut state = line.lock().unwrap();
            if state.stopped {
                let notify = state.remote_supports_reconnect;
                drop(state);
                if notify {
                    let _ = stream.write_all(&BgbPacket::want_disconnect().to_bytes());
                }
                return Ok(());
            }
            let now = Instant::now();
            if let Some(packet) = incoming.take().and_then(|p| slot.accept(p, now)) {
                handle_packet(packet, &mut state, &mut tx);
            }
            if let Some(packet) = slot.ready(&state, now) {
                handle_packet(packet, &mut state, &mut tx);
            }
            if paused != state.paused {
                paused = state.paused;
                queue_packet(&mut tx, BgbPacket::status(paused));
            }
            if let Master::Queued(byte) = state.master
                && !state.suspended()
            {
                reply_due = Some(now + LINK_TRANSFER_TIMEOUT);
                state.master = Master::Waiting(byte);
                queue_packet(
                    &mut tx,
                    BgbPacket::sync1(byte, state.master_control, state.timestamp),
                );
            } else if let Some(timestamp) = state.sync_due.take() {
                queue_packet(&mut tx, BgbPacket::sync3_timestamp(timestamp));
            }
            // Idle peers need send nothing. Only time out a missing reply
            // to a byte already sent, and allow either player to pause.
            if !matches!(
                state.master,
                Master::Waiting(_) | Master::Collision(_) | Master::Cancelled
            ) || state.suspended()
            {
                reply_due = None;
            } else if now >= *reply_due.get_or_insert(now + LINK_TRANSFER_TIMEOUT) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "No reply to a serial transfer.",
                ));
            }
        }
        if !tx.is_empty() {
            stream.write_all(tx.make_contiguous())?;
            tx.clear();
        }
        let next = reply_due.into_iter().chain(slot.deadline).min();
        let event = match next {
            Some(next) => match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Ok(event) => event,
            },
            None => match rx.recv() {
                Ok(event) => event,
                Err(_) => return Ok(()),
            },
        };
        if let Event::Received(result) = event {
            match result {
                Ok(p) if p.b1 == CMD_WANTDISCONNECT => return Ok(()),
                Ok(p) => incoming = Some(p),
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    }
}

// BGB 1.6.6 holds the last data bit on an inactive connected line.
// A disconnected cable is separate and reads as 0xff in the core.
fn idle_byte(last: u8) -> u8 {
    0u8.wrapping_sub(last & 1)
}

pub(super) fn handle_packet(packet: BgbPacket, state: &mut LinkState, tx: &mut VecDeque<u8>) {
    match (packet.b1, packet.b2) {
        (CMD_STATUS, _) => {
            state.status = Status::Connected {
                peer_paused: packet.b2 & STATUS_PAUSED != 0,
            };
            state.remote_supports_reconnect = packet.b2 & STATUS_SUPPORT_RECONNECT != 0;
        }
        (CMD_SYNC1, _) => {
            let response =
                if let Master::Waiting(outgoing) | Master::Queued(outgoing) = state.master {
                    // Both players used their internal clock. Exchange the two
                    // active bytes and ignore a late SYNC2 for this collision.
                    state.master = if matches!(state.master, Master::Waiting(_)) {
                        Master::Collision(packet.b2)
                    } else {
                        Master::Received(packet.b2)
                    };
                    BgbPacket::sync2(outgoing, true)
                } else if let Some(outgoing) = state.slave_outgoing
                    && state.external.is_none()
                {
                    state.external = Some(External {
                        data: packet.b2,
                        period: bgb_sync1_control_to_dot_cycles_per_bit(packet.b3),
                        elapsed: 0,
                    });
                    BgbPacket::sync2(outgoing, true)
                } else {
                    // The receiver did not arm SC in time for this byte.
                    BgbPacket::sync3_ack()
                };
            if response.b1 == CMD_SYNC2 {
                state.idle_input = idle_byte(packet.b2);
            }
            queue_packet(tx, response);
        }
        (CMD_SYNC2, _) | (CMD_SYNC3, 1) => {
            state.master = match state.master {
                Master::Waiting(_) if packet.b1 == CMD_SYNC2 => {
                    state.idle_input = idle_byte(packet.b2);
                    Master::Received(packet.b2)
                }
                // A SYNC3 acknowledgement means the other side was not
                // doing an external transfer. The internal clock still
                // runs. Never retransmit and steal the next game byte.
                Master::Waiting(_) => Master::Received(state.idle_input),
                Master::Collision(data) => Master::Received(data),
                Master::Cancelled => Master::Idle,
                other => other,
            };
        }
        // Both peers send their own local time, independently of
        // incoming timestamps. Echoes can make a peer count time twice.
        (CMD_SYNC3, _) => {}
        (CMD_JOYPAD, _) => {} // Optional remote control is intentionally disabled.
        _ => trace!("Link: ignoring command {}", packet.b1),
    }
}
