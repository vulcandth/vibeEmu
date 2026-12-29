//! Two-player [BGB 1.4](https://bgb.bircd.org/bgblink.html) cables and
//! four-player DMG-07 rooms. Each session owns one serial port.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use log::{debug, trace, warn};
use vibe_emu_core::{
    GameBoy,
    serial::{LinkPort, NullLinkPort, SerialTransferClock, serial_dot_cycles_per_bit},
};

mod room;
pub use room::Room;

#[cfg(test)]
mod tests;
mod worker;

const CMD_VERSION: u8 = 1;
const CMD_JOYPAD: u8 = 101;
const CMD_SYNC1: u8 = 104;
const CMD_SYNC2: u8 = 105;
const CMD_SYNC3: u8 = 106;
const CMD_STATUS: u8 = 108;
const CMD_WANTDISCONNECT: u8 = 109;

const STATUS_RUNNING: u8 = 0x01;
const STATUS_PAUSED: u8 = 0x02;
const STATUS_SUPPORT_RECONNECT: u8 = 0x04;

const LINK_TRANSFER_TIMEOUT: Duration = Duration::from_millis(1000);
const CONNECT_RETRY_INTERVAL: Duration = Duration::from_millis(300);
const CONNECT_ATTEMPT_TIMEOUT: Duration = Duration::from_millis(800);
const CONNECT_RETRY_WINDOW: Duration = Duration::from_secs(12);
const RX_PACKET_SIZE: usize = 8;

#[derive(Clone, Copy, Default)]
struct BgbPacket {
    b1: u8,
    b2: u8,
    b3: u8,
    b4: u8,
    i1: u32,
}

impl BgbPacket {
    fn to_bytes(self) -> [u8; RX_PACKET_SIZE] {
        let mut buf = [0u8; RX_PACKET_SIZE];
        buf[0] = self.b1;
        buf[1] = self.b2;
        buf[2] = self.b3;
        buf[3] = self.b4;
        buf[4..8].copy_from_slice(&self.i1.to_le_bytes());
        buf
    }

    fn from_bytes(buf: &[u8; RX_PACKET_SIZE]) -> Self {
        Self {
            b1: buf[0],
            b2: buf[1],
            b3: buf[2],
            b4: buf[3],
            i1: u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
        }
    }

    fn version() -> Self {
        Self {
            b1: CMD_VERSION,
            b2: 1,
            b3: 4,
            b4: 0,
            i1: 0,
        }
    }

    fn status(paused: bool) -> Self {
        let flags =
            STATUS_RUNNING | STATUS_SUPPORT_RECONNECT | if paused { STATUS_PAUSED } else { 0 };
        Self {
            b1: CMD_STATUS,
            b2: flags,
            b3: 0,
            b4: 0,
            i1: 0,
        }
    }

    fn sync1(data: u8, control: u8, timestamp: u32) -> Self {
        Self {
            b1: CMD_SYNC1,
            b2: data,
            b3: sanitize_sync1_control(control),
            b4: 0,
            i1: timestamp,
        }
    }

    fn sync2(data: u8, response_to_sync1: bool) -> Self {
        // BGB 1.6.6 sets b4 for a direct reply, unlike its unsolicited
        // external-clock announcements. Also accept b4=0 in replies
        // as specified by the published 1.4 protocol.
        Self {
            b1: CMD_SYNC2,
            b2: data,
            b3: 0x80,
            b4: u8::from(response_to_sync1),
            i1: 0,
        }
    }

    fn sync3_ack() -> Self {
        Self {
            b1: CMD_SYNC3,
            b2: 1,
            b3: 0,
            b4: 0,
            i1: 0,
        }
    }

    fn sync3_timestamp(timestamp: u32) -> Self {
        Self {
            b1: CMD_SYNC3,
            b2: 0,
            b3: 0,
            b4: 0,
            i1: timestamp & 0x7FFF_FFFF,
        }
    }

    fn want_disconnect() -> Self {
        Self {
            b1: CMD_WANTDISCONNECT,
            b2: 0,
            b3: 0,
            b4: 0,
            i1: 0,
        }
    }
}

fn sanitize_sync1_control(control: u8) -> u8 {
    // Only bits 0,1,2,7 are valid in SYNC1 control.
    0x81 | (control & 0x06)
}

fn bgb_sync1_control_value(high_speed: bool, double_speed: bool) -> u8 {
    0x80 | 0x01 | ((high_speed as u8) << 1) | ((double_speed as u8) << 2)
}

fn bgb_sync1_control_to_dot_cycles_per_bit(control: u8) -> u32 {
    let high_speed = (control & 0x02) != 0;
    let double_speed = (control & 0x04) != 0;
    serial_dot_cycles_per_bit(high_speed, double_speed)
}

/// A network cable is opened explicitly for one game. The host is the
/// machine that listens, independently of which player supplies the clock.
#[derive(Debug, Clone)]
pub enum Request {
    /// Accept peers at this address. Port zero requests an ephemeral port.
    Listen(SocketAddr),
    /// Connect to a peer using an IP address or DNS name.
    Connect { host: String, port: u16 },
}

impl Request {
    /// Listen on all IPv4 interfaces only by explicit request.
    /// Require a fixed port so the other player can enter the same one.
    pub fn network(listen: bool, host: &str, port: u16) -> Option<Self> {
        let host = host.trim();
        if port == 0 {
            return None;
        }
        if listen {
            Some(Self::Listen(([0, 0, 0, 0], port).into()))
        } else if !host.is_empty() && host.len() <= 253 && !host.chars().any(char::is_whitespace) {
            Some(Self::Connect {
                host: host.to_owned(),
                port,
            })
        } else {
            None
        }
    }
}

/// The latest state replaces all earlier transitions, even if the UI was asleep.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Status {
    #[default]
    Disconnected,
    Connecting,
    Listening {
        port: u16,
    },
    Connected {
        peer_paused: bool,
    },
    /// The room has a player number and can drive an adapter port.
    Room(Room),
    Error(String),
}

impl Status {
    /// An attempt in progress also reserves the serial port.
    pub fn in_use(&self) -> bool {
        !matches!(self, Self::Disconnected | Self::Error(_))
    }

    pub fn connected(&self) -> bool {
        matches!(self, Self::Connected { .. } | Self::Room(_))
    }

    pub fn peer_paused(&self) -> bool {
        matches!(self, Self::Connected { peer_paused: true })
            || matches!(self, Self::Room(room) if room.peer_paused())
    }
}

// No sockets or waits are serviced with this mutex held. One pending byte
// in each direction keeps the emulation and network threads in lockstep.
#[derive(Default)]
struct LinkState {
    status: Status,
    stopped: bool,
    paused: bool,
    // Wait until the frontend has attached the cable or acknowledged a
    // remote resume. The UI can be between polls for more than two frames.
    frontend_waiting: bool,
    handshake: Option<TcpStream>,
    events: Option<std::sync::mpsc::SyncSender<worker::Event>>,
    remote_supports_reconnect: bool,
    timestamp: u32,
    sync_due: Option<u32>,
    master: Master,
    master_control: u8,
    // Last level driven by a connected partner, expanded to eight bits.
    idle_input: u8,
    slave_outgoing: Option<u8>,
    external: Option<External>,
}

impl LinkState {
    fn suspended(&self) -> bool {
        self.paused || self.status.peer_paused() || self.frontend_waiting
    }

    fn disarm_receiver(&mut self) {
        self.slave_outgoing = None;
        if self.external.take().is_some() {
            // A queued request can now start waiting for the game to rearm SC.
            self.wake();
        }
    }
}

/// Only one internal-clock request can be on the wire at a time. BGB
/// has no request IDs. Drain a cancelled byte's reply before reusing it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Master {
    #[default]
    Idle,
    Queued(u8),
    Waiting(u8),
    Cancelled,
    // We can deliver the colliding byte, but our own request is on
    // the wire and a reply may still arrive after the next SC write.
    Collision(u8),
    Received(u8),
}

impl Master {
    fn cancel(&mut self) {
        *self = match self {
            Self::Waiting(_) | Self::Collision(_) | Self::Cancelled => Self::Cancelled,
            _ => Self::Idle,
        };
    }
}

struct External {
    data: u8,
    period: u32,
    elapsed: u32,
}

type Shared = Arc<Mutex<LinkState>>;

/// The UI owns the active attempt. Dropping or cancelling a session never
/// joins its network thread or reuses its state for another cartridge.
#[derive(Default)]
pub struct Cable {
    session: Option<Session>,
    status: Status,
}

enum Session {
    Bgb(BgbSession),
    Room(room::Session),
}

struct BgbSession {
    state: Shared,
    worker: thread::Thread,
}

impl Drop for BgbSession {
    fn drop(&mut self) {
        let socket = {
            let mut state = self.state.lock().unwrap();
            state.stopped = true;
            state.wake();
            state.handshake.take()
        };
        // Interrupt a peer that has accepted but never sent the version.
        // Established sockets are closed by the worker after WANTDISCONNECT.
        if let Some(socket) = socket {
            let _ = socket.shutdown(Shutdown::Both);
        }
        self.worker.unpark();
    }
}

impl Cable {
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Host or join a DMG-07 room. The host occupies port one and owns
    /// the adapter. Start only one cable or room per machine.
    pub fn start_room(&mut self, request: Request, paused: bool) {
        if self.session.is_some() {
            return;
        }
        match room::Session::open(request, paused) {
            Ok(session) => {
                self.status = Status::Connecting;
                self.session = Some(Session::Room(session));
            }
            Err(e) => self.status = Status::Error(e),
        }
    }

    /// Begin a fresh BGB connection without DNS or socket I/O on this thread.
    pub fn start(&mut self, request: Request, paused: bool) {
        if self.session.is_none()
            && let Err(error) = self.try_start(request, paused)
        {
            self.status = Status::Error(error);
        }
    }

    fn try_start(&mut self, request: Request, paused: bool) -> Result<(), String> {
        if let Request::Connect { host, port } = &request
            && (host.trim().is_empty() || *port == 0)
        {
            return Err("Enter the other player's host and port.".into());
        }
        let state = Arc::new(Mutex::new(LinkState {
            status: Status::Connecting,
            paused,
            frontend_waiting: true,
            ..Default::default()
        }));
        let line = Arc::clone(&state);
        let worker = thread::Builder::new()
            .name("BGB link".into())
            .spawn(move || worker::run(line, request))
            .map_err(|err| format!("Could not start the link cable: {err}"))?;
        self.status = Status::Connecting;
        self.session = Some(Session::Bgb(BgbSession {
            state,
            worker: worker.thread().clone(),
        }));
        Ok(())
    }

    /// Only local pauses should propagate. Echoing a peer's pause to them
    /// would leave both games waiting for each other to resume.
    pub fn set_paused(&self, paused: bool) {
        if let Some(Session::Room(room)) = &self.session {
            room.set_paused(paused);
        } else if let Some(Session::Bgb(session)) = &self.session {
            let mut line = session.state.lock().unwrap();
            if line.paused != paused {
                line.paused = paused;
                line.wake();
            }
        }
    }

    /// Allows a UI to avoid locking a running machine unless the link changed.
    pub fn changed(&self) -> bool {
        match &self.session {
            Some(Session::Bgb(s)) => s.state.lock().unwrap().status != self.status,
            Some(Session::Room(room)) => room.status() != self.status,
            None => false,
        }
    }

    /// Synchronize the serial port and its clock on the emulator thread or
    /// with the machine stopped. Check the new status after this call.
    pub fn poll(&mut self, gb: &mut GameBoy, clock: &mut Option<Clock>) {
        let Some(session) = &self.session else { return };
        let next = match session {
            Session::Bgb(session) => {
                let mut line = session.state.lock().unwrap();
                if line.status == self.status {
                    return;
                }
                let next = line.status.clone();
                if next.connected() {
                    // The worker sees status packets first. Hold the incoming
                    // byte until the game thread sees the resume as well.
                    line.frontend_waiting = next.peer_paused();
                    line.wake();
                }
                next
            }
            Session::Room(room) => room.status(),
        };
        if next.connected() && !self.status.connected() {
            *clock = Some(Clock(match session {
                Session::Room(room) => Driver::Room(room.clock(gb)),
                Session::Bgb(session) => {
                    let state = Arc::clone(&session.state);
                    gb.replace_link(Box::new(NetworkLinkPort {
                        state: Arc::clone(&state),
                        dots: 0,
                        clock_hz: gb.model().clock_hz(),
                    }));
                    Driver::Bgb(BgbClock { state })
                }
            }));
        } else if !next.in_use() {
            self.disconnect(gb, clock);
        }
        self.status = next;
    }

    /// Stop listening, cancel a connection attempt, or detach the active port.
    pub fn disconnect(&mut self, gb: &mut GameBoy, clock: &mut Option<Clock>) {
        self.session = None;
        self.status = Status::Disconnected;
        if clock.take().is_some() {
            gb.replace_link(Box::new(NullLinkPort::default()));
        }
    }
}

/// Service one attached cable using actual elapsed machine time, independent
/// of display frames, DIV writes, CGB double speed and host scheduling.
pub struct Clock(Driver);

enum Driver {
    Bgb(BgbClock),
    Room(room::Clock),
}

impl Clock {
    /// BGB keeps an in-progress display frame running while an internal
    /// clock transfer is outstanding. Check this only between frames.
    pub fn waiting_for_reply(&self) -> bool {
        matches!(&self.0, Driver::Bgb(c) if c.waiting_for_reply())
    }

    /// Call before each run slice or single step. At a DMG-07 packet
    /// boundary, a missing packet must stop all further machine time.
    /// Give the network worker at most the supplied duration to provide it.
    pub fn ready(&mut self, timeout: Duration) -> bool {
        match &mut self.0 {
            Driver::Bgb(_) => true,
            Driver::Room(c) => c.ready(timeout),
        }
    }

    /// Call after each slice, including the one that ends a frame.
    pub fn advance(&mut self, gb: &mut GameBoy, dots: u64) {
        match &mut self.0 {
            Driver::Bgb(c) => c.advance(gb, dots),
            Driver::Room(c) => c.advance(gb, dots),
        }
    }
}

struct BgbClock {
    state: Shared,
}

impl BgbClock {
    /// Hold the next display frame while a local clock request awaits a reply.
    ///
    /// A slow peer synchronizes to our timestamps. Running more frames while
    /// it catches up puts each successive byte further ahead, eventually
    /// timing out a healthy connection. Finish the current frame, then keep
    /// servicing input and link events without advancing the next frame.
    /// A passive receiver must keep running so it can arm its serial port.
    pub fn waiting_for_reply(&self) -> bool {
        let line = self.state.lock().unwrap();
        line.status.connected() && matches!(line.master, Master::Queued(_) | Master::Waiting(_))
    }

    /// Call after every run slice, including the slice that ends a frame.
    pub fn advance(&mut self, gb: &mut GameBoy, dots: u64) {
        let pulses = {
            let mut line = self.state.lock().unwrap();
            let pending = gb.pending_external_byte();
            if line.master != Master::Idle && (pending.is_some() || !gb.inspect().serial().active) {
                line.master.cancel();
            }
            let Some(byte) = pending else {
                line.disarm_receiver();
                return;
            };
            if line.slave_outgoing.replace(byte).is_none() {
                line.wake();
            }
            let Some(transfer) = &mut line.external else {
                return;
            };
            let elapsed = u64::from(transfer.elapsed).saturating_add(dots);
            let period = u64::from(transfer.period);
            transfer.elapsed = (elapsed % period) as u32;
            (elapsed / period).min(8) as u8
        };
        if pulses != 0 {
            // The core calls back through NetworkLinkPort on the first pulse.
            gb.clock_link(pulses);
            if gb.pending_external_byte().is_none() {
                self.state.lock().unwrap().disarm_receiver();
            }
        }
    }
}

struct NetworkLinkPort {
    state: Shared,
    dots: u64,
    clock_hz: u32,
}

impl NetworkLinkPort {
    fn timestamp(&self) -> u32 {
        // One link tick is 1/2^21 second. The original Super Game Boy
        // derives its dot rate from the SNES and isn't a 4 MiHz machine.
        let ticks = if self.clock_hz == 4_194_304 {
            self.dots >> 1
        } else {
            ((u128::from(self.dots) << 21) / u128::from(self.clock_hz)) as u64
        };
        ticks as u32 & 0x7fff_ffff
    }
}

impl LinkPort for NetworkLinkPort {
    fn requires_instruction_polling(&self) -> bool {
        // The core yields for active transfers even when idle time is batched.
        false
    }

    fn advance_time(&mut self, dots: u32, _clock_hz: u32) {
        let before = self.dots;
        self.dots = self.dots.wrapping_add(u64::from(dots));
        // BGB sends a time update about once per 2048 link clocks.
        // Coalesce ticks if the network worker falls behind. The high bit
        // is reserved and the half-tick stays in the dot accumulator.
        if self.dots >> 12 != before >> 12 {
            let mut state = self.state.lock().unwrap();
            if state.sync_due.replace(self.timestamp()).is_none() {
                state.wake();
            }
        }
    }

    fn transfer(&mut self, byte: u8) -> u8 {
        let start = Instant::now();
        loop {
            if let Some(response) = self.try_transfer(byte) {
                return response;
            }

            if start.elapsed() > LINK_TRANSFER_TIMEOUT {
                warn!("Link: transfer 0x{:02X} timeout", byte);
                if let Ok(mut s) = self.state.lock() {
                    s.master.cancel();
                }
                return 0xFF;
            }

            std::thread::sleep(Duration::from_micros(100));
        }
    }

    fn try_transfer(&mut self, byte: u8) -> Option<u8> {
        self.try_transfer_with_clock(byte, SerialTransferClock::default())
    }

    fn try_transfer_with_clock(&mut self, byte: u8, clock: SerialTransferClock) -> Option<u8> {
        let mut state = self.state.lock().ok()?;

        if let Master::Received(response) | Master::Collision(response) = state.master {
            state.master.cancel();
            debug!(
                "Link: master transfer complete, sent 0x{:02X} received 0x{:02X}",
                byte, response
            );
            return Some(response);
        }

        if !state.status.connected() {
            state.master = Master::Idle;
            return Some(0xFF);
        }

        if matches!(state.master, Master::Waiting(_) | Master::Cancelled) {
            return None;
        }

        // BGB uses 31-bit timestamps at 2 MiHz. A DIV write must not
        // advance or reset the cable's time base. Retain fractional ticks.
        state.timestamp = self.timestamp();
        state.sync_due = None;
        state.master_control = bgb_sync1_control_value(clock.high_speed, clock.double_speed);
        if state.master == Master::Idle {
            state.wake();
        }
        state.master = Master::Queued(byte);
        None
    }

    fn try_external_transfer(&mut self, _byte: u8) -> Option<u8> {
        let line = self.state.lock().ok()?;
        if !line.status.connected() {
            return Some(0xff);
        }
        line.external.as_ref().map(|transfer| transfer.data)
    }
}
