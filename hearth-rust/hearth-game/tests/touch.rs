use glam::Vec2;
use hearth_game::input::KeyCode;
use hearth_game::touch::Gesture;
use hearth_game::{AxisSource, Control, Input};

#[test]
fn input_contexts_swap_and_block_bindings() {
    let mut i = Input::game_defaults();
    i.set(Control::Key(KeyCode::Space), true);
    i.set(Control::Key(KeyCode::KeyD), true);
    assert!(i.held("jump") && i.axis("move_x") > 0.9);
    // A pause menu: only its own actions work.
    i.bind_in("menu", "accept", Control::Key(KeyCode::Enter));
    i.push_context("menu", true);
    assert!(!i.held("jump") && i.axis("move_x") == 0.0, "the game's actions are off under the menu");
    i.set(Control::Key(KeyCode::Enter), true);
    assert!(i.held("accept"));
    i.pop_context("menu");
    assert!(i.held("jump") && !i.held("accept"), "back to the game");
    // Driving: space is the handbrake, H the horn; everything else (fire) still works as before.
    i.bind_in("driving", "jump", Control::Key(KeyCode::KeyH));
    i.bind_axis_in("driving", "move_x", AxisSource::Keys { minus: Control::Key(KeyCode::KeyJ), plus: Control::Key(KeyCode::KeyL) });
    i.push_context("driving", false);
    assert!(!i.held("jump") && i.axis("move_x") == 0.0, "the driving context's own controls win");
    i.set(Control::Key(KeyCode::KeyH), true);
    i.set(Control::Key(KeyCode::KeyL), true);
    assert!(i.held("jump") && i.axis("move_x") > 0.9);
    i.set(Control::Mouse(hearth_game::input::MouseButton::Left), true);
    assert!(i.held("fire"), "actions it doesn't bind fall through");
    assert_eq!(i.contexts(), vec!["driving"]);
}

fn screen() -> Input {
    let mut i = Input::game_defaults();
    i.screen = Vec2::new(1000.0, 500.0);
    i
}

#[test]
fn fingers_make_taps_double_taps_long_presses_swipes_and_pinches() {
    let mut i = screen();
    let p = Vec2::new(100.0, 100.0);
    i.touch_down(1, p);
    i.advance(0.1);
    i.touch_up(1, p);
    assert_eq!(i.gestures(), &[Gesture::Tap { at: p }]);
    i.end_frame();
    i.advance(0.1);
    i.touch_down(2, p + Vec2::splat(3.0));
    i.advance(0.05);
    i.touch_up(2, p + Vec2::splat(3.0));
    assert_eq!(i.gestures(), &[Gesture::DoubleTap { at: p + Vec2::splat(3.0) }]);
    i.end_frame();
    // Held still: one long press, while still down.
    i.advance(1.0);
    i.touch_down(3, p);
    i.advance(0.3);
    assert!(i.gestures().is_empty());
    i.advance(0.3);
    assert_eq!(i.gestures(), &[Gesture::LongPress { at: p }]);
    i.end_frame();
    i.advance(0.5);
    assert!(i.gestures().is_empty(), "only once");
    i.touch_up(3, p);
    assert!(i.gestures().is_empty(), "a long press isn't also a tap");
    // A quick stroke to the right.
    i.touch_down(4, p);
    i.advance(0.1);
    i.touch_move(4, Vec2::new(300.0, 110.0));
    i.touch_up(4, Vec2::new(300.0, 110.0));
    assert!(matches!(i.gestures(), [Gesture::Swipe { dir, .. }] if *dir == Vec2::X), "{:?}", i.gestures());
    i.end_frame();
    // Two fingers spreading and moving right.
    i.touch_down(5, Vec2::new(400.0, 250.0));
    i.touch_down(6, Vec2::new(600.0, 250.0));
    i.touch_move(6, Vec2::new(650.0, 250.0));
    i.end_frame();
    i.touch_move(6, Vec2::new(700.0, 250.0));
    let g = i.gestures().to_vec();
    assert!(g.iter().any(|g| matches!(g, Gesture::Pinch { scale, .. } if (scale - 1.2).abs() < 1e-4)), "{g:?}");
    assert!(g.iter().any(|g| matches!(g, Gesture::TwoFingerDrag { delta } if (delta.x - 25.0).abs() < 1e-3)), "{g:?}");
    i.release_all();
    assert!(i.touch.points.is_empty());
}

#[test]
fn the_on_screen_controller_moves_and_presses_like_a_real_one() {
    let mut i = Input::game_defaults();
    i.screen = Vec2::new(1280.0, 720.0);
    i.touch.pad.enabled = true;
    // The left thumb lands anywhere on the left and pushes right half way, then up all the way.
    let start = Vec2::new(200.0, 500.0);
    i.touch_down(1, start);
    let full = 0.12 * 720.0;
    i.touch_move(1, start + Vec2::new(full * 0.6, 0.0));
    assert!(i.axis("move_x") > 0.4 && i.axis("move_x") < 0.6, "{}", i.axis("move_x"));
    i.touch_move(1, start + Vec2::new(0.0, -full * 2.0));
    assert!(i.axis("move_y") > 0.99 && i.axis("move_x").abs() < 0.01, "up on the screen is forward");
    // The right thumb presses A: jump.
    let a = Vec2::new(0.86 * 1280.0, 0.82 * 720.0);
    i.touch_down(2, a);
    assert!(i.held("jump") && i.pressed("jump"));
    i.touch_up(2, a);
    assert!(!i.held("jump"));
    i.touch_up(1, start);
    assert_eq!(i.axis("move_y"), 0.0, "the stick springs back");
    assert!(i.gestures().is_empty(), "the controller's touches aren't taps");
}
