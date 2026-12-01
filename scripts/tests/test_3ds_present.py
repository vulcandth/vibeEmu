"""Exercise native display FIFO ownership against a simulated scanout thread."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class PresentationQueueTests(unittest.TestCase):
    def test_every_frame_is_latched_in_order_without_reusing_front_buffers(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory)
            (root/'3ds.h').write_text('''
#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
#include <pthread.h>
#define GSP_BGR8_OES 1
#define GFX_TOP 0
#define BIT(n) (1U<<(n))
typedef pthread_mutex_t LightLock;
typedef struct HostThread *Thread;
void LightLock_Init(LightLock*);void LightLock_Lock(LightLock*);void LightLock_Unlock(LightLock*);
uint64_t svcGetSystemTick(void);void svcSleepThread(int64_t);
void *linearAlloc(size_t);void linearFree(void*);void GSPGPU_FlushDataCache(void*,unsigned);
bool gspIsPresentPending(unsigned);void gspPresentBuffer(unsigned,unsigned,const void*,const void*,unsigned,unsigned);
Thread threadCreate(void (*)(void*),void*,size_t,int,int,bool);void threadJoin(Thread,uint64_t);void threadFree(Thread);
void gfxScreenSwapBuffers(unsigned,bool);void gspWaitForVBlank(void);
''')
            (root/'test.c').write_text('''
#include "3ds.h"
#include <assert.h>
#include <time.h>
#include <string.h>
struct HostThread {pthread_t id;void (*function)(void*);void *argument;};
static const uint32_t *front,*pending;
static unsigned front_number,next_number=1;
static uint64_t latch_at;
void LightLock_Init(LightLock*l){pthread_mutex_init(l,0);}
void LightLock_Lock(LightLock*l){pthread_mutex_lock(l);}
void LightLock_Unlock(LightLock*l){pthread_mutex_unlock(l);}
uint64_t svcGetSystemTick(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return (uint64_t)t.tv_sec*268123480ULL+(uint64_t)t.tv_nsec*268123480ULL/1000000000ULL;}
void svcSleepThread(int64_t n){struct timespec t={n/1000000000,n%1000000000};nanosleep(&t,0);}
void *linearAlloc(size_t n){return malloc(n);}void linearFree(void*p){free(p);}
void GSPGPU_FlushDataCache(void*p,unsigned n){assert(p&&n>0);}
bool gspIsPresentPending(unsigned s){
 assert(s==0);if(front)assert(*front==front_number);
 if(pending&&svcGetSystemTick()>=latch_at){front=pending;front_number=*front;pending=NULL;}
 return pending!=NULL;
}
void gspPresentBuffer(unsigned s,unsigned id,const void*p,const void*q,unsigned stride,unsigned mode){
 assert(s==0&&id<=1&&p==q&&stride==720&&mode==(1|64|256));
 assert(!pending);assert(*(const uint32_t*)p==next_number++);
 pending=p;latch_at=svcGetSystemTick()+26812; // one tenth of a millisecond
}
static void *entry(void*p){Thread t=p;t->function(t->argument);return NULL;}
Thread threadCreate(void(*f)(void*),void*a,size_t z,int p,int c,bool d){
 (void)z;(void)p;(void)c;assert(!d);Thread t=malloc(sizeof(*t));t->function=f;t->argument=a;
 assert(pthread_create(&t->id,NULL,entry,t)==0);return t;
}
void threadJoin(Thread t,uint64_t timeout){(void)timeout;pthread_join(t->id,NULL);}
void threadFree(Thread t){free(t);}void gfxScreenSwapBuffers(unsigned s,bool d){assert(s==0&&!d);front=NULL;pending=NULL;}
void gspWaitForVBlank(void){svcSleepThread(1000000);}
int vibe_present_init(unsigned);uint8_t *vibe_present_acquire(int*);void vibe_present_queue(unsigned,unsigned,unsigned,unsigned);
void vibe_present_finish(void);unsigned vibe_present_count(void);void vibe_present_exit(void);
void vibe_present_pause(bool);
uint64_t vibe_present_deadline(unsigned);
int main(void){
 unsigned boundaries[]={0,1,72000,1000000,UINT32_MAX};
 for(unsigned i=0;i<5;i++){
  unsigned f=boundaries[i];
  uint64_t exact=(uint64_t)((unsigned __int128)f*70224*268123480/4194304);
  assert(vibe_present_deadline(f)==exact);
 }
 assert(vibe_present_init(3)==0);
 for(unsigned frame=1;frame<=30;frame++){
  int slot;uint8_t*p;while(!(p=vibe_present_acquire(&slot)))svcSleepThread(100000);
  *(uint32_t*)p=frame;vibe_present_queue(slot,frame,0,400*240*3);
  if(frame==26){
   while(vibe_present_count()<3)svcSleepThread(100000);
   vibe_present_pause(true);svcSleepThread(30000000);
   unsigned held=vibe_present_count();svcSleepThread(30000000);
   assert(vibe_present_count()==held);vibe_present_pause(false);
  }
 }
 vibe_present_finish();while(vibe_present_count()<30)svcSleepThread(100000);
 assert(next_number==31);vibe_present_exit();return 0;
}
''')
            executable=root/'test'
            subprocess.run(['cc','-D_POSIX_C_SOURCE=200809L','-pthread','-Wall','-Wextra','-Werror',
                '-I',str(root),'platform/3ds/src/present_ctru.c',str(root/'test.c'),'-o',str(executable)],check=True,capture_output=True)
            subprocess.run([str(executable)],check=True,capture_output=True,timeout=5)


if __name__ == '__main__': unittest.main()
