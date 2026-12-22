#[path = "../runtime/guppie/native.rs"]
mod native;

use native::{Error, Game, Lifecycle};
use std::{collections::BTreeMap, time::Duration};

#[derive(Default)]
struct TestGame {
    initialized: usize,
    ticks: Vec<BTreeMap<String, bool>>,
    commands: Vec<String>,
    fail_tick: bool,
    fail_command: bool,
}

impl Game for TestGame {
    type Error = &'static str;

    fn initialize(&mut self) -> Result<(), Self::Error> {
        self.initialized += 1;
        Ok(())
    }

    fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<(), Self::Error> {
        self.ticks.push(input.clone());
        if self.fail_tick {
            Err("tick")
        } else {
            Ok(())
        }
    }

    fn command(&mut self, name: &str) -> Result<(), Self::Error> {
        self.commands.push(name.into());
        if self.fail_command {
            Err("command")
        } else {
            Ok(())
        }
    }
}

fn bindings(items: &[(&str, &str)]) -> BTreeMap<String, String> {
    items
        .iter()
        .map(|(key, value)| ((*key).into(), (*value).into()))
        .collect()
}

fn start(game: &mut TestGame) -> Lifecycle {
    Lifecycle::start(
        60,
        bindings(&[("KeyW", "up"), ("ArrowUp", "up"), ("KeyS", "down")]),
        bindings(&[("Enter", "start")]),
        game,
    )
    .unwrap()
}

#[test]
fn fixed_steps_keep_exact_fractional_time_and_aggregate_inputs() {
    let mut game = TestGame::default();
    let mut lifecycle = start(&mut game);
    assert_eq!(game.initialized, 1);
    lifecycle.key_down("KeyW", false, &mut game).unwrap();
    lifecycle.key_down("ArrowUp", false, &mut game).unwrap();
    lifecycle.key_up::<&str>("KeyW").unwrap();
    lifecycle.advance(Duration::ZERO, &mut game).unwrap();
    for millis in 1..=1000 {
        lifecycle
            .advance(Duration::from_millis(millis), &mut game)
            .unwrap();
    }
    assert_eq!(game.ticks.len(), 60);
    assert!(game.ticks.iter().all(|input| input["up"] && !input["down"]));
}

#[test]
fn commands_do_not_repeat_and_focus_loss_clears_input_and_time() {
    let mut game = TestGame::default();
    let mut lifecycle = start(&mut game);
    lifecycle.key_down("Enter", false, &mut game).unwrap();
    lifecycle.key_down("Enter", false, &mut game).unwrap();
    lifecycle.key_down("Enter", true, &mut game).unwrap();
    lifecycle.key_down("KeyW", false, &mut game).unwrap();
    lifecycle.advance(Duration::ZERO, &mut game).unwrap();
    lifecycle.suspend::<&str>().unwrap();
    lifecycle
        .advance(Duration::from_secs(100), &mut game)
        .unwrap();
    lifecycle
        .advance(Duration::from_millis(100_017), &mut game)
        .unwrap();
    assert_eq!(game.ticks.len(), 1);
    assert!(!game.ticks[0]["up"]);
    lifecycle.key_down("Enter", false, &mut game).unwrap();
    assert_eq!(game.commands, ["start", "start"]);
}

#[test]
fn brief_key_press_is_delivered_on_the_next_tick() {
    let mut game = TestGame::default();
    let mut lifecycle = start(&mut game);
    lifecycle.advance(Duration::ZERO, &mut game).unwrap();
    lifecycle.key_down("ArrowUp", false, &mut game).unwrap();
    lifecycle.key_up::<&str>("ArrowUp").unwrap();
    lifecycle.advance(Duration::from_millis(17), &mut game).unwrap();
    lifecycle.advance(Duration::from_millis(34), &mut game).unwrap();
    assert!(game.ticks[0]["up"]);
    assert!(!game.ticks[1]["up"]);
}

#[test]
fn catches_up_at_most_five_steps_and_rejects_clock_regression() {
    let mut game = TestGame::default();
    let mut lifecycle = start(&mut game);
    lifecycle.advance(Duration::ZERO, &mut game).unwrap();
    assert_eq!(lifecycle.advance(Duration::from_secs(1), &mut game), Ok(5));
    assert_eq!(
        lifecycle.advance(Duration::from_millis(999), &mut game),
        Err(Error::ClockMovedBackwards)
    );
    assert_eq!(lifecycle.advance(Duration::from_secs(1), &mut game), Ok(0));
    assert_eq!(game.ticks.len(), 5);
}

#[test]
fn invalid_configuration_never_initializes() {
    let mut game = TestGame::default();
    assert!(matches!(
        Lifecycle::start(0, BTreeMap::new(), BTreeMap::new(), &mut game),
        Err(Error::InvalidTickRate)
    ));
    assert!(matches!(
        Lifecycle::start(121, BTreeMap::new(), BTreeMap::new(), &mut game),
        Err(Error::InvalidTickRate)
    ));
    assert!(matches!(
        Lifecycle::start(
            60,
            bindings(&[("KeyA", "up")]),
            bindings(&[("KeyA", "start")]),
            &mut game
        ),
        Err(Error::InvalidBinding(_))
    ));
    assert!(matches!(
        Lifecycle::start(
            60,
            bindings(&[("KeyA", "not-valid")]),
            BTreeMap::new(),
            &mut game
        ),
        Err(Error::InvalidBinding(_))
    ));
    assert_eq!(game.initialized, 0);
}

#[test]
fn callback_failures_fault_the_lifecycle() {
    let mut game = TestGame {
        fail_tick: true,
        ..Default::default()
    };
    let mut lifecycle = start(&mut game);
    lifecycle.advance(Duration::ZERO, &mut game).unwrap();
    assert_eq!(
        lifecycle.advance(Duration::from_millis(17), &mut game),
        Err(Error::Game("tick"))
    );
    assert_eq!(
        lifecycle.advance(Duration::from_millis(18), &mut game),
        Err(Error::Faulted)
    );
    assert_eq!(lifecycle.suspend::<&str>(), Err(Error::Faulted));

    let mut game = TestGame {
        fail_command: true,
        ..Default::default()
    };
    let mut lifecycle = start(&mut game);
    assert_eq!(
        lifecycle.key_down("Enter", false, &mut game),
        Err(Error::Game("command"))
    );
    assert_eq!(lifecycle.key_up::<&str>("Enter"), Err(Error::Faulted));
}
