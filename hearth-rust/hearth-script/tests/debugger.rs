//! The debugger (LuaIDE's stepping): a stop point records the rest of the event line by line with its values, and
//! Step, Step over, Step out, Back and Continue move through it.

use hearth_script::Engine;

const SRC: &str = "fn double(x) {
    let y = x * 2
    return y
}
let total = 0
when hit(n) {
    let a = n + 1
    let b = double(a)
    total += b
    say(total)
}
";

#[test]
fn a_stop_point_records_the_event_line_by_line_with_its_values() {
    let mut e = Engine::new("hits.hs");
    e.load(SRC).unwrap();
    e.fire("hit", &[3.0.into()]).unwrap();
    assert!(e.take_paused().is_none(), "no stop points: nothing recorded");
    e.set_stops(&[7]);
    assert_eq!(e.stops(), vec![7]);
    e.fire("hit", &[3.0.into()]).unwrap();
    let mut t = e.take_paused().expect("stopped at line 7");
    assert_eq!(t.current().unwrap().line, 7);
    assert!(t.current().unwrap().values.iter().any(|(n, v)| n == "n" && v == "3"), "the event's own value is shown: {:?}", t.current());
    let lines: Vec<u32> = t.steps.iter().map(|s| s.line).collect();
    assert_eq!(lines, vec![7, 8, 2, 3, 9, 10], "every line in the order it ran, into double");
    // Step goes into the call; its values are the call's
    t.step();
    t.step();
    assert_eq!(t.current().unwrap().line, 2);
    assert_eq!(t.current().unwrap().depth, 1);
    assert!(t.current().unwrap().values.iter().any(|(n, v)| n == "x" && v == "4"));
    // Step out comes back to the event
    t.step_out();
    assert_eq!(t.current().unwrap().line, 9);
    assert!(t.current().unwrap().values.iter().any(|(n, v)| n == "b" && v == "8"), "b came back from double: {:?}", t.current());
    // Back, and Step over skips what a line calls
    t.back();
    t.back();
    t.back();
    assert_eq!(t.current().unwrap().line, 8);
    t.step_over();
    assert_eq!(t.current().unwrap().line, 9);
    // Continue with no further stop points runs to the end
    t.continue_to(&[7].into_iter().collect());
    assert!(t.finished() && t.current().is_none());
    // The game's state is the real run's: total went up once per fire (4*2 = 8, twice)
    assert_eq!(e.get("total").map(|v| v.to_string()).as_deref(), Some("16"));
}

#[test]
fn continue_stops_at_the_next_stop_point_and_stops_go_away() {
    let mut e = Engine::new("loop.hs");
    e.load("when go() {\n    let i = 0\n    while i < 3 {\n        i += 1\n    }\n    say(i)\n}\n").unwrap();
    e.set_stops(&[2, 4]);
    e.fire("go", &[]).unwrap();
    let mut t = e.take_paused().unwrap();
    assert_eq!(t.current().unwrap().line, 2);
    let stops = e.stops().into_iter().collect();
    let mut seen = Vec::new();
    loop {
        t.continue_to(&stops);
        match t.current() {
            Some(s) => seen.push(s.values.iter().find(|(n, _)| n == "i").map(|(_, v)| v.clone()).unwrap_or_default()),
            None => break,
        }
    }
    assert_eq!(seen, vec!["0", "1", "2"], "line 4 once each time round the loop, with i before it goes up");
    e.set_stops(&[]);
    assert!(e.stops().is_empty());
    e.fire("go", &[]).unwrap();
    assert!(e.take_paused().is_none(), "no stop points: runs straight through");
}
