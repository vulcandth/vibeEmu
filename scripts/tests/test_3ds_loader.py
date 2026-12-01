"""Exercise the actual C bridge against a strict hb:ldr IPC receiver stub."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class LoaderProtocolTests(unittest.TestCase):
    def test_handoff_uses_receivers_exact_argument_buffer_size(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            # uintptr_t lets the same bridge pass pointers through IPC on this
            # 64-bit host; the console's u32 remains its native 32-bit type.
            (root/'3ds.h').write_text('''
#include <stdint.h>
#include <stddef.h>
typedef uintptr_t u32;
typedef int Handle;
typedef int Result;
#define R_FAILED(r) ((r)<0)
#define R_SUCCEEDED(r) ((r)>=0)
#define IPC_MakeHeader(c,n,t) (((c)<<16)|((n)<<6)|(t))
#define IPC_Desc_StaticBuffer(s,i) (((s)<<14)|((i)<<10)|2)
int envIsHomebrew(void);
Result svcConnectToPort(Handle*, const char*);
u32 *getThreadCommandBuffer(void);
Result svcSendSyncRequest(Handle);
void svcCloseHandle(Handle);
''')
            (root/'bridge.c').write_text(Path('platform/3ds/src/loader_ctru.c').read_text())
            (root/'test.c').write_text('''
#include "3ds.h"
#include <assert.h>
#include <string.h>
static u32 cmd[16];
static int calls, closed;
int envIsHomebrew(void) { return 1; }
Result svcConnectToPort(Handle *h, const char *s) {
    assert(strcmp(s,"hb:ldr")==0); *h=7; return 0;
}
u32 *getThreadCommandBuffer(void) { return cmd; }
void svcCloseHandle(Handle h) { assert(h==7); closed++; }
Result svcSendSyncRequest(Handle h) {
    assert(h==7);
    if (calls++==0) {
        assert(cmd[0]==IPC_MakeHeader(3,0,2));
        assert(cmd[1]==IPC_Desc_StaticBuffer(0x400,1));
        uint32_t *argv=(uint32_t*)cmd[2];
        assert(argv[0]==2);
        const char *path=(char*)&argv[1];
        assert(strcmp(path,"sdmc:/3ds/vibe-emu-dev/objects/test")==0);
        assert(strcmp(path+strlen(path)+1,"--managed")==0);
    } else {
        assert(cmd[0]==IPC_MakeHeader(2,0,2));
        assert(strcmp((char*)cmd[2],"/3ds/vibe-emu-dev/objects/test")==0);
        assert(cmd[1]==IPC_Desc_StaticBuffer(strlen((char*)cmd[2])+1,0));
    }
    cmd[1]=0; return 0;
}
int vibe_prepare_launch(const char*,const char*);
int main(void) {
    assert(vibe_prepare_launch("sdmc:/3ds/vibe-emu-dev/objects/test","--managed")==0);
    assert(calls==2 && closed==1);
    assert(vibe_prepare_launch("sdmc:/boot.3dsx",0)<0);
    assert(calls==2);
    return 0;
}
''')
            executable = root/'test'
            subprocess.run(['cc','-Wall','-Wextra','-Werror','-I',str(root),str(root/'bridge.c'),str(root/'test.c'),'-o',str(executable)],check=True,capture_output=True)
            subprocess.run([str(executable)],check=True,capture_output=True)


if __name__ == '__main__': unittest.main()
