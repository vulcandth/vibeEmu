use super::*;

#[test]
fn endpoint_diagnostics_show_queue_depth_without_consuming_audio() {
    let (producer, consumer) = audio_queue(3);
    assert!(producer.push_stereo(-123, 456));
    for description in [format!("{producer:?}"), format!("{consumer:?}")] {
        assert!(description.contains("len: 1"), "{description}");
        assert!(description.contains("capacity: 3"), "{description}");
        assert!(!description.contains("-123"));
    }
    assert_eq!(consumer.pop_stereo(), Some((-123, 456)));
    assert!(format!("{producer:?}").contains("len: 0"));
}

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
    // A slow machine can take longer than 30 seconds to transfer the entire
    // sequence. Bound each wait for progress on the other end of the queue.
    let stall_timeout = std::time::Duration::from_secs(30);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            for i in 0..frames {
                let deadline = std::time::Instant::now() + stall_timeout;
                while !producer.push_stereo(i as i16, (i >> 16) as i16) {
                    assert!(std::time::Instant::now() < deadline, "producer stalled");
                    std::thread::yield_now();
                }
            }
        });
        for i in 0..frames {
            let deadline = std::time::Instant::now() + stall_timeout;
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
