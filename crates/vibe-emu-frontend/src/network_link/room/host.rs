//! The host is player one. Only this worker advances the adapter.
use super::*;

struct Peer {
    socket: Socket,
    player: Option<Player>,
    paused: bool,
    last: Option<Room>,
    sent: Option<u32>,
}

impl Peer {
    fn publish(&mut self, room: Room, id: u32, packet: Packet, heartbeat: bool) -> io::Result<()> {
        if self.last != Some(room) || heartbeat {
            self.socket.send(Message::Status(room))?;
            self.last = Some(room);
        }
        if self.sent != Some(id) {
            self.socket.send(Message::Packet(id, packet))?;
            self.sent = Some(id);
        }
        Ok(())
    }
}

struct Host {
    hub: Adapter,
    port: u16,
    peers: Vec<Peer>,
    round: u32,
    replies: [Reply; 4],
    received: u8,
    heartbeat: Instant,
    progress: Instant,
}

impl Host {
    fn new(port: u16) -> Self {
        Self {
            hub: Adapter::default(),
            port,
            peers: Vec::new(),
            round: 0,
            replies: [[0; 5]; 4],
            received: 0,
            heartbeat: Instant::now(),
            progress: Instant::now(),
        }
    }

    fn status(&self, paused: bool) -> Room {
        let mut room = Room {
            port: self.port,
            player: Player::One,
            members: 1,
            ready: self.hub.connected(),
            paused: u8::from(paused),
            playing: self.hub.packet(Player::One).phase() != Phase::Ping,
        };
        for peer in &self.peers {
            if let Some(player) = peer.player {
                room.members |= 1 << player as u8;
                if peer.paused {
                    room.paused |= 1 << player as u8;
                }
            }
        }
        room.ready &= room.members;
        room
    }

    fn remove(&mut self, index: usize) {
        let peer = self.peers.swap_remove(index);
        if let Some(player) = peer.player {
            self.received &= !(1 << player as u8);
            self.replies[player as usize] = [0; 5];
        }
    }

    fn admit(&mut self, index: usize, paused: bool) {
        let room = self.status(false);
        let peer = &mut self.peers[index];
        let vacant = [Player::Two, Player::Three, Player::Four]
            .into_iter()
            .find(|p| room.members & (1 << *p as u8) == 0);
        let refusal = if room.playing {
            Message::InGame
        } else if let Some(player) = vacant {
            peer.player = Some(player);
            peer.paused = paused;
            self.progress = Instant::now();
            return;
        } else {
            Message::Full
        };
        let _ = peer.socket.send(refusal);
        self.remove(index);
    }

    fn handle(&mut self, socket: u64, message: Option<Message>) {
        let Some(index) = self.peers.iter().position(|p| p.socket.id == socket) else {
            return;
        };
        let peer = &mut self.peers[index];
        peer.socket.heard = Instant::now();
        match (peer.player, message) {
            (None, Some(Message::Hello(paused))) => self.admit(index, paused),
            (Some(_), Some(Message::Pause(paused))) => peer.paused = paused,
            (Some(player), Some(Message::Reply(id, bytes)))
                if peer.sent == Some(id)
                    && id == self.round
                    && self.received & (1 << player as u8) == 0 =>
            {
                self.replies[player as usize] = bytes;
                self.received |= 1 << player as u8;
            }
            _ => self.remove(index),
        }
    }

    fn expire(&mut self, paused: bool) {
        let suspended = self.status(paused).paused != 0;
        if suspended {
            self.progress = Instant::now();
        }
        for i in (0..self.peers.len()).rev() {
            let peer = &self.peers[i];
            let lost = if let Some(player) = peer.player {
                let silent = self.received & 1 != 0 && self.received & (1 << player as u8) == 0;
                peer.socket.heard.elapsed() >= LOST || (silent && self.progress.elapsed() >= LOST)
            } else {
                peer.socket.heard.elapsed() >= HANDSHAKE
            };
            if lost {
                self.remove(i);
            }
        }
    }

    fn update(&mut self, line: &Line, paused: bool, reply: Option<(u32, Reply)>) {
        if let Some((id, response)) = reply {
            debug_assert_eq!(id, self.round);
            self.replies[0] = response;
            self.received |= 1;
        }
        self.expire(paused);
        let mut status = self.status(paused);
        // Unplugging leaves an empty physical slot. Removing the final
        // outstanding peer must also let the current round complete.
        if self.received == status.members {
            self.hub.advance(self.replies);
            self.round = self.round.wrapping_add(1);
            self.replies = [[0; 5]; 4];
            self.received = 0;
            self.progress = Instant::now();
            status = self.status(paused);
            line.packet(self.round, self.hub.packet(Player::One));
        }
        line.status(Status::Room(status));

        let heartbeat = self.heartbeat.elapsed() >= HEARTBEAT;
        if heartbeat {
            self.heartbeat = Instant::now();
        }
        for i in (0..self.peers.len()).rev() {
            let peer = &mut self.peers[i];
            let Some(player) = peer.player else { continue };
            let room = Room { player, ..status };
            if peer
                .publish(room, self.round, self.hub.packet(player), heartbeat)
                .is_err()
            {
                self.remove(i);
                line.wake();
            }
        }
    }
}

pub(super) fn run(line: &Line, rx: Receiver<Event>, address: SocketAddr) -> Result<(), String> {
    let listener = TcpListener::bind(address)
        .map_err(|e| format!("Could not host a room on port {}. {e}", address.port()))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let mut host = Host::new(port);
    let mut serial = 0;
    line.packet(0, host.hub.packet(Player::One));
    loop {
        let (paused, reply) = {
            let mut local = line.state.lock().unwrap();
            if local.stopped {
                return Ok(());
            }
            (local.paused, local.reply.take())
        };
        host.update(line, paused, reply);
        // Three participants and up to four pending handshakes. Never
        // wait on the first peer before accepting the next connection.
        while host.peers.len() < 7 {
            let stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("Could not accept a player. {e}")),
            };
            serial += 1;
            if let Ok(socket) = Socket::open(stream, serial, port, &line.events) {
                host.peers.push(Peer {
                    socket,
                    player: None,
                    paused: false,
                    last: None,
                    sent: None,
                });
            }
        }
        if let Ok(Event::Remote(id, message)) = rx.recv_timeout(POLL) {
            host.handle(id, message);
        }
    }
}
