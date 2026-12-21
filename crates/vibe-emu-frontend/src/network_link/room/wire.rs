//! Fixed-size envelopes for a DMG-07 room. These messages belong to
//! vibeEmu. The BGB endpoint never interprets or sends them.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::SyncSender,
};

const SIZE: usize = 32;
const MAGIC: &[u8; 4] = b"V4P\x01";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Message {
    Hello(bool),
    Full,
    InGame,
    Status(Room),
    Pause(bool),
    Packet(u32, Packet),
    Reply(u32, Reply),
}

impl Message {
    fn encode(self) -> [u8; SIZE] {
        let mut bytes = [0; SIZE];
        bytes[..4].copy_from_slice(MAGIC);
        match self {
            Self::Hello(paused) | Self::Pause(paused) => {
                bytes[4] = if matches!(self, Self::Hello(_)) { 1 } else { 5 };
                bytes[5] = u8::from(paused);
            }
            Self::Full => bytes[4] = 2,
            Self::InGame => bytes[4] = 3,
            Self::Status(room) => {
                bytes[4..10].copy_from_slice(&[
                    4,
                    room.player as u8,
                    room.members,
                    room.ready,
                    room.paused,
                    u8::from(room.playing),
                ]);
            }
            Self::Packet(id, packet) => {
                bytes[4] = 6;
                bytes[5] = match packet.phase() {
                    Phase::Ping => 0,
                    Phase::Start => 1,
                    Phase::Data => 2,
                    Phase::Restart => 3,
                };
                bytes[6] = packet.rate();
                bytes[7] = packet.bytes().len() as u8;
                bytes[8..12].copy_from_slice(&id.to_le_bytes());
                bytes[12..12 + packet.bytes().len()].copy_from_slice(packet.bytes());
            }
            Self::Reply(id, reply) => {
                bytes[4] = 7;
                bytes[8..12].copy_from_slice(&id.to_le_bytes());
                bytes[12..17].copy_from_slice(&reply);
            }
        }
        bytes
    }

    fn decode(bytes: [u8; SIZE], port: u16) -> Option<Self> {
        let id = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
        let msg = match bytes[4] {
            1 => Self::Hello(bytes[5] == 1),
            2 => Self::Full,
            3 => Self::InGame,
            4 => {
                let room = Room {
                    player: Player::from_index(bytes[5].into())?,
                    members: bytes[6],
                    ready: bytes[7],
                    paused: bytes[8],
                    playing: bytes[9] == 1,
                    port,
                };
                if room.player == Player::One
                    || room.members & 0xf1 != 1
                    || room.members & (1 << room.player as u8) == 0
                    || (room.paused | room.ready) & !room.members != 0
                {
                    return None;
                }
                Self::Status(room)
            }
            5 => Self::Pause(bytes[5] == 1),
            6 => {
                let phase = match bytes[5] {
                    0 => Phase::Ping,
                    1 => Phase::Start,
                    2 => Phase::Data,
                    3 => Phase::Restart,
                    _ => return None,
                };
                let data = bytes.get(12..12 + usize::from(bytes[7]))?;
                Self::Packet(id, Packet::from_bytes(phase, bytes[6], data)?)
            }
            7 => Self::Reply(id, bytes[12..17].try_into().ok()?),
            _ => return None,
        };
        // Require the signature, version, booleans and reserved bytes
        // to match the one canonical encoding for this message.
        (msg.encode() == bytes).then_some(msg)
    }
}

pub(super) struct Socket {
    pub id: u64,
    socket: TcpStream,
    open: Arc<AtomicBool>,
    pub heard: Instant,
}

impl Socket {
    pub fn open(
        stream: TcpStream,
        id: u64,
        port: u16,
        events: &SyncSender<Event>,
    ) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(Duration::from_millis(250)))?;
        stream.set_read_timeout(Some(Duration::from_millis(500)))?;
        let mut reader = stream.try_clone()?;
        let open = Arc::new(AtomicBool::new(true));
        let active = Arc::clone(&open);
        let tx = events.clone();
        // Blocking reads wake on bytes or shutdown. A timer-based poll
        // can take a whole frame on Windows. A bounded inbox limits read-ahead.
        thread::Builder::new()
            .name("DMG-07 receive".into())
            .spawn(move || {
                while active.load(Ordering::Relaxed) {
                    let msg = worker::read_frame(&mut reader, || active.load(Ordering::Relaxed))
                        .ok()
                        .and_then(|buf| Message::decode(buf, port));
                    if tx.send(Event::Remote(id, msg)).is_err() || msg.is_none() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            id,
            socket: stream,
            open,
            heard: Instant::now(),
        })
    }

    pub fn send(&mut self, msg: Message) -> io::Result<()> {
        self.socket.write_all(&msg.encode())
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Relaxed);
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelopes_preserve_ids_and_reject_unknown_fields() {
        let room = Room {
            port: 5001,
            player: Player::Three,
            members: 5,
            paused: 4,
            ready: 1,
            playing: false,
        };
        for msg in [
            Message::Hello(false),
            Message::Pause(true),
            Message::Full,
            Message::InGame,
            Message::Status(room),
            Message::Packet(u32::MAX, Adapter::default().packet(room.player)),
            Message::Packet(1, Packet::from_bytes(Phase::Start, 0, &[0xcc; 4]).unwrap()),
            Message::Packet(
                23,
                Packet::from_bytes(Phase::Data, 0xf0, &[0xff; 16]).unwrap(),
            ),
            Message::Packet(
                27,
                Packet::from_bytes(Phase::Restart, 0x10, &[0xff; 8]).unwrap(),
            ),
            Message::Reply(0, [0x81, 0, 0x77, 0x88, 0xff]),
        ] {
            let buf = msg.encode();
            assert_eq!(Message::decode(buf, room.port), Some(msg));
            for offset in [0, 3, SIZE - 1] {
                let mut changed = buf;
                changed[offset] ^= 1;
                assert!(Message::decode(changed, room.port).is_none());
            }
        }

        for (index, value) in [
            (5, 0),
            (5, 4),
            (6, 1),
            (6, 4),
            (6, 0x85),
            (7, 8),
            (8, 2),
            (9, 2),
        ] {
            let mut buf = Message::Status(room).encode();
            buf[index] = value;
            assert!(Message::decode(buf, room.port).is_none());
        }
        for n in 0..=255 {
            let mut buf = Message::Packet(0, Adapter::default().packet(Player::Three)).encode();
            buf[7] = n;
            assert_eq!(Message::decode(buf, room.port).is_some(), n == 4);
        }
    }

    #[test]
    fn fragmented_handshake_and_wrong_round_only_disconnect_the_sender() {
        let mut cable = Cable::default();
        let mut clock = None;
        let mut gb = Box::new(GameBoy::default());
        cable.start_room(Request::Listen("127.0.0.1:0".parse().unwrap()), false);
        let mut wait = |members| {
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                cable.poll(&mut gb, &mut clock);
                if let Status::Room(r) = cable.status()
                    && r.members == members
                {
                    break r.port;
                }
                assert!(
                    cable.status().in_use() && Instant::now() < until,
                    "{:?}",
                    cable.status()
                );
                thread::sleep(Duration::from_millis(2));
            }
        };
        let port = wait(1);
        let mut peer = TcpStream::connect(("127.0.0.1", port)).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        let message = Message::Hello(false).encode();
        peer.write_all(&message[..3]).unwrap();
        // A frame may span more than one read timeout.
        thread::sleep(Duration::from_millis(550));
        peer.write_all(&message[3..]).unwrap();
        wait(3);
        let mut frame = [0; SIZE];
        peer.read_exact(&mut frame).unwrap();
        assert!(matches!(
            Message::decode(frame, port),
            Some(Message::Status(_))
        ));
        peer.read_exact(&mut frame).unwrap();
        let Some(Message::Packet(id, _)) = Message::decode(frame, port) else {
            panic!("Expected first packet")
        };
        peer.write_all(&Message::Reply(id.wrapping_add(1), [0; 5]).encode())
            .unwrap();
        assert_eq!(wait(1), port);
        assert!(clock.is_some());
    }
}
