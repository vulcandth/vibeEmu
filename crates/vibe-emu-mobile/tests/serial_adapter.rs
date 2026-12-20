#![cfg(feature = "bundled")]

use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, Model},
    serial::NullLinkPort,
};
use vibe_emu_mobile::{MobileAdapter, MobileAdapterDevice, MobileLinkPort, MobileSettings};

const TIMEOUT: Duration = Duration::from_secs(3);

struct Console {
    gb: GameBoy,
    adapter: Arc<Mutex<MobileAdapter>>,
}

impl Console {
    fn new(path: &Path, settings: &MobileSettings) -> Self {
        let adapter =
            MobileAdapter::connect_std(path.to_owned(), &settings.config().unwrap()).unwrap();
        Self::attach(adapter)
    }

    fn attach(adapter: MobileAdapter) -> Self {
        let adapter = Arc::new(Mutex::new(adapter));
        let mut gb = GameBoy::new(Model::Cgb(CgbRevision::RevE));
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        rom[0x100] = 0x76; // HALT until an enabled interrupt arrives.
        gb.load_cart(Cartridge::from_bytes(rom));

        gb.edit().write(0xffff, 0).unwrap();
        gb.step();
        gb.edit().write(0xff40, 0).unwrap();
        gb.replace_link(Box::new(MobileLinkPort::new(adapter.clone())));
        Self { gb, adapter }
    }

    fn advance(&mut self, dots: u16) {
        let end = self.gb.elapsed_dots() + u64::from(dots);
        while self.gb.elapsed_dots() < end {
            self.gb.run_for_dots(end - self.gb.elapsed_dots());
        }
    }

    // The adapter progresses in emulated time, but even a loopback TCP
    // handshake is scheduled by the host. Keep both sides moving until
    // the expected event, rather than assuming a fixed number of frames.
    fn wait_for<T>(&mut self, event: &str, mut probe: impl FnMut(&Self) -> Option<T>) -> T {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(result) = probe(self) {
                return result;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {event}");
            self.advance(4196);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn accept(&mut self, listener: &TcpListener) -> TcpStream {
        listener.set_nonblocking(true).unwrap();
        let (peer, _) = self.wait_for("TCP connection", |_| ready(listener.accept()));
        peer.set_nonblocking(false).unwrap();
        peer.set_read_timeout(Some(TIMEOUT)).unwrap();
        peer.set_write_timeout(Some(TIMEOUT)).unwrap();
        peer
    }

    fn relay_read<const N: usize>(&mut self, peer: &mut TcpStream) -> [u8; N] {
        let mut bytes = [0; N];
        let mut filled = 0;
        peer.set_nonblocking(true).unwrap();
        self.wait_for("relay request", |_| {
            let n = ready(peer.read(&mut bytes[filled..]))?;
            assert_ne!(n, 0, "relay disconnected after {filled} of {N} bytes");
            filled += n;
            (filled == N).then_some(())
        });
        peer.set_nonblocking(false).unwrap();
        bytes
    }

    fn byte(&mut self, value: u8) -> u8 {
        self.gb.edit().write(0xff01, value).unwrap();
        self.gb.edit().write(0xff02, 0x83).unwrap();
        for _ in 0..128 {
            self.advance(128);
            if self.gb.inspect().peek(0xff02) & 0x80 == 0 {
                return self.gb.inspect().peek(0xff01);
            }
        }
        panic!("serial clock did not finish transfer");
    }

    fn command(&mut self, cmd: u8, data: &[u8]) -> Vec<u8> {
        let mut request = vec![cmd, 0, 0, data.len() as u8];
        request.extend_from_slice(data);
        let checksum = request.iter().map(|&b| u16::from(b)).sum::<u16>();
        for b in [0x99, 0x66]
            .into_iter()
            .chain(request)
            .chain(checksum.to_be_bytes())
        {
            assert_eq!(self.byte(b), 0xd2);
        }
        assert!((0x88..=0x8b).contains(&self.byte(0x80)));
        assert_eq!(self.byte(0), cmd ^ 0x80);
        for _ in 0..512 {
            if self.byte(0x4b) == 0x99 {
                assert_eq!(self.byte(0x4b), 0x66);
                let header = std::array::from_fn::<_, 4, _>(|_| self.byte(0x4b));
                let response: Vec<_> = (0..header[3]).map(|_| self.byte(0x4b)).collect();
                let checksum = u16::from_be_bytes([self.byte(0x4b), self.byte(0x4b)]);
                assert_eq!(
                    header
                        .iter()
                        .chain(&response)
                        .map(|&b| u16::from(b))
                        .sum::<u16>(),
                    checksum
                );
                self.byte(0x80);
                self.byte(header[0] ^ 0x80);
                assert_eq!(header[0], cmd ^ 0x80, "command {cmd:x}, reply {response:?}");
                return response;
            }
            self.advance(4196);
            std::thread::yield_now();
        }
        panic!("command {cmd:x} timed out");
    }

    fn begin(&mut self) {
        assert_eq!(self.command(0x10, b"NINTENDO"), b"NINTENDO");
    }

    fn login(&mut self) {
        self.begin();
        self.command(0x12, b"\x000755311973");
        let reply = self.command(0x21, &[1, b'u', 1, b'p', 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&reply[..4], &[127, 0, 0, 1]);
    }
}

fn local_endpoint(port: u16) -> [u8; 6] {
    let [hi, lo] = port.to_be_bytes();
    [127, 0, 0, 1, hi, lo]
}

fn ready<T>(result: io::Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            None
        }
        Err(e) => panic!("loopback I/O failed: {e}"),
    }
}

#[test]
fn local_tcp_udp_and_dns_over_serial() {
    let dir = tempfile::tempdir().unwrap();
    let dns = UdpSocket::bind("127.0.0.1:0").unwrap();
    dns.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut console = Console::new(
        &dir.path().join("mobile.cfg"),
        &MobileSettings {
            mobile_dns1: dns.local_addr().unwrap().to_string(),
            ..Default::default()
        },
    );
    console.login();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let conn = console.command(0x23, &local_endpoint(listener.local_addr().unwrap().port()))[0];
    let mut peer = console.accept(&listener);
    assert_eq!(console.command(0x15, &[conn, 42]), [conn]);
    let mut received = [0];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(received, [42]);
    peer.write_all(b"A").unwrap();
    assert_eq!(console.command(0x15, &[conn]), [conn, b'A']);
    console.command(0x24, &[conn]);

    // DNS is the UDP data path implemented by libmobile 0.2.2.
    let server = std::thread::spawn(move || {
        let mut buf = [0; 512];
        let (n, addr) = dns.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[12..n], b"\x07fixture\x04test\0\0\x01\0\x01");
        let mut answer = buf[..n].to_vec();
        answer[2..4].copy_from_slice(&[0x81, 0x80]);
        answer[7] = 1;
        answer.extend([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 127, 0, 0, 7]);
        dns.send_to(&answer, addr).unwrap();
    });
    assert_eq!(console.command(0x28, b"fixture.test"), [127, 0, 0, 7]);
    server.join().unwrap();
    console.command(0x11, &[]);
}

#[test]
fn p2p_session_cleanup_and_config_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mobile.cfg");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut console = Console::new(
        &path,
        &MobileSettings {
            mobile_device: MobileAdapterDevice::Red,
            mobile_unmetered: true,
            mobile_p2p_port: listener.local_addr().unwrap().port(),
            ..Default::default()
        },
    );
    console.begin();
    console.command(0x11, &[]);
    assert!(console.gb.save_state().is_err());
    console.gb.replace_link(Box::<NullLinkPort>::default());
    assert!(console.gb.save_state().is_ok());
    drop(console);
    let mut adapter = MobileAdapter::new_std(path).unwrap();
    adapter.start().unwrap();
    let stored = adapter.settings().unwrap();
    assert_eq!(stored.mobile_device, MobileAdapterDevice::Red);
    assert!(stored.mobile_unmetered);
    assert_eq!(
        stored.mobile_p2p_port,
        listener.local_addr().unwrap().port()
    );
    let mut console = Console::attach(adapter);
    console.begin();
    let status = console.command(0x17, &[]);
    assert_eq!(status, [0, 0x48, 0xf0]);
    console.command(0x12, b"\x01127.000.000.001");
    let mut peer = console.accept(&listener);
    console.command(0x15, &[0xff, 0x42]);
    let mut data = [0];
    peer.read_exact(&mut data).unwrap();
    assert_eq!(data, [0x42]);
    console.command(0x11, &[]);
    assert_eq!(peer.read(&mut data).unwrap(), 0);
}

#[test]
fn emulated_time_drives_relay_number_assignment() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut console = Console::new(
        &dir.path().join("relay.cfg"),
        &MobileSettings {
            mobile_relay: listener.local_addr().unwrap().to_string(),
            ..Default::default()
        },
    );
    let mut peer = console.accept(&listener);
    assert_eq!(&console.relay_read::<8>(&mut peer), b"\0MOBILE\0");
    peer.write_all(b"\0MOBILE\0").unwrap();
    assert_eq!(console.relay_read::<2>(&mut peer), [0, 2]);
    peer.write_all(b"\0\x02\x071234567").unwrap();
    let number = console.wait_for("relay number", |c| {
        c.adapter.lock().unwrap().phone_number().map(str::to_owned)
    });
    assert_eq!(number, "1234567");
}

#[test]
fn idle_emulated_time_expires_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut console = Console::new(&dir.path().join("timer.cfg"), &MobileSettings::default());
    console.begin();
    let start = console.gb.elapsed_dots();
    while console.gb.elapsed_dots() - start < 4 * u64::from(console.gb.model().clock_hz()) {
        console.advance(u16::MAX);
    }
    console.begin();
    console.command(0x11, &[]);
}
