//! Measure queue transfer throughput and the time spent draining a ready callback buffer.
use std::hint::{black_box, spin_loop};
use std::time::Instant;
use vibe_emu_core::audio_queue::audio_queue;

const CALLBACK_FRAMES: usize = 256;
const CALLBACKS: usize = 32_768;

fn main() {
    let (producer, consumer) = audio_queue(2048);
    let mut timings = Vec::with_capacity(CALLBACKS);
    let mut output = [(0i16, 0i16); CALLBACK_FRAMES];
    let start = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            for i in 0..CALLBACK_FRAMES * CALLBACKS {
                let left = i as i16;
                while !producer.push_stereo(left, !left) {
                    spin_loop();
                }
            }
        });
        for _ in 0..CALLBACKS {
            while consumer.len() < CALLBACK_FRAMES {
                spin_loop();
            }
            let callback = Instant::now();
            for frame in &mut output {
                *frame = consumer.pop_stereo().unwrap();
            }
            black_box(&output);
            timings.push(callback.elapsed());
        }
    });
    let elapsed = start.elapsed();
    timings.sort_unstable();
    println!(
        "{:.2} Mframes/s, callback p50 {} ns, p99 {} ns",
        (CALLBACK_FRAMES * CALLBACKS) as f64 / elapsed.as_secs_f64() / 1e6,
        timings[CALLBACKS / 2].as_nanos(),
        timings[CALLBACKS * 99 / 100].as_nanos(),
    );
}
