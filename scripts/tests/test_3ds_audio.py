"""Test actual NDSP queue code with a deterministic software receiver."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class AudioQueueTests(unittest.TestCase):
    def test_pcm_is_not_dropped_duplicated_or_reordered_at_buffer_boundaries(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'3ds.h').write_text('''
#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
typedef int Result;
#define R_FAILED(x) ((x)<0)
#define NDSP_WBUF_FREE 0
#define NDSP_WBUF_QUEUED 1
#define NDSP_WBUF_PLAYING 2
#define NDSP_WBUF_DONE 3
#define NDSP_OUTPUT_MONO 0
#define NDSP_OUTPUT_STEREO 1
#define NDSP_INTERP_LINEAR 1
#define NDSP_FORMAT_STEREO_PCM16 1
typedef struct ndspWaveBuf { int16_t *data_pcm16; unsigned nsamples; uint8_t status; } ndspWaveBuf;
int ndspInit(void); void ndspExit(void); void *linearAlloc(size_t); void linearFree(void*);
void ndspSetOutputMode(int); void ndspChnReset(int); void ndspChnSetPaused(int,bool);
void ndspChnSetInterp(int,int); void ndspChnSetRate(int,float); void ndspChnSetFormat(int,int);
void ndspChnSetMix(int,float*); void DSP_FlushDataCache(void*,unsigned);
void ndspChnWaveBufAdd(int,ndspWaveBuf*); void ndspChnWaveBufClear(int);
''')
            (root/'test.c').write_text('''
#include "3ds.h"
#include <assert.h>
#include <string.h>
static ndspWaveBuf *queue[64]; static unsigned head,tail,output_frames;
static int output_mode;static float gain;static bool paused; static int16_t output[64000];
int ndspInit(void) { head=tail=output_frames=0; return 0; }
void ndspExit(void) {} void *linearAlloc(size_t n) {return malloc(n);}
void linearFree(void *p) {free(p);} void ndspSetOutputMode(int m){assert(m==0 || m==1);output_mode=m;}
void ndspChnReset(int c){assert(c==0);} void ndspChnSetPaused(int c,bool p){assert(c==0);paused=p;}
void ndspChnSetInterp(int c,int v){assert(c==0 && v==1);}
void ndspChnSetRate(int c,float v){assert(c==0 && v==48000);}
void ndspChnSetFormat(int c,int v){assert(c==0 && v==1);}
void ndspChnSetMix(int c,float *v){assert(c==0 && v[0]>=0 && v[0]<=1 && v[1]==v[0]);gain=v[0];}
void DSP_FlushDataCache(void *p,unsigned n){assert(p && n<=4096);}
void ndspChnWaveBufAdd(int c,ndspWaveBuf *w) {
 assert(c==0 && w->nsamples>0 && w->nsamples<=1024);
 assert(w->status==NDSP_WBUF_FREE || w->status==NDSP_WBUF_DONE);
 w->status=NDSP_WBUF_QUEUED;queue[tail++]=w;
}
void ndspChnWaveBufClear(int c){assert(c==0);}
static void pump(void) {
 assert(!paused && head<tail);ndspWaveBuf *w=queue[head++];
 memcpy(output+output_frames*2,w->data_pcm16,w->nsamples*4);
 output_frames+=w->nsamples;w->status=NDSP_WBUF_DONE;
}
int vibe_audio_init(void);unsigned vibe_audio_write(const int16_t*,unsigned);
void vibe_audio_finish(void);uint64_t vibe_audio_played(void);
uint64_t vibe_audio_submitted(void);uint64_t vibe_audio_underruns(void);
unsigned vibe_audio_queued(void);void vibe_audio_exit(void);
void vibe_audio_config(unsigned,bool,bool);
int main(void) {
 int16_t input[60000];for(unsigned i=0;i<60000;i++) input[i]=(int16_t)(i*71);
 assert(vibe_audio_init()==0);
 vibe_audio_config(50,false,true);assert(gain==0.5f && output_mode==0);
 vibe_audio_config(50,true,false);assert(gain==0 && output_mode==1);
 vibe_audio_config(200,false,false);assert(gain==1 && output_mode==1);
 unsigned written=0;
 while(written<30000) {
  unsigned n=vibe_audio_write(input+written*2,30000-written);written+=n;
  if(written<30000) pump();
 }
 vibe_audio_finish();while(head<tail) pump();
 assert(vibe_audio_queued()==0);
 assert(vibe_audio_played()==30000 && vibe_audio_submitted()==30000);
 assert(vibe_audio_underruns()==0 && output_frames==30000);
 assert(memcmp(input,output,sizeof(input))==0);vibe_audio_exit();
 // An unexpected empty queue counts once, then requires another prefill.
 assert(vibe_audio_init()==0);assert(vibe_audio_write(input,3072)==3072);assert(paused);
 assert(vibe_audio_write(input+6144,3072)==3072);assert(!paused);
 while(head<tail) pump();
 assert(vibe_audio_underruns()==1);assert(vibe_audio_underruns()==1);
 vibe_audio_exit();return 0;
}
''')
            executable=root/'test'
            subprocess.run(['cc','-Wall','-Wextra','-Werror','-I',str(root),
                'platform/3ds/src/audio_ctru.c',str(root/'test.c'),'-o',str(executable)],check=True,capture_output=True)
            subprocess.run([str(executable)],check=True,capture_output=True)


if __name__ == '__main__': unittest.main()
