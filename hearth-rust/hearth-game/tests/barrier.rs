//! Barrier remote input: a fake Barrier server drives the game's keys and mouse.

use std::io::{Read, Write};

use hearth_game::barrier::{key_from_barrier, Barrier};
use hearth_game::input::KeyCode;
use hearth_game::{Control, Input};

fn msg(body: &[u8]) -> Vec<u8> {
    let mut m = (body.len() as u32).to_be_bytes().to_vec();
    m.extend_from_slice(body);
    m
}

fn read_msg(s: &mut std::net::TcpStream) -> Vec<u8> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).unwrap();
    let mut body = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut body).unwrap();
    body
}

#[test]
fn a_barrier_servers_keyboard_and_mouse_drive_the_game() {
    assert_eq!(key_from_barrier(b'w' as u16), Some(KeyCode::KeyW));
    assert_eq!(key_from_barrier(b'W' as u16), Some(KeyCode::KeyW));
    assert_eq!(key_from_barrier(0xEF1B), Some(KeyCode::Escape));
    assert_eq!(key_from_barrier(0xEFBE), Some(KeyCode::F1));
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = server.local_addr().unwrap();
    let mut b = Barrier::connect(&addr.to_string(), "tv-pc", (1920, 1080)).unwrap();
    let (mut s, _) = server.accept().unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
    let mut input = Input::game_defaults();
    // hello both ways
    let mut hello = b"Barrier".to_vec();
    hello.extend_from_slice(&1u16.to_be_bytes());
    hello.extend_from_slice(&6u16.to_be_bytes());
    s.write_all(&msg(&hello)).unwrap();
    let pump = |b: &mut Barrier, input: &mut Input| {
        for _ in 0..20 {
            b.pump(input);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    pump(&mut b, &mut input);
    let reply = read_msg(&mut s);
    assert!(reply.starts_with(b"Barrier") && reply.ends_with(b"tv-pc"), "{reply:?}");
    // the server asks for the screen's size
    s.write_all(&msg(b"QINF")).unwrap();
    pump(&mut b, &mut input);
    let info = read_msg(&mut s);
    assert_eq!(&info[..4], b"DINF");
    assert_eq!(i16::from_be_bytes([info[8], info[9]]), 1920);
    // keep-alive answered
    s.write_all(&msg(b"CALV")).unwrap();
    pump(&mut b, &mut input);
    assert_eq!(read_msg(&mut s), b"CALV");
    // the pointer comes over; W goes down, the mouse moves, the left button
    let mut enter = b"CINN".to_vec();
    enter.extend_from_slice(&100i16.to_be_bytes());
    enter.extend_from_slice(&100i16.to_be_bytes());
    enter.extend_from_slice(&1u32.to_be_bytes());
    enter.extend_from_slice(&0u16.to_be_bytes());
    s.write_all(&msg(&enter)).unwrap();
    let mut down = b"DKDN".to_vec();
    down.extend_from_slice(&(b'w' as u16).to_be_bytes());
    down.extend_from_slice(&0u16.to_be_bytes());
    down.extend_from_slice(&17u16.to_be_bytes());
    s.write_all(&msg(&down)).unwrap();
    let mut mv = b"DMMV".to_vec();
    mv.extend_from_slice(&130i16.to_be_bytes());
    mv.extend_from_slice(&90i16.to_be_bytes());
    s.write_all(&msg(&mv)).unwrap();
    s.write_all(&msg(&[b'D', b'M', b'D', b'N', 1])).unwrap();
    pump(&mut b, &mut input);
    assert!(b.inside);
    assert!(input.is_held(Control::Key(KeyCode::KeyW)), "W held from the server's keyboard");
    assert!(input.held("fire"), "the left button fires");
    assert!(input.axis("move_y") > 0.5, "W moves forward");
    // the pointer leaves: everything is let go
    s.write_all(&msg(b"COUT")).unwrap();
    pump(&mut b, &mut input);
    assert!(!b.inside && !input.is_held(Control::Key(KeyCode::KeyW)));
}
