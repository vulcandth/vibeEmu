/* Rosalina hb:ldr protocol, informed by devkitPro/3ds-hbmenu's loader.
 * Keep the working HOME-menu CIA separate from this development-only path. */
#include <3ds.h>
#include <string.h>
#include <stdint.h>

int vibe_prepare_launch(const char *path, const char *argument) {
    if (!envIsHomebrew() || strncmp(path, "sdmc:/3ds/vibe-emu-dev/", sizeof("sdmc:/3ds/vibe-emu-dev/") - 1) != 0)
        return -1;
    Handle loader;
    Result rc = svcConnectToPort(&loader, "hb:ldr");
    if (R_FAILED(rc)) return rc;
    /* hbmenu and hb:ldr use a 0x400-byte argv block. A larger IPC static
     * buffer can panic the receiving system module before it handles the request. */
    static uint32_t argv[0x400 / sizeof(uint32_t)];
    memset(argv, 0, sizeof(argv));
    size_t pathlen = strlen(path) + 1;
    size_t arglen = argument ? strlen(argument) + 1 : 0;
    if (pathlen + arglen + 4 > sizeof(argv)) {
        svcCloseHandle(loader);
        return -2;
    }
    argv[0] = argument ? 2 : 1;
    memcpy((char *)&argv[1], path, pathlen);
    if (argument) memcpy((char *)&argv[1] + pathlen, argument, arglen);
    u32 *cmd = getThreadCommandBuffer();
    cmd[0] = IPC_MakeHeader(3, 0, 2);
    cmd[1] = IPC_Desc_StaticBuffer(sizeof(argv), 1);
    cmd[2] = (u32)argv;
    rc = svcSendSyncRequest(loader);
    if (R_SUCCEEDED(rc)) rc = cmd[1];
    if (R_SUCCEEDED(rc)) {
        const char *target = path + 5; /* sdmc:/... -> /... */
        cmd[0] = IPC_MakeHeader(2, 0, 2);
        cmd[1] = IPC_Desc_StaticBuffer(strlen(target) + 1, 0);
        cmd[2] = (u32)target;
        rc = svcSendSyncRequest(loader);
        if (R_SUCCEEDED(rc)) rc = cmd[1];
    }
    svcCloseHandle(loader);
    return rc;
}
