/* Bounded nonblocking connections using the SDK socket ABI. Rust libc's
 * Horizon poll flags disagree with the SDK, and the SDK poll path was observed
 * to consume its full two-second wait even on this reachable LAN endpoint. */
#include <3ds/os.h>
#include <3ds/svc.h>
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/in.h>
#include <stdint.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <unistd.h>

int vibe_connect_ipv4(uint32_t address, uint16_t port, int timeout_ms) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    int nonblocking = 1;
    if (ioctl(fd, FIONBIO, &nonblocking) < 0) goto fail;
    struct sockaddr_in peer = {0};
    peer.sin_family = AF_INET;
    peer.sin_addr.s_addr = address;
    peer.sin_port = htons(port);
    const uint64_t deadline = svcGetSystemTick() +
        (uint64_t)timeout_ms * SYSCLOCK_ARM11 / 1000;
    for (;;) {
        /* SOC's SO_ERROR payload is not a POSIX errno (it can remain raw -26
         * after connection). Confirm completion with connect/EISCONN instead.
         * Each attempt is nonblocking; the monotonic deadline bounds the whole
         * operation without relying on inconsistent poll readiness flags. */
        if (connect(fd, (struct sockaddr *)&peer, sizeof(peer)) == 0 ||
            errno == EISCONN) return fd;
        if (errno != EINPROGRESS && errno != EALREADY && errno != EAGAIN) goto fail;
        if (svcGetSystemTick() >= deadline) {
            errno = ETIMEDOUT;
            goto fail;
        }
        svcSleepThread(1000000); /* 1 ms, outside the core benchmark timer. */
    }
fail: {
    int error = errno;
    close(fd);
    errno = error;
    return -1;
}
}
