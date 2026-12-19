#![forbid(unsafe_code)]

use std::{
    fs,
    io::{self, Read},
    net::{SocketAddr, UdpSocket},
    path::PathBuf,
};

use std::mem::MaybeUninit;

use socket2::{Domain, Protocol, Socket, Type};

use crate::{MOBILE_CONFIG_SIZE, MOBILE_MAX_CONNECTIONS, MobileAddr, MobileHost, MobileSockType};

#[derive(Debug)]
enum ConnState {
    Empty,
    Tcp(Socket, TcpState),
    Udp(UdpSocket),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum TcpState {
    Unconnected,
    Connecting,
    Connected,
    Listening,
}

/// File-backed adapter configuration and nonblocking TCP and UDP sockets
/// shared by the desktop, headless and Android frontends.
#[derive(Debug)]
pub struct StdMobileHost {
    config_path: PathBuf,
    config: [u8; MOBILE_CONFIG_SIZE],
    conns: [ConnState; MOBILE_MAX_CONNECTIONS],
}

impl StdMobileHost {
    /// Read up to 512 bytes of configuration from `config_path`. Unreadable
    /// files and any missing bytes in a short file default to zero.
    pub fn new(config_path: PathBuf) -> Self {
        let mut config = [0u8; MOBILE_CONFIG_SIZE];
        if let Ok(bytes) = fs::read(&config_path) {
            let len = bytes.len().min(config.len());
            config[..len].copy_from_slice(&bytes[..len]);
        }

        Self {
            config_path,
            config,
            conns: [ConnState::Empty, ConnState::Empty],
        }
    }

    fn save_config(&self) -> io::Result<()> {
        if let Some(parent) = self
            .config_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.config_path, self.config)
    }

    fn idx(conn: u32) -> Option<usize> {
        let idx = conn as usize;
        if idx < MOBILE_MAX_CONNECTIONS {
            Some(idx)
        } else {
            None
        }
    }

    fn socket_addr_from_mobile(addr: &MobileAddr) -> io::Result<SocketAddr> {
        addr.to_socket_addr()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing addr"))
    }

    fn domain_for(addr: &MobileAddr) -> io::Result<Domain> {
        match addr {
            MobileAddr::V4 { .. } => Ok(Domain::IPV4),
            MobileAddr::V6 { .. } => Ok(Domain::IPV6),
            MobileAddr::None => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "addr type none",
            )),
        }
    }

    fn bind_any(socket: &Socket, addr: &MobileAddr, bind_port: u16) -> io::Result<()> {
        let sock_addr = match addr {
            MobileAddr::V4 { .. } => SocketAddr::from(([0, 0, 0, 0], bind_port)),
            MobileAddr::V6 { .. } => SocketAddr::from(([0u16; 8], bind_port)),
            MobileAddr::None => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "addr type none",
                ));
            }
        };

        socket.set_reuse_address(true).ok();
        socket.bind(&sock_addr.into())
    }

    fn would_block(err: &io::Error) -> bool {
        if err.kind() == io::ErrorKind::WouldBlock {
            return true;
        }

        matches!(
            err.raw_os_error(),
            Some(code) if code == libc::EINPROGRESS || code == libc::EWOULDBLOCK
        )
    }

    fn connect_in_progress(err: &io::Error) -> bool {
        Self::would_block(err) || matches!(err.raw_os_error(), Some(code) if code == libc::EALREADY)
    }

    fn already_connected(err: &io::Error) -> bool {
        matches!(err.raw_os_error(), Some(code) if code == libc::EISCONN)
    }
}

impl MobileHost for StdMobileHost {
    fn config_read(&mut self, dest: &mut [u8], offset: usize) -> bool {
        if offset + dest.len() > self.config.len() {
            return false;
        }
        dest.copy_from_slice(&self.config[offset..offset + dest.len()]);
        true
    }

    fn config_write(&mut self, src: &[u8], offset: usize) -> bool {
        if offset + src.len() > self.config.len() {
            return false;
        }
        self.config[offset..offset + src.len()].copy_from_slice(src);
        self.save_config().is_ok()
    }

    fn sock_open(
        &mut self,
        conn: u32,
        socktype: MobileSockType,
        addr: &MobileAddr,
        bind_port: u16,
    ) -> bool {
        let Some(idx) = Self::idx(conn) else {
            return false;
        };

        let domain = match Self::domain_for(addr) {
            Ok(d) => d,
            Err(_) => return false,
        };

        let state = match socktype {
            MobileSockType::Tcp => {
                let socket = match Socket::new(domain, Type::STREAM, Some(Protocol::TCP)) {
                    Ok(s) => s,
                    Err(_) => return false,
                };
                if socket.set_nonblocking(true).is_err() {
                    return false;
                }
                if Self::bind_any(&socket, addr, bind_port).is_err() {
                    return false;
                }
                ConnState::Tcp(socket, TcpState::Unconnected)
            }
            MobileSockType::Udp => {
                let socket = match Socket::new(domain, Type::DGRAM, Some(Protocol::UDP)) {
                    Ok(s) => s,
                    Err(_) => return false,
                };
                if socket.set_nonblocking(true).is_err() {
                    return false;
                }
                if Self::bind_any(&socket, addr, bind_port).is_err() {
                    return false;
                }
                ConnState::Udp(socket.into())
            }
        };

        self.conns[idx] = state;
        true
    }

    fn sock_close(&mut self, conn: u32) {
        if let Some(idx) = Self::idx(conn) {
            self.conns[idx] = ConnState::Empty;
        }
    }

    fn sock_connect(&mut self, conn: u32, addr: &MobileAddr) -> i32 {
        let Some(idx) = Self::idx(conn) else {
            return -1;
        };

        let target = match Self::socket_addr_from_mobile(addr) {
            Ok(a) => a,
            Err(_) => return -1,
        };

        match &mut self.conns[idx] {
            ConnState::Tcp(socket, state) => {
                if *state == TcpState::Connected {
                    return 1;
                }

                if *state == TcpState::Connecting {
                    // Winsock and BSD sockets differ on repeated connect(). Check
                    // the pending error and peer address to observe completion.
                    return match socket.take_error() {
                        Ok(None) => match socket.peer_addr() {
                            Ok(_) => {
                                *state = TcpState::Connected;
                                1
                            }
                            Err(e)
                                if e.kind() == io::ErrorKind::NotConnected
                                    || Self::would_block(&e) =>
                            {
                                0
                            }
                            Err(_) => -1,
                        },
                        _ => -1,
                    };
                }

                match socket.connect(&target.into()) {
                    Ok(()) => {
                        *state = TcpState::Connected;
                        1
                    }
                    Err(e) if Self::already_connected(&e) => {
                        *state = TcpState::Connected;
                        1
                    }
                    Err(e) if Self::connect_in_progress(&e) => {
                        *state = TcpState::Connecting;
                        0
                    }
                    Err(_) => -1,
                }
            }
            ConnState::Udp(socket) => match socket.connect(target) {
                Ok(()) => 1,
                Err(_) => -1,
            },
            ConnState::Empty => -1,
        }
    }

    fn sock_listen(&mut self, conn: u32) -> bool {
        let Some(idx) = Self::idx(conn) else {
            return false;
        };

        match &mut self.conns[idx] {
            ConnState::Tcp(socket, state) if socket.listen(1).is_ok() => {
                *state = TcpState::Listening;
                true
            }
            _ => false,
        }
    }

    fn sock_accept(&mut self, conn: u32) -> bool {
        let Some(idx) = Self::idx(conn) else {
            return false;
        };

        let ConnState::Tcp(socket, state) = &mut self.conns[idx] else {
            return false;
        };
        if *state != TcpState::Listening {
            return false;
        }

        match socket.accept() {
            Ok((accepted, _addr)) => {
                let _ = accepted.set_nonblocking(true);
                self.conns[idx] = ConnState::Tcp(accepted, TcpState::Connected);
                true
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => false,
            Err(_) => false,
        }
    }

    fn sock_send(&mut self, conn: u32, data: &[u8], addr: Option<&MobileAddr>) -> i32 {
        let Some(idx) = Self::idx(conn) else {
            return -1;
        };

        match &self.conns[idx] {
            ConnState::Tcp(socket, _state) => match socket.send(data) {
                Ok(n) => n as i32,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                Err(_) => -1,
            },
            ConnState::Udp(socket) => {
                if let Some(addr) = addr {
                    let target = match Self::socket_addr_from_mobile(addr) {
                        Ok(a) => a,
                        Err(_) => return -1,
                    };
                    match socket.send_to(data, target) {
                        Ok(n) => n as i32,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                        Err(_) => -1,
                    }
                } else {
                    match socket.send(data) {
                        Ok(n) => n as i32,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                        Err(_) => -1,
                    }
                }
            }
            ConnState::Empty => -1,
        }
    }

    fn sock_recv(
        &mut self,
        conn: u32,
        data: Option<&mut [u8]>,
        addr_out: Option<&mut MobileAddr>,
    ) -> i32 {
        let Some(idx) = Self::idx(conn) else {
            return -1;
        };

        match &mut self.conns[idx] {
            ConnState::Tcp(socket, _state) => match data {
                None => {
                    let mut one = [MaybeUninit::<u8>::uninit(); 1];
                    match socket.peek(&mut one) {
                        Ok(0) => -2,
                        Ok(_) => 0,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                        Err(_) => -1,
                    }
                }
                Some(buf) => match socket.read(buf) {
                    Ok(0) => -2,
                    Ok(n) => n as i32,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                    Err(_) => -1,
                },
            },
            ConnState::Udp(socket) => {
                let Some(buf) = data else {
                    return 0;
                };

                if let Some(addr_out) = addr_out {
                    match socket.recv_from(buf) {
                        Ok((n, addr)) => {
                            *addr_out = match addr {
                                SocketAddr::V4(v4) => MobileAddr::V4 {
                                    host: v4.ip().octets(),
                                    port: v4.port(),
                                },
                                SocketAddr::V6(v6) => MobileAddr::V6 {
                                    host: v6.ip().octets(),
                                    port: v6.port(),
                                },
                            };
                            n as i32
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                        Err(_) => -1,
                    }
                } else {
                    match socket.recv(buf) {
                        Ok(n) => n as i32,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => 0,
                        Err(_) => -1,
                    }
                }
            }
            ConnState::Empty => -1,
        }
    }
}

#[cfg(windows)]
mod libc {
    pub const EINPROGRESS: i32 = 10036;
    pub const EWOULDBLOCK: i32 = 10035;
    pub const EALREADY: i32 = 10037;
    pub const EISCONN: i32 = 10056;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        net::{Shutdown, TcpStream},
        time::{Duration, Instant},
    };

    fn eventually(mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < deadline, "loopback operation timed out");
            std::thread::yield_now();
        }
    }

    #[test]
    fn tcp_poll_partial_reads_and_eof() {
        let mut host = StdMobileHost::new(PathBuf::new());
        let addr = MobileAddr::V4 {
            host: [127, 0, 0, 1],
            port: 0,
        };
        assert!(host.sock_open(0, MobileSockType::Tcp, &addr, 0));
        assert!(host.sock_listen(0));
        let ConnState::Tcp(listener, _) = &host.conns[0] else {
            unreachable!()
        };
        let port = listener.local_addr().unwrap().as_socket().unwrap().port();
        let mut peer = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).unwrap();
        eventually(|| host.sock_accept(0));
        let mut out = [0x55; 6];
        assert_eq!(host.sock_recv(0, Some(&mut out), None), 0);
        peer.write_all(b"abcd").unwrap();
        peer.shutdown(Shutdown::Write).unwrap();
        assert_eq!(host.sock_recv(0, None, None), 0);
        let mut used = 0;
        eventually(|| {
            let end = (used + 2).min(4);
            let n = host.sock_recv(0, Some(&mut out[used..end]), None);
            assert!(n >= 0);
            used += n as usize;
            used == 4
        });
        assert_eq!(&out, b"abcdUU");
        eventually(|| host.sock_recv(0, None, None) == -2);
        assert_eq!(host.sock_recv(0, Some(&mut out), None), -2);
        host.sock_close(0);
        assert_eq!(host.sock_recv(0, Some(&mut out), None), -1);
    }

    #[test]
    fn udp_recv_preserves_datagrams_sender_and_unused_buffer() {
        let mut host = StdMobileHost::new(PathBuf::new());
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = MobileAddr::V4 {
            host: [127, 0, 0, 1],
            port: peer.local_addr().unwrap().port(),
        };
        assert!(host.sock_open(0, MobileSockType::Udp, &addr, 0));
        assert_eq!(host.sock_connect(0, &addr), 1);
        let ConnState::Udp(socket) = &host.conns[0] else {
            unreachable!()
        };
        let local = socket.local_addr().unwrap();
        let mut out = [0x55; 4];
        let mut sender = MobileAddr::None;
        assert_eq!(host.sock_recv(0, Some(&mut out), Some(&mut sender)), 0);
        assert!(sender.to_socket_addr().is_none());
        peer.send_to(b"ab", local).unwrap();
        assert_eq!(host.sock_recv(0, None, Some(&mut sender)), 0);
        eventually(|| host.sock_recv(0, Some(&mut out), Some(&mut sender)) == 2);
        assert_eq!(&out, b"abUU");
        assert_eq!(sender.to_socket_addr(), Some(peer.local_addr().unwrap()));
        peer.send_to(b"", local).unwrap();
        sender = MobileAddr::None;
        eventually(|| {
            assert_eq!(host.sock_recv(0, Some(&mut out), Some(&mut sender)), 0);
            sender.to_socket_addr().is_some()
        });
        peer.send_to(b"c", local).unwrap();
        eventually(|| host.sock_recv(0, Some(&mut out), None) == 1);
        assert_eq!(&out, b"cbUU");
    }
}
