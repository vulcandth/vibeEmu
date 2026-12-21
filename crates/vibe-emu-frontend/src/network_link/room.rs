//! DMG-07 room. TCP workers transport one adapter packet per round.
//! Emulated time, including all the clocks inside it, stays in the core.
use super::*;
use std::sync::{
    Condvar,
    mpsc::{self, Receiver, SyncSender},
};
use vibe_emu_core::{
    four_player::{Adapter, Packet, Phase, Port, Reply},
    gameboy::Player,
};
use wire::{Message, Socket};

mod host;
mod wire;

const HEARTBEAT: Duration = Duration::from_secs(2);
const LOST: Duration = Duration::from_secs(15);
const HANDSHAKE: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(80);

/// One local console in a four-player room. In all masks bit 0 is player 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// TCP port of the host.
    pub port: u16,
    /// This console's physical adapter port.
    pub player: Player,
    /// Consoles connected to the network room.
    pub members: u8,
    /// Members whose games answered the adapter.
    pub ready: u8,
    /// Members with a local pause, including the host.
    pub paused: u8,
    /// The game has left the adapter lobby. New players must wait.
    pub playing: bool,
}

impl Room {
    /// Stable one-based player number, also used on the adapter wire.
    pub fn number(self) -> u8 {
        self.player as u8 + 1
    }

    /// Labels for the four physical seats in port order. A network
    /// connection does not imply that its game has answered the adapter.
    pub fn seats(self) -> [&'static str; 4] {
        std::array::from_fn(|i| {
            let bit = 1 << i;
            if self.members & bit == 0 {
                if self.playing { "Empty" } else { "Open" }
            } else if self.paused & bit != 0 {
                "Paused"
            } else if self.ready & bit == 0 {
                "Connected"
            } else if self.playing {
                "Playing"
            } else {
                "Ready"
            }
        })
    }

    pub(super) fn peer_paused(self) -> bool {
        self.paused & !(1 << self.player as u8) != 0
    }
}

enum Event {
    Local,
    // Socket identifiers are never reused when a player leaves a lobby.
    // A late read or EOF from that socket cannot affect its replacement.
    Remote(u64, Option<Message>),
}

struct Local {
    stopped: bool,
    status: Status,
    paused: bool,
    packet: Option<(u32, Packet)>,
    reply: Option<(u32, Reply)>,
}

struct Line {
    state: Mutex<Local>,
    packet: Condvar,
    events: SyncSender<Event>,
}

impl Line {
    fn wake(&self) {
        // A full inbox already guarantees the worker will read local state.
        let _ = self.events.try_send(Event::Local);
    }

    fn packet(&self, id: u32, packet: Packet) {
        let mut local = self.state.lock().unwrap();
        debug_assert!(local.packet.is_none());
        local.packet = Some((id, packet));
        self.packet.notify_one();
    }

    fn status(&self, status: Status) {
        self.state.lock().unwrap().status = status;
    }
}

pub(super) struct Session {
    line: Arc<Line>,
    worker: thread::Thread,
}

impl Session {
    pub fn open(request: Request, paused: bool) -> Result<Self, String> {
        if let Request::Connect { host, port } = &request
            && Request::network(false, host, *port).is_none()
        {
            return Err("Enter the host and port.".into());
        }
        let (events, rx) = mpsc::sync_channel(32);
        let line = Arc::new(Line {
            state: Mutex::new(Local {
                stopped: false,
                status: Status::Connecting,
                paused,
                packet: None,
                reply: None,
            }),
            packet: Condvar::new(),
            events,
        });
        let shared = Arc::clone(&line);
        let worker = thread::Builder::new()
            .name("DMG-07 room".into())
            .spawn(move || {
                let result = match request {
                    Request::Listen(addr) => host::run(&shared, rx, addr),
                    Request::Connect { host, port } => join(&shared, rx, host, port),
                };
                shared.status(match result {
                    Ok(()) => Status::Disconnected,
                    Err(e) => Status::Error(e),
                });
                shared.packet.notify_all();
            })
            .map_err(|e| format!("Could not start the room. {e}"))?;
        Ok(Self {
            line,
            worker: worker.thread().clone(),
        })
    }

    pub fn clock(&self, gb: &mut GameBoy) -> Clock {
        Clock {
            line: Arc::clone(&self.line),
            port: Port::attach(gb),
            id: 0,
        }
    }

    pub fn status(&self) -> Status {
        self.line.state.lock().unwrap().status.clone()
    }

    pub fn set_paused(&self, paused: bool) {
        let mut state = self.line.state.lock().unwrap();
        if state.paused != paused {
            state.paused = paused;
            self.line.wake();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.line.state.lock().unwrap().stopped = true;
        self.line.wake();
        self.line.packet.notify_all();
        self.worker.unpark();
    }
}

pub(super) struct Clock {
    line: Arc<Line>,
    port: Port,
    id: u32,
}

impl Clock {
    #[cfg(test)]
    pub(super) fn needs_packet(&self) -> bool {
        self.port.needs_packet()
    }

    pub fn ready(&mut self, timeout: Duration) -> bool {
        if !self.port.needs_packet() {
            return true;
        }
        let mut local = self.line.state.lock().unwrap();
        if !timeout.is_zero() && local.packet.is_none() {
            local = self
                .line
                .packet
                .wait_timeout_while(local, timeout, |s| {
                    s.packet.is_none()
                        && !s.stopped
                        && s.status.connected()
                        && !s.status.peer_paused()
                })
                .unwrap()
                .0;
        }
        let Some((id, packet)) = local.packet.take() else {
            return false;
        };
        self.id = id;
        self.port.begin(packet)
    }

    pub fn advance(&mut self, gb: &mut GameBoy, dots: u64) {
        if let Some(reply) = self.port.advance(gb, dots) {
            let mut local = self.line.state.lock().unwrap();
            debug_assert!(local.reply.is_none());
            local.reply = Some((self.id, reply));
            self.line.wake();
        }
    }
}

fn join(line: &Line, rx: Receiver<Event>, host: String, port: u16) -> Result<(), String> {
    let stream = worker::connect_peer(&host, port, || line.state.lock().unwrap().stopped)?;
    let mut socket = Socket::open(stream, 0, port, &line.events).map_err(|e| e.to_string())?;
    let mut paused = {
        let local = line.state.lock().unwrap();
        if local.stopped {
            return Ok(());
        }
        local.paused
    };
    let lost = || "Lost connection to the room.".to_string();
    let invalid = || "Invalid four-player room response.".to_string();
    socket.send(Message::Hello(paused)).map_err(|_| lost())?;
    let mut heartbeat = Instant::now();
    let mut player = None;
    let mut pending = None;
    let mut expected = None;
    loop {
        let event = rx.recv_timeout(POLL).ok();
        let (pause, reply) = {
            let mut local = line.state.lock().unwrap();
            if local.stopped {
                return Ok(());
            }
            (local.paused, local.reply.take())
        };
        if let Some(Event::Remote(_, message)) = event {
            socket.heard = Instant::now();
            match message {
                None => return Err(lost()),
                Some(Message::Full) if player.is_none() => return Err("The room is full.".into()),
                Some(Message::InGame) if player.is_none() => {
                    return Err("A game is in progress. Join after it ends.".into());
                }
                Some(Message::Status(room)) if player.is_none_or(|p| p == room.player) => {
                    player = Some(room.player);
                    line.status(Status::Room(room));
                }
                Some(Message::Packet(id, packet))
                    if pending.is_none()
                        && expected.is_none_or(|next| next == id)
                        && player.is_some_and(|p| {
                            packet.phase() != Phase::Ping || packet.bytes()[1] & 15 == p as u8 + 1
                        }) =>
                {
                    pending = Some(id);
                    line.packet(id, packet);
                }
                _ => return Err(invalid()),
            }
        }
        if player.is_none() && socket.heard.elapsed() >= HANDSHAKE {
            return Err("The host did not answer. Check the room type and port.".into());
        }
        if socket.heard.elapsed() >= LOST {
            return Err(lost());
        }
        if player.is_some() && (pause != paused || heartbeat.elapsed() >= HEARTBEAT) {
            socket.send(Message::Pause(pause)).map_err(|_| lost())?;
            paused = pause;
            heartbeat = Instant::now();
        }
        if let Some((id, reply)) = reply {
            if pending.take() != Some(id) {
                return Err(invalid());
            }
            socket.send(Message::Reply(id, reply)).map_err(|_| lost())?;
            expected = Some(id.wrapping_add(1));
        }
    }
}
