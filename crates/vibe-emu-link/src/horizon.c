/* Keep socket constants and errno interpretation inside the SDK ABI. Rust's
 * Horizon libc poll constants do not match libctru. All operations remain
 * nonblocking; deadlines and handshake waits run on the network thread. */
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/tcp.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <unistd.h>
#include <3ds.h>

/* A same-priority network worker can wait for the emulation frame to yield.
 * Give the short, sleeping I/O worker precedence, like the VBlank presenter. */
int vibe_link_worker_priority(void) {
    s32 priority;
    Result r = svcGetThreadPriority(&priority, CUR_THREAD_HANDLE);
    if (R_FAILED(r)) return (int)r;
    return (int)svcSetThreadPriority(CUR_THREAD_HANDLE, priority > 0x20 ? priority - 1 : priority);
}

static int result(int n) {
    if (n >= 0) return n;
    if (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINPROGRESS || errno == EALREADY) return -1;
    if (errno == EINTR) return -2;
    return -3;
}
int vibe_link_open(void) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -3;
    int one = 1;
    if (ioctl(fd, FIONBIO, &one) < 0) { close(fd); return -3; }
    return fd;
}
int vibe_link_connect(int fd, uint32_t address, uint16_t port) {
    struct sockaddr_in peer = {0};
    peer.sin_family = AF_INET;
    peer.sin_addr.s_addr = address;
    peer.sin_port = htons(port);
    int n = connect(fd, (struct sockaddr *)&peer, sizeof(peer));
    if (n < 0 && errno == EISCONN) return 0;
    return result(n);
}
int vibe_link_listen(int fd, uint32_t address, uint16_t port) {
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = address;
    addr.sin_port = htons(port);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) < 0) return -3;
    return result(listen(fd, 1));
}
int vibe_link_accept(int fd, uint32_t *address, uint16_t *port) {
    struct sockaddr_in peer = {0};
    socklen_t len = sizeof(peer);
    int accepted = accept(fd, (struct sockaddr *)&peer, &len);
    if (accepted < 0) return result(accepted);
    int one = 1;
    if (ioctl(accepted, FIONBIO, &one) < 0) { close(accepted); return -3; }
    *address = peer.sin_addr.s_addr;
    *port = ntohs(peer.sin_port);
    return accepted;
}
int vibe_link_read(int fd, void *buf, unsigned size) { return result(recv(fd, buf, size, 0)); }
int vibe_link_write(int fd, const void *buf, unsigned size) { return result(send(fd, buf, size, 0)); }
int vibe_link_nodelay(int fd, int enabled) { return result(setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &enabled, sizeof(enabled))); }
void vibe_link_close(int fd) { close(fd); }
