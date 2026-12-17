use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::{Alpha, Picture, Receiver, Sender, SenderId, Status};

#[test]
fn a_slot_with_no_end_is_skipped_and_a_short_view_ends_the_list() {
    let mut bytes = vec![0u8; NAME_LEN * 3 + 100];
    bytes[..3].copy_from_slice(b"one");
    bytes[NAME_LEN..NAME_LEN * 2].fill(b'x');
    bytes[NAME_LEN * 2..NAME_LEN * 2 + 3].copy_from_slice(b"two");
    bytes[NAME_LEN * 3..].fill(b'y');

    assert_eq!(read_names(&bytes), vec!["one", "two"]);
}

#[test]
fn names_are_written_sorted_into_the_slots_the_map_has() {
    let names = vec!["b".to_string(), "a".to_string(), "c".to_string()];
    let bytes = write_names(NAME_LEN * 2 + 7, &names);

    assert_eq!(bytes.len(), NAME_LEN * 2);
    assert_eq!(read_names(&bytes), vec!["a", "b"]);
}

#[test]
fn info_round_trips_and_its_description_always_ends() {
    let info = Info {
        share_handle: 0x4000_1234,
        width: 640,
        height: 360,
        format: 87,
        description: "x".repeat(400),
        partner_id: 0,
    };
    let bytes = info.bytes();

    assert_eq!(bytes.len(), INFO_LEN);
    assert_eq!(bytes[275], 0);
    let back = Info::parse(&bytes).unwrap();
    assert_eq!(back.description.len(), 255);
    assert_eq!((back.width, back.height, back.format), (640, 360, 87));
    assert!(Info::parse(&bytes[..INFO_LEN - 1]).is_none());
}

fn wait_for<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        if let Some(found) = f() {
            return found;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for {what}");
}

/// Needs a Direct3D 11 device: `cargo test -p rox-share -- --ignored`.
#[test]
#[ignore]
fn pixels_sent_come_back_through_a_receiver() {
    let name = format!("rox-share test {}", std::process::id());
    let sender = Sender::start(&name).unwrap();

    let (width, height) = (64u32, 32u32);
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for px in rgba.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[10, 20, 30, 128]);
    }
    sender.publish(Picture::Pixels {
        width,
        height,
        rgba: Arc::new(rgba),
        alpha: Alpha::Straight,
    });

    let live = wait_for("the sender", || match sender.status() {
        Status::Live { name } => Some(name),
        _ => None,
    });
    assert_eq!(live, name);

    let directory = crate::Directory::watch();
    wait_for("the list", || {
        directory
            .senders()
            .contains(&SenderId::named(&name))
            .then_some(())
    });

    let receiver = Receiver::open(&SenderId::named(&name), None).unwrap();
    let frame = wait_for("a frame", || receiver.frame(0));
    assert_eq!((frame.width, frame.height), (width, height));
    assert_eq!(&frame.rgba[..4], &[10, 20, 30, 128]);

    drop(sender);
    wait_for("the name to leave the list", || {
        (!directory.senders().contains(&SenderId::named(&name))).then_some(())
    });
}

/// A list map someone made first at one page, every slot full and unterminated.
#[test]
#[ignore]
fn a_short_hostile_list_is_read_without_faulting() {
    let list = Map::create(LIST, 4096).unwrap();
    if !list.made {
        // Another Spout program is running, so the list isn't ours to shape.
        return;
    }
    let lock = list.mutex.try_lock().unwrap();
    list.write(&[b'A'; 4096]);
    drop(lock);

    let directory = crate::Directory::watch();
    std::thread::sleep(Duration::from_millis(700));
    assert!(directory.senders().is_empty());
}
