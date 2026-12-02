use std::cell::Cell;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Single-producer / single-consumer ring buffer of stereo i16 frames.
///
/// Intended for the emulator thread (producer) feeding an audio callback thread
/// (consumer) without locks.
///
/// This queue is *lossy* when full: new pushes are dropped.
pub struct AudioConsumer {
    tail: Cell<usize>,
    cached_head: Cell<usize>,
    inner: Arc<Inner>,
}

/// Producer end of the audio ring buffer; driven by the emulator thread.
pub struct AudioProducer {
    head: Cell<usize>,
    cached_tail: Cell<usize>,
    inner: Arc<Inner>,
}

// Each thread publishes its own cursor. Keep the writes on separate cache lines.
#[repr(align(64))]
struct PublishedCursor(AtomicUsize);

struct Inner {
    // One spare slot distinguishes full from empty for any capacity.
    buf: Box<[AtomicU32]>,
    head: PublishedCursor,
    tail: PublishedCursor,
}

impl Inner {
    fn len(&self) -> usize {
        let head = self.head.0.load(Ordering::Acquire);
        let tail = self.tail.0.load(Ordering::Acquire);
        if head >= tail {
            head - tail
        } else {
            (self.buf.len() - tail) + head
        }
    }

    fn capacity_frames(&self) -> usize {
        self.buf.len() - 1
    }

    #[inline]
    fn next_index(&self, idx: usize) -> usize {
        let next = idx + 1;
        if next == self.buf.len() { 0 } else { next }
    }
}

/// Creates a new audio ring buffer with the given capacity in stereo frames.
///
/// Returns an [`AudioProducer`] / [`AudioConsumer`] pair that share ownership of the
/// underlying buffer. The producer is typically driven from the emulator thread and
/// the consumer is drained by the audio backend. Each endpoint can move to its
/// own thread. Neither implements `Clone` or `Sync`, so only its owner can
/// advance its cursor. A requested capacity of zero provides one usable frame.
///
/// # Examples
///
/// ```
/// use vibe_emu_core::audio_queue::audio_queue;
///
/// let (producer, consumer) = audio_queue(4096);
///
/// producer.push_stereo(100, -100);
/// assert_eq!(consumer.pop_stereo(), Some((100, -100)));
/// assert_eq!(consumer.pop_stereo(), None); // queue is now empty
/// ```
pub fn audio_queue(capacity_frames: usize) -> (AudioProducer, AudioConsumer) {
    let cap = capacity_frames.saturating_add(1).max(2);
    let inner = Arc::new(Inner {
        buf: (0..cap).map(|_| AtomicU32::new(0)).collect(),
        head: PublishedCursor(AtomicUsize::new(0)),
        tail: PublishedCursor(AtomicUsize::new(0)),
    });

    (
        AudioProducer {
            head: Cell::new(0),
            cached_tail: Cell::new(0),
            inner: Arc::clone(&inner),
        },
        AudioConsumer {
            tail: Cell::new(0),
            cached_head: Cell::new(0),
            inner,
        },
    )
}

impl AudioProducer {
    #[inline]
    /// Push a stereo sample pair.
    ///
    /// Returns `false` and silently drops the sample if the buffer is full.
    pub fn push_stereo(&self, left: i16, right: i16) -> bool {
        let head = self.head.get();
        let next = self.inner.next_index(head);
        // Slots up to the last observed tail are already available for reuse.
        if next == self.cached_tail.get() {
            let tail = self.inner.tail.0.load(Ordering::Acquire);
            self.cached_tail.set(tail);
            if next == tail {
                return false;
            }
        }

        let frame = u32::from(left as u16) | (u32::from(right as u16) << 16);
        self.inner.buf[head].store(frame, Ordering::Relaxed);
        self.head.set(next);
        self.inner.head.0.store(next, Ordering::Release);
        true
    }

    #[inline]
    /// Number of stereo frames currently queued.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    #[inline]
    /// Returns `true` if the queue contains no frames.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    /// Maximum number of stereo frames this buffer can hold.
    pub fn capacity_frames(&self) -> usize {
        self.inner.capacity_frames()
    }
}

impl fmt::Debug for AudioProducer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioProducer")
            .field("len", &self.len())
            .field("capacity", &self.capacity_frames())
            .finish()
    }
}

impl AudioConsumer {
    #[inline]
    /// Pop and return the next stereo frame, or `None` if the buffer is empty.
    pub fn pop_stereo(&self) -> Option<(i16, i16)> {
        let tail = self.tail.get();
        // Acquiring head makes all preceding frame stores visible. The producer
        // cannot reuse this slot until we publish tail after reading the frame.
        if tail == self.cached_head.get() {
            let head = self.inner.head.0.load(Ordering::Acquire);
            self.cached_head.set(head);
            if tail == head {
                return None;
            }
        }

        let frame = self.inner.buf[tail].load(Ordering::Relaxed);
        let next = self.inner.next_index(tail);
        self.tail.set(next);
        self.inner.tail.0.store(next, Ordering::Release);
        Some((frame as i16, (frame >> 16) as i16))
    }

    #[inline]
    /// Number of stereo frames currently available for consumption.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    #[inline]
    /// Returns `true` if there are no frames available for consumption.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    /// Maximum number of stereo frames this buffer can hold.
    pub fn capacity_frames(&self) -> usize {
        self.inner.capacity_frames()
    }
}

impl fmt::Debug for AudioConsumer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioConsumer")
            .field("len", &self.len())
            .field("capacity", &self.capacity_frames())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_queue_preserves_oldest_frames_across_wraparound() {
        for requested in [0, 1, 3, 8] {
            let (producer, consumer) = audio_queue(requested);
            let capacity = requested.max(1);
            assert_eq!(producer.capacity_frames(), capacity);
            assert_eq!(consumer.capacity_frames(), capacity);
            assert_eq!(consumer.pop_stereo(), None);

            // Rotate the full ring by one each time, including signed extrema.
            let sample = |i: usize| {
                let left = i16::MIN.wrapping_add(i as i16);
                (left, !left)
            };
            for i in 0..capacity {
                let (l, r) = sample(i);
                assert!(producer.push_stereo(l, r));
            }
            for i in 0..64 {
                assert_eq!(producer.len(), capacity);
                assert!(!producer.push_stereo(7, 7));
                assert_eq!(consumer.pop_stereo(), Some(sample(i)));
                assert_eq!(consumer.len(), capacity - 1);
                let (l, r) = sample(i + capacity);
                assert!(producer.push_stereo(l, r));
            }
            for i in 64..64 + capacity {
                assert_eq!(consumer.pop_stereo(), Some(sample(i)));
            }
            assert!(producer.is_empty());
            assert!(consumer.is_empty());
            assert_eq!(consumer.pop_stereo(), None);
        }
    }

    #[test]
    fn concurrent_endpoints_deliver_each_stereo_pair_in_order() {
        let (producer, consumer) = audio_queue(7);
        let frames = 100_000u32;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                for i in 0..frames {
                    while !producer.push_stereo(i as i16, (i >> 16) as i16) {
                        assert!(std::time::Instant::now() < deadline, "producer stalled");
                        std::thread::yield_now();
                    }
                }
            });
            for i in 0..frames {
                let frame = loop {
                    if let Some(frame) = consumer.pop_stereo() {
                        break frame;
                    }
                    assert!(std::time::Instant::now() < deadline, "consumer stalled");
                    std::thread::yield_now();
                };
                assert_eq!(frame, (i as i16, (i >> 16) as i16));
            }
            assert_eq!(consumer.pop_stereo(), None);
        });
    }
}
