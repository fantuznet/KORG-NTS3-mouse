use super::*;
use crate::pad::{Config, Mode};
use std::cell::Cell;

#[test]
fn one_ui_wakeup_per_burst_preserves_all_controls_and_the_next_wakeup() {
    let at = Instant::now();
    let (capture, inbox) = channel(at);
    assert!(!capture.receive_and_wake(at, &[0xf8]));
    assert!(!capture.receive_and_wake(at, &[0xfe]));
    for value in 0..=127 {
        assert_eq!(capture.receive_and_wake(at, &[0xb0, 12, value]), value == 0);
    }
    let packets = inbox.drain(at).unwrap();
    assert_eq!(packets.len(), 128);
    for (i, (_, msg)) in packets.into_iter().enumerate() {
        assert_eq!(
            msg,
            Message::Cc {
                ch: 1,
                cc: 12,
                value: i as u8
            }
        );
    }
    assert!(capture.receive_and_wake(at, &[0xc0, 1]));
    assert_eq!(inbox.drain(at).unwrap(), [(at, Message::Program(1))]);
}

#[test]
fn a_single_wakeup_still_reports_an_overflow() {
    let at = Instant::now();
    let (capture, inbox) = channel(at);
    for i in 0..=CAPACITY {
        assert_eq!(capture.receive_and_wake(at, &[0xb0, 12, 10]), i == 0);
    }
    assert!(inbox.drain(at).is_err());
}

#[test]
fn late_active_sensing_wakes_even_without_a_control() {
    let at = Instant::now();
    let (capture, inbox) = channel(at);
    assert!(!capture.receive_and_wake(at, &[0xfe]));
    let late = at + Duration::from_millis(SILENCE_MS + 1);
    assert!(capture.receive_and_wake(late, &[0xfe]));
    assert!(inbox.drain(late).is_err());
}

#[test]
fn a_slow_pointer_move_cannot_press_left_after_the_original_pair_expires() {
    struct SlowMove<'a> {
        sent: Vec<Action>,
        time: &'a Cell<Instant>,
    }
    impl Output for SlowMove<'_> {
        fn send(&mut self, action: Action) -> Result<()> {
            self.sent.push(action);
            self.time.set(self.time.get() + Duration::from_millis(248));
            Ok(())
        }
    }
    let start = Instant::now();
    let at = start + Duration::from_millis(1);
    let (capture, inbox) = channel(start);
    let mut session = Session::new(
        Config {
            mode: Mode::Absolute,
            draw: true,
            ..Config::default()
        },
        start,
    );
    for (cc, value) in [(102, 127), (12, 0), (13, 127)] {
        capture.receive(at, &[0xb0, cc, value]);
    }
    assert!(
        session
            .batch(at, inbox.drain(at).unwrap())
            .unwrap()
            .is_empty()
    );
    // The 4 ms fine pair window belongs to the same delivery budget.
    let now = at + Duration::from_millis(4);
    let received = session.delivery_start(now, &[]);
    assert_eq!(received, at);
    let actions = session.batch(now, []).unwrap();
    let movement = Action::Move(Mode::Absolute, [0., 0.]);
    assert_eq!(actions, [movement, Action::LeftDown]);
    let clock = Cell::new(now);
    let mut sink = SlowMove {
        sent: vec![],
        time: &clock,
    };
    assert!(
        inbox
            .dispatch(received, actions, &mut sink, || clock.get())
            .is_err()
    );
    assert_eq!(sink.sent, [movement]);
}

#[test]
fn pre_arm_queue_entries_do_not_age_a_later_batch() {
    let start = Instant::now();
    let session = Session::new(Config::default(), start);
    let at = start + Duration::from_millis(300);
    let packets = [(start, Message::Program(1)), (at, Message::Program(1))];
    assert_eq!(session.delivery_start(at, &packets), at);
}

#[test]
fn a_slow_send_cannot_hide_lost_active_sensing() {
    let start = Instant::now();
    let (capture, inbox) = channel(start);
    capture.receive(start, &[0xfe]);
    let received = start + Duration::from_millis(SILENCE_MS - 1);
    inbox.check_delivery(received, received).unwrap();
    let failure = inbox
        .check_delivery(received + Duration::from_millis(2), received)
        .unwrap_err();
    assert!(failure.to_string().contains("signal lost"));
}
