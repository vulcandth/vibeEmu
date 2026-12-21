use super::*;
use vibe_emu_core::serial::LinkPort;

fn command(port: &mut Printer, code: u8, bytes: &[u8]) {
    let [lo, hi] = (bytes.len() as u16).to_le_bytes();
    let mut checksum = 0u16;
    port.transfer(0x88);
    port.transfer(0x33);
    for b in [code, 0, lo, hi].into_iter().chain(bytes.iter().copied()) {
        checksum = checksum.wrapping_add(u16::from(b));
        port.transfer(b);
    }
    for b in checksum.to_le_bytes() {
        port.transfer(b);
    }
    assert_eq!(port.transfer(0), 0x81);
    assert_eq!(port.transfer(0) & 0xf1, 0);
}

fn send(port: &mut Printer, ink: u8, feed: u8, density: u8) {
    command(port, 1, &[]);
    command(port, 4, &[ink; 640]);
    command(port, 4, &[]);
    command(port, 2, &[1, feed, 0xe4, density]);
    port.advance_time(5_000, 1_000);
}

#[test]
fn continuous_pages_publish_immediately_and_only_join_in_one_session() {
    let dir = tempfile::tempdir().unwrap();
    let album = Album::new(dir.path().join("prints"));
    assert!(album.entries().unwrap().is_empty());
    let (mut printer, events) = album.connect().unwrap();
    send(&mut printer, 0xff, 0x10, 64);
    send(&mut printer, 0x00, 0x00, 64);
    send(&mut printer, 0xff, 0x03, 0);
    send(&mut printer, 0x55, 0x00, 127);
    drop(printer);
    let entries = album.entries().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(events.take(), Some(Ok(entries[0].id)));
    assert_eq!(events.take(), None);
    let pixels = album.pixels(entries[1].id).unwrap();
    let row = WIDTH * 16;
    assert_eq!(pixels.len(), 3 * row);
    assert_eq!((pixels[0], pixels[row], pixels[2 * row]), (0, 255, 64));
    assert_eq!(album.pixels(entries[0].id).unwrap()[..2], [255, 0]);

    let (mut second, _) = album.connect().unwrap();
    send(&mut second, 0x00, 0x03, 64);
    drop(second);
    assert_eq!(album.entries().unwrap().len(), 3);
}

#[test]
fn ids_survive_collisions_and_favorites_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let album = Album::new(dir.path().to_owned());
    let roll = Roll::new(album.clone());
    let id = roll.publish(None, 128, &[42; WIDTH * 16]).unwrap();
    assert_eq!(id, 128);
    let other = roll.publish(None, 128, &[0; WIDTH * 16]).unwrap();
    assert_eq!(other, 129);
    assert_eq!(album.pixels(id).unwrap(), [42; WIDTH * 16]);
    album.set_favorite(id, true).unwrap();
    album.set_favorite(id, true).unwrap();
    let reopened = Album::new(dir.path().to_owned());
    let list = reopened.entries().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, other);
    assert!(list[1].favorite);
    reopened.set_favorite(id, false).unwrap();
    assert!(!album.entries().unwrap()[1].favorite);
    album.set_favorite(id, true).unwrap();
    album.remove(id).unwrap();
    assert!(!album.marker(id).exists());
    assert_eq!(album.entries().unwrap(), [list[0].clone()]);
    assert!(album.set_favorite(id, true).is_err());
    assert!(album.remove(id).is_err());
}

#[test]
fn malformed_files_and_write_failures_do_not_hide_other_entries() {
    let dir = tempfile::tempdir().unwrap();
    let album = Album::new(dir.path().to_owned());
    fs::write(dir.path().join("print-1.png"), b"unrelated image").unwrap();
    fs::write(dir.path().join("other.png"), []).unwrap();
    fs::write(album.path(1).with_extension("part"), b"interrupted").unwrap();
    assert!(album.entries().unwrap().is_empty());
    let roll = Roll::new(album.clone());
    assert_eq!(roll.publish(None, 1, &[63; 16 * WIDTH]).unwrap(), 2);
    fs::write(album.path(3), b"invalid png").unwrap();
    assert!(album.pixels(3).is_err());
    assert_eq!(album.entries().unwrap().len(), 2);
    let mut data = vec![];
    crate::image::write_png(&mut data, 1, 1, png::ColorType::Grayscale, &[42]).unwrap();
    fs::write(album.path(4), data).unwrap();
    assert!(album.pixels(4).is_err());
    assert!(Album::new(album.path(4)).connect().is_err());
    let events = Notifications::default();
    events.report(Ok(3));
    events.report(Err("disk full".to_owned()));
    events.report(Ok(4));
    assert_eq!(events.take(), Some(Err("disk full".to_owned())));
    assert_eq!(events.take(), Some(Ok(4)));
}

fn section(ink: u8) -> Sheet {
    let (tx, rx) = mpsc::channel();
    let mut port = Printer::new(move |sheet| tx.send(sheet).unwrap());
    send(&mut port, ink, 0, 64);
    rx.try_recv().unwrap()
}

#[test]
fn deletion_and_height_limits_start_fresh_rolls() {
    let dir = tempfile::tempdir().unwrap();
    let album = Album::new(dir.path().to_owned());
    let mut roll = Roll::new(album.clone());
    let first = roll.append(section(0xff)).unwrap();
    album.set_favorite(first, true).unwrap();
    album.remove(first).unwrap();
    // Simulate deletion after the continuation was selected, before rename.
    let err = roll
        .publish(Some(first), 22, &[42; WIDTH * 32])
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert!(!album.path(first).with_extension("part").exists());
    let next = roll.append(section(0x00)).unwrap();
    assert_ne!(first, next);
    assert_eq!(album.pixels(next).unwrap(), [255; WIDTH * 16]);
    assert_eq!(album.entries().unwrap().len(), 1);
    assert!(!album.marker(first).exists());

    roll.previous = Some((next, vec![255; WIDTH * (MAX_HEIGHT - 16)]));
    assert_eq!(roll.append(section(0xff)).unwrap(), next);
    assert_eq!(album.pixels(next).unwrap().len(), WIDTH * MAX_HEIGHT);
    let extra = roll.append(section(0xff)).unwrap();
    assert_ne!(extra, next);
    assert_eq!(album.pixels(extra).unwrap(), [0; WIDTH * 16]);
}

#[test]
fn exported_png_is_a_clean_lossless_copy() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let album = Album::new(dir.path().to_owned());
    let mut roll = Roll::new(album.clone());
    let first = roll.append(section(0x55)).unwrap();
    let original = fs::read(album.path(first)).unwrap();
    File::options()
        .append(true)
        .open(album.path(first))
        .unwrap()
        .write_all(b"private trailer")
        .unwrap();
    let exported = album.png(first).unwrap();
    assert_eq!(original, exported);
    fs::write(album.path(42), exported).unwrap();
    assert_eq!(album.pixels(42).unwrap(), album.pixels(first).unwrap());
}

#[test]
fn pending_notifications_survive_a_disconnect_until_read() {
    let dir = tempfile::tempdir().unwrap();
    let album = Album::new(dir.path().to_owned());
    let (mut printer, events) = album.connect().unwrap();
    assert!(!events.pending());
    send(&mut printer, 0x33, 0x13, 64);
    assert!(events.pending());
    drop(printer);
    assert!(events.pending());
    let id = events.take().unwrap().unwrap();
    assert!(album.path(id).is_file());
    assert!(!events.pending());
}
