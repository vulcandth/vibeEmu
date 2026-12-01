//! Minimal SDK transport for the shared BGB worker. SOC must outlive the worker.
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn vibe_link_worker_priority() -> i32;
    fn vibe_link_open() -> i32;
    fn vibe_link_connect(fd: i32, address: u32, port: u16) -> i32;
    fn vibe_link_listen(fd: i32, address: u32, port: u16) -> i32;
    fn vibe_link_accept(fd: i32, address: *mut u32, port: *mut u16) -> i32;
    fn vibe_link_read(fd: i32, buf: *mut u8, size: u32) -> i32;
    fn vibe_link_write(fd: i32, buf: *const u8, size: u32) -> i32;
    fn vibe_link_nodelay(fd: i32, enabled: i32) -> i32;
    fn vibe_link_close(fd: i32);
}

pub fn prepare_worker() -> io::Result<()> {
    let result = unsafe { vibe_link_worker_priority() };
    if result < 0 {
        Err(io::Error::other(format!(
            "3DS link worker priority: {result:#x}"
        )))
    } else {
        Ok(())
    }
}
fn checked(n: i32) -> io::Result<i32> {
    match n {
        0.. => Ok(n),
        -1 => Err(io::ErrorKind::WouldBlock.into()),
        -2 => Err(io::ErrorKind::Interrupted.into()),
        _ => Err(io::Error::other("3DS link socket failed")),
    }
}
fn ipv4(addr: &SocketAddr) -> io::Result<u32> {
    match addr {
        SocketAddr::V4(v4) => Ok(u32::from_ne_bytes(v4.ip().octets())),
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "3DS requires IPv4",
        )),
    }
}
struct Socket(i32);
impl Drop for Socket {
    fn drop(&mut self) {
        unsafe { vibe_link_close(self.0) };
    }
}
pub struct TcpStream {
    socket: Arc<Socket>,
    nonblocking: Arc<AtomicBool>,
    timeout: Option<Duration>,
}
impl TcpStream {
    fn new(fd: i32) -> Self {
        Self {
            socket: Arc::new(Socket(fd)),
            nonblocking: Arc::new(AtomicBool::new(false)),
            timeout: None,
        }
    }
    pub fn connect_timeout(addr: &SocketAddr, timeout: Duration) -> io::Result<Self> {
        let address = ipv4(addr)?;
        let stream = Self::new(checked(unsafe { vibe_link_open() })?);
        let start = Instant::now();
        loop {
            match checked(unsafe { vibe_link_connect(stream.socket.0, address, addr.port()) }) {
                Ok(_) => return Ok(stream),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            if start.elapsed() >= timeout {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            socket: self.socket.clone(),
            nonblocking: self.nonblocking.clone(),
            timeout: self.timeout,
        })
    }
    pub fn set_nonblocking(&self, enabled: bool) -> io::Result<()> {
        self.nonblocking.store(enabled, Ordering::Relaxed);
        Ok(())
    }
    pub fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.timeout = timeout;
        Ok(())
    }
    pub fn set_nodelay(&self, enabled: bool) -> io::Result<()> {
        checked(unsafe { vibe_link_nodelay(self.socket.0, i32::from(enabled)) }).map(|_| ())
    }
    fn operation(&self, mut op: impl FnMut() -> i32) -> io::Result<usize> {
        let start = Instant::now();
        loop {
            match checked(op()) {
                Ok(n) => return Ok(n as usize),
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        && !self.nonblocking.load(Ordering::Relaxed) => {}
                Err(e) => return Err(e),
            }
            if start.elapsed() >= self.timeout.unwrap_or(Duration::from_secs(5)) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Read for TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.operation(|| unsafe {
            vibe_link_read(self.socket.0, buf.as_mut_ptr(), buf.len() as u32)
        })
    }
}
impl Write for TcpStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.operation(|| unsafe { vibe_link_write(self.socket.0, buf.as_ptr(), buf.len() as u32) })
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub struct TcpListener(Socket);
impl TcpListener {
    pub fn bind(addr: String) -> io::Result<Self> {
        let addr: SocketAddr = addr.parse().map_err(|_| io::ErrorKind::InvalidInput)?;
        let listener = Self(Socket(checked(unsafe { vibe_link_open() })?));
        checked(unsafe { vibe_link_listen(listener.0.0, ipv4(&addr)?, addr.port()) })?;
        Ok(listener)
    }
    pub fn set_nonblocking(&self, _enabled: bool) -> io::Result<()> {
        Ok(())
    }
    pub fn accept(&self) -> io::Result<(TcpStream, SocketAddr)> {
        let (mut address, mut port) = (0, 0);
        let fd = checked(unsafe { vibe_link_accept(self.0.0, &mut address, &mut port) })?;
        Ok((
            TcpStream::new(fd),
            SocketAddr::from((Ipv4Addr::from(address.to_ne_bytes()), port)),
        ))
    }
}
