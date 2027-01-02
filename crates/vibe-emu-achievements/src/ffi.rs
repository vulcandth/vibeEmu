//! All runtime pointers stay with one exclusive owner. C calls into Rust
//! synchronously and stores one stable pointer to the boxed Context. Only
//! owned byte buffers and a reply channel cross over to the HTTP worker.

use super::{
    Achievement, Indicator, Leaderboard, LoginToken, Rules, Unlock, badges,
    transport::{Body, ENDPOINT, Reply, Transport},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::{CStr, c_char, c_int, c_void},
    ptr::{self, NonNull},
    sync::mpsc::{Receiver, TryRecvError},
};
use vibe_emu_core::GameBoy;
use vibe_emu_frontend::achievement_memory;
use zeroize::Zeroizing;

pub(super) enum Event {
    SignedIn(String, LoginToken),
    Rejected,
    Loaded(String, u32),
    Unknown,
    Failed(String),
    Earned(Unlock),
    Indicator(Indicator, Option<String>),
    Leaderboard(String),
    Disconnected,
    Reconnected,
    ServerError,
    Completed,
}

// rc_api_server_response_t in rc_api_request.h. Its body must remain
// valid until the matching completion callback returns.
#[repr(C)]
struct Response {
    body: *const u8,
    length: usize,
    status: c_int,
}
type Complete = unsafe extern "C" fn(*const Response, *mut c_void);
type Handle = *mut c_void;

unsafe extern "C" {
    fn vibe_ra_create(ctx: *const c_void, hardcore: c_int) -> Handle;
    fn vibe_ra_login(client: Handle, user: *const c_char, secret: *const c_char, use_token: c_int);
    fn vibe_ra_load(client: Handle, rom: *const u8, size: usize);
    fn vibe_ra_list(client: Handle, rows: *mut c_void) -> c_int;
    fn vibe_ra_leaderboards(client: Handle, rows: *mut c_void);
    fn rc_client_has_rich_presence(client: Handle) -> c_int;
    fn rc_client_get_rich_presence_message(
        client: Handle,
        buffer: *mut c_char,
        size: usize,
    ) -> usize;
    fn rc_client_get_user_agent_clause(client: Handle, buffer: *mut c_char, size: usize) -> usize;
    fn rc_client_do_frame(client: Handle);
    fn rc_client_idle(client: Handle);
    fn rc_client_reset(client: Handle);
    fn rc_client_progress_size(client: Handle) -> usize;
    fn rc_client_serialize_progress_sized(client: Handle, out: *mut u8, size: usize) -> c_int;
    fn rc_client_deserialize_progress_sized(client: Handle, data: *const u8, size: usize) -> c_int;
    fn rc_client_destroy(client: Handle);
    #[cfg(test)]
    fn rc_client_get_hardcore_enabled(client: Handle) -> c_int;
}

struct Pending {
    result: Option<Receiver<Reply>>,
    complete: Complete,
    data: *mut c_void,
}

impl Pending {
    fn finish(self, mut reply: Reply) {
        let length = reply.body.len();
        reply.body.push(0);
        let response = Response {
            body: reply.body.as_ptr(),
            length,
            status: reply.status,
        };
        // SAFETY: rcheevos supplied this pair for exactly one invocation.
        // Consuming self prevents delivering a reply twice.
        unsafe { (self.complete)(&response, self.data) };
    }
}

struct Context {
    started: std::time::Instant,
    advance_ms: Cell<u64>,
    disconnected: Cell<bool>,
    transport: RefCell<Option<Box<dyn Transport>>>,
    memory: Cell<*const GameBoy>,
    requests: RefCell<VecDeque<Pending>>,
    events: RefCell<VecDeque<Event>>,
}

pub(super) struct Client {
    handle: NonNull<c_void>,
    context: Box<Context>,
}

// SAFETY: The C allocation and its boxed callback context stay at fixed
// addresses. The C client has no thread affinity or background callbacks.
// Every request is completed synchronously by the exclusive owner, with
// no borrowed memory pointer retained between calls. The only dynamic
// transport also requires Send. Client remains !Sync. Android transfers
// ownership between JNI calls under its per-emulator mutex.
unsafe impl Send for Client {}

pub(super) fn user_agent() -> String {
    user_agent_for(vibe_emu_frontend::PACKAGED_VERSION.unwrap_or(env!("CARGO_PKG_VERSION")))
}

pub(super) fn user_agent_for(version: &str) -> String {
    // Connect accepts numeric versions only. Preview labels and build
    // metadata belong in About, never in the version or OS field.
    let version = version.split(['-', '+']).next().unwrap_or_default();
    let version = if version
        .split('.')
        .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        version
    } else {
        env!("CARGO_PKG_VERSION")
    };
    let mut bytes = [0; 80];
    // SAFETY: a null client selects the built-in version string. The
    // library writes at most the capacity and terminates the buffer.
    unsafe { rc_client_get_user_agent_clause(ptr::null_mut(), bytes.as_mut_ptr(), bytes.len()) };
    let clause = unsafe { text(bytes.as_ptr()) };
    format!("vibeEmu/{version} ({}) {clause}", std::env::consts::OS)
}

impl Client {
    pub fn new(transport: Box<dyn Transport>, rules: Rules) -> Option<Self> {
        let context = Box::new(Context {
            started: std::time::Instant::now(),
            advance_ms: Cell::new(0),
            disconnected: Cell::new(false),
            transport: RefCell::new(Some(transport)),
            memory: Cell::new(ptr::null()),
            requests: RefCell::default(),
            events: RefCell::default(),
        });
        // SAFETY: the context allocation is stable until after client destruction.
        let handle = NonNull::new(unsafe {
            vibe_ra_create(ptr::from_ref(&*context).cast(), rules.hardcore().into())
        })?;
        Some(Self { handle, context })
    }

    pub fn login(&self, user: &str, secret: &str, use_token: bool) {
        // The caller validates nonempty, NUL-free credentials. Keep no
        // copy of the password once the runtime has encoded its request.
        let terminate = |s: &str| {
            let mut bytes = Zeroizing::new(Vec::with_capacity(s.len() + 1));
            bytes.extend_from_slice(s.as_bytes());
            bytes.push(0);
            bytes
        };
        let name = terminate(user);
        let secret = terminate(secret);
        // SAFETY: both NUL-terminated buffers outlive the synchronous call.
        unsafe {
            vibe_ra_login(
                self.handle.as_ptr(),
                name.as_ptr().cast(),
                secret.as_ptr().cast(),
                use_token.into(),
            )
        }
    }

    pub fn load(&self, rom: &[u8]) {
        // SAFETY: the adapter computes the game ID before returning. The
        // library copies the hash. It never retains the cartridge pointer.
        unsafe { vibe_ra_load(self.handle.as_ptr(), rom.as_ptr(), rom.len()) }
    }

    pub fn reset(&self) {
        // SAFETY: the client is live and exclusively owned.
        unsafe { rc_client_reset(self.handle.as_ptr()) }
    }

    pub fn progress(&self, limit: usize) -> Option<Vec<u8>> {
        // SAFETY: only the emulation thread can use this handle. No frame
        // or server callback can change the required size between calls.
        let client = self.handle.as_ptr();
        let size = unsafe { rc_client_progress_size(client) };
        if size == 0 || size > limit {
            return None;
        }
        let mut data = vec![0; size];
        // SAFETY: the destination has exactly the advertised writable size.
        let result = unsafe { rc_client_serialize_progress_sized(client, data.as_mut_ptr(), size) };
        (result == 0).then_some(data)
    }

    pub fn restore(&self, data: Option<&[u8]>) -> bool {
        // Passing NULL is the client's documented reset for machine-only states.
        let (buffer, size) = data.map_or((ptr::null(), 0), |s| (s.as_ptr(), s.len()));
        // SAFETY: use the length-aware API with a live borrowed slice or
        // NULL and zero. The runtime retains no input pointer.
        unsafe { rc_client_deserialize_progress_sized(self.handle.as_ptr(), buffer, size) == 0 }
    }

    pub fn poll(&self) {
        // Requests may enqueue more requests. Never hold a RefCell borrow
        // while calling back into the runtime.
        let count = self.context.requests.borrow().len();
        for _ in 0..count {
            let Some(pending) = self.context.requests.borrow_mut().pop_front() else {
                break;
            };
            match pending.result.as_ref().map(Receiver::try_recv) {
                Some(Ok(reply)) => pending.finish(reply),
                Some(Err(TryRecvError::Empty)) => {
                    self.context.requests.borrow_mut().push_back(pending)
                }
                Some(Err(TryRecvError::Disconnected)) => pending.finish(Reply::failed(true)),
                None => pending.finish(Reply::failed(false)),
            }
        }
    }

    pub fn evaluate(&self, machine: &GameBoy, frame: bool) {
        // SAFETY: background reads are disabled. Only these two calls
        // see a machine, and neither can outlive this immutable borrow.
        self.context.memory.set(ptr::from_ref(machine));
        unsafe {
            if frame {
                rc_client_do_frame(self.handle.as_ptr())
            } else {
                rc_client_idle(self.handle.as_ptr())
            }
        }
        self.context.memory.set(ptr::null());
    }

    pub fn event(&self) -> Option<Event> {
        self.context.events.borrow_mut().pop_front()
    }

    pub fn list(&self) -> Option<Vec<Achievement>> {
        let mut rows = Vec::new();
        // SAFETY: only vibe_ra_item touches the vector during this call.
        let success =
            unsafe { vibe_ra_list(self.handle.as_ptr(), ptr::from_mut(&mut rows).cast()) };
        (success != 0).then_some(rows)
    }

    pub fn leaderboards(&self) -> Vec<Leaderboard> {
        let mut rows = Vec::new();
        // SAFETY: the callback owns this borrow until the call returns.
        unsafe { vibe_ra_leaderboards(self.handle.as_ptr(), ptr::from_mut(&mut rows).cast()) };
        rows
    }

    pub fn presence(&self) -> String {
        let mut bytes = [0; 512];
        // SAFETY: keep a terminator even if the message is truncated.
        unsafe {
            if rc_client_has_rich_presence(self.handle.as_ptr()) == 0 {
                return String::new();
            }
            rc_client_get_rich_presence_message(
                self.handle.as_ptr(),
                bytes.as_mut_ptr(),
                bytes.len() - 1,
            );
            text(bytes.as_ptr())
        }
    }

    #[cfg(test)]
    pub fn advance_time(&self, ms: u64) {
        self.context
            .advance_ms
            .set(self.context.advance_ms.get() + ms);
    }

    #[cfg(test)]
    pub fn hardcore(&self) -> bool {
        unsafe { rc_client_get_hardcore_enabled(self.handle.as_ptr()) != 0 }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Cancel queued HTTP work. Let the runtime dispose of each async
        // operation while its parent client and callback context still exist.
        self.context.transport.borrow_mut().take();
        if self.context.disconnected.get() {
            // rcheevos 12.5 leaves delayed award callbacks on its queue
            // when destroyed. Their maximum backoff is 120 s. Run them
            // once with transport disabled so the normal completion path
            // below can release them before the game is destroyed.
            self.context
                .advance_ms
                .set(self.context.advance_ms.get() + 121_000);
            // SAFETY: the client still owns the game. No network is
            // possible and all memory reads return zero bytes.
            unsafe { rc_client_idle(self.handle.as_ptr()) };
        }
        loop {
            let Some(pending) = self.context.requests.borrow_mut().pop_front() else {
                break;
            };
            pending.finish(Reply::failed(false));
        }
        // SAFETY: this is the only owner of the live handle.
        unsafe { rc_client_destroy(self.handle.as_ptr()) };
    }
}

// Use a monotonic clock per session. This also avoids the shared mutable
// fallback clock in the runtime on platforms without CLOCK_MONOTONIC.
#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_millis(ctx: *const Context) -> u64 {
    // SAFETY: client.c registers this callback after setting our context.
    let context = unsafe { &*ctx };
    context.started.elapsed().as_millis() as u64 + context.advance_ms.get()
}

// SAFETY for the callbacks below: client.c passes our original boxed
// context or the vector from list(). All strings are optional, NUL-terminated
// and borrowed only until the callback returns.
unsafe fn text(s: *const c_char) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_read(
    ctx: *const Context,
    address: u32,
    out: *mut u8,
    size: u32,
) -> u32 {
    let Some(machine) = (unsafe { (*ctx).memory.get().as_ref() }) else {
        return 0;
    };
    if size == 0 || size as usize > achievement_memory::END || out.is_null() {
        return 0;
    }
    // The host grants a buffer of size bytes. Initialize it before
    // forming a Rust slice, even for a read that will fail partway.
    unsafe { out.write_bytes(0, size as usize) };
    let buffer = unsafe { std::slice::from_raw_parts_mut(out, size as usize) };
    achievement_memory::read(machine, address as usize, buffer) as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_request(
    ctx: *const Context,
    url: *const c_char,
    form: *const c_char,
    complete: Complete,
    data: *mut c_void,
) {
    let context = unsafe { &*ctx };
    let result = context.transport.borrow().as_ref().and_then(|transport| {
        if url.is_null()
            || form.is_null()
            || unsafe { CStr::from_ptr(url) }.to_bytes() != ENDPOINT.as_bytes()
        {
            return None;
        }
        let bytes = unsafe { CStr::from_ptr(form) }.to_bytes();
        Some(transport.submit(Body::new(bytes.to_vec())))
    });
    context.requests.borrow_mut().push_back(Pending {
        result,
        complete,
        data,
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_signed_in(
    ctx: *const Context,
    label: *const c_char,
    username: *const c_char,
    token: *const c_char,
) {
    // Copy only into a zeroizing token, separate from display text. These
    // strings belong to the client until logout or destruction.
    let record = if username.is_null() || token.is_null() {
        None
    } else {
        let user = unsafe { CStr::from_ptr(username) }.to_str().ok();
        let secret = unsafe { CStr::from_ptr(token) }.to_str().ok();
        user.zip(secret)
            .and_then(|(name, key)| LoginToken::new(name, key))
    };
    let event = match record {
        Some(token) => Event::SignedIn(unsafe { text(label) }, token),
        None => Event::Failed("Invalid sign-in response.".into()),
    };
    unsafe { &*ctx }.events.borrow_mut().push_back(event);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_event(
    ctx: *const Context,
    kind: c_int,
    label: *const c_char,
    value: u32,
) {
    let event = match kind {
        1 => Event::Rejected,
        2 => Event::Loaded(unsafe { text(label) }, value),
        3 => Event::Unknown,
        4 => Event::Failed(unsafe { text(label) }),
        6 => {
            unsafe { &*ctx }.disconnected.set(true);
            Event::Disconnected
        }
        7 => {
            unsafe { &*ctx }.disconnected.set(false);
            Event::Reconnected
        }
        8 => Event::ServerError,
        9 => Event::Completed,
        10 => Event::Leaderboard(format!("Started {}", unsafe { text(label) })),
        11 => Event::Leaderboard(format!("Attempt ended · {}", unsafe { text(label) })),
        12 => Event::Leaderboard(format!("Submitted {}", unsafe { text(label) })),
        13 => Event::Leaderboard(format!("Rank {value} · {}", unsafe { text(label) })),
        _ => return,
    };
    unsafe { &*ctx }.events.borrow_mut().push_back(event);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_indicator(
    ctx: *const Context,
    kind: c_int,
    id: u32,
    title: *const c_char,
    detail: *const c_char,
) {
    let indicator = match kind {
        1 => Indicator::Challenge(id),
        2 => Indicator::Measured,
        3 => Indicator::Tracker(id),
        _ => return,
    };
    let message = (!title.is_null()).then(|| {
        let title = unsafe { text(title) };
        match indicator {
            Indicator::Challenge(_) => format!("Challenge · {title}"),
            Indicator::Measured => format!("{title} · {}", unsafe { text(detail) }),
            Indicator::Tracker(_) => title,
        }
    });
    unsafe { &*ctx }
        .events
        .borrow_mut()
        .push_back(Event::Indicator(indicator, message));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_board(
    rows: *mut c_void,
    title: *const c_char,
    description: *const c_char,
    value: *const c_char,
) {
    let items = unsafe { &mut *rows.cast::<Vec<Leaderboard>>() };
    items.push(Leaderboard {
        title: unsafe { text(title) },
        description: unsafe { text(description) },
        value: unsafe { text(value) },
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_unlocked(
    ctx: *const Context,
    title: *const c_char,
    points: u32,
    badge: *const c_char,
) {
    let unlock = Unlock {
        title: unsafe { text(title) },
        points,
        badge: badges::filename(&unsafe { text(badge) }).to_owned(),
    };
    unsafe { &*ctx }
        .events
        .borrow_mut()
        .push_back(Event::Earned(unlock));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vibe_ra_item(
    rows: *mut c_void,
    id: u32,
    title: *const c_char,
    description: *const c_char,
    points: u32,
    measured: *const c_char,
    earned: c_int,
    unsupported: c_int,
    unsynced: c_int,
    challenge: c_int,
    badge: *const c_char,
) {
    let items = unsafe { &mut *rows.cast::<Vec<Achievement>>() };
    items.push(Achievement {
        id,
        badge: badges::filename(&unsafe { text(badge) }).to_owned(),
        title: unsafe { text(title) },
        description: unsafe { text(description) },
        points,
        measured: unsafe { text(measured) },
        earned: earned != 0,
        unsupported: unsupported != 0,
        unsynced: unsynced != 0,
        challenge: challenge != 0,
    });
}
