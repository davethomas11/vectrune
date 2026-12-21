#[path = "../runtime/guppie/host.rs"]
mod host;
#[path = "../runtime/guppie/native.rs"]
mod lifecycle;
use std::{collections::BTreeMap, time::Duration};

struct Game {
    value: u8,
    fail_tick: bool,
    audio_events: Vec<String>,
}
impl lifecycle::Game for Game {
    type Error = &'static str;
    fn initialize(&mut self) -> Result<(), Self::Error> {
        self.value = 3;
        self.audio_events.push("initialized".into());
        Ok(())
    }
    fn tick(&mut self, _: &BTreeMap<String, bool>) -> Result<(), Self::Error> {
        self.value += 1;
        if self.fail_tick {
            Err("tick")
        } else {
            Ok(())
        }
    }
    fn command(&mut self, _: &str) -> Result<(), Self::Error> {
        Ok(())
    }
    fn drain_audio_events(&mut self) -> Vec<String> {
        std::mem::take(&mut self.audio_events)
    }
}
impl host::Snapshot for Game {
    fn upload<E>(
        &self,
        mut write: impl FnMut(&str, u64, &[u8]) -> Result<(), E>,
    ) -> Result<(), host::SnapshotError<E>> {
        write("state", 0, &[self.value, 0, 0, 0]).map_err(host::SnapshotError::Upload)
    }
}

#[test]
fn host_uploads_initialized_state_and_stops_after_upload_failure() {
    let mut host = host::Host::start(
        Game {
            value: 0,
            fail_tick: false,
            audio_events: Vec::new(),
        },
        60,
        BTreeMap::new(),
        BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(host.drain_audio_events(), ["initialized"]);
    assert_eq!(
        host.frame(Duration::ZERO, |name, offset, bytes| {
            assert_eq!((name, offset, bytes), ("state", 0, &[3, 0, 0, 0][..]));
            Ok::<(), &str>(())
        })
        .unwrap(),
        0
    );
    assert!(matches!(
        host.frame(Duration::from_millis(17), |_, _, _| Err("gpu")),
        Err(host::Error::Upload("gpu"))
    ));
    assert!(matches!(
        host.frame(Duration::from_millis(34), |_, _, _| Ok::<_, &str>(())),
        Err(host::Error::Faulted)
    ));
    assert!(matches!(
        host.key_down::<&str>("KeyA", false),
        Err(host::Error::Faulted)
    ));
    assert!(matches!(
        host.key_up::<&str>("KeyA"),
        Err(host::Error::Faulted)
    ));
    assert!(matches!(host.suspend::<&str>(), Err(host::Error::Faulted)));
}

#[test]
fn host_never_uploads_after_game_failure() {
    let mut host = host::Host::start(
        Game {
            value: 0,
            fail_tick: true,
            audio_events: Vec::new(),
        },
        60,
        BTreeMap::new(),
        BTreeMap::new(),
    )
    .unwrap();
    host.frame(Duration::ZERO, |_, _, _| Ok::<(), &str>(()))
        .unwrap();
    assert!(matches!(
        host.frame(Duration::from_millis(17), |_, _, _| -> Result<(), &str> {
            panic!("must not upload")
        }),
        Err(host::Error::Lifecycle(lifecycle::Error::Game("tick")))
    ));
    assert!(matches!(
        host.frame(Duration::from_millis(34), |_, _, _| Ok::<_, &str>(())),
        Err(host::Error::Lifecycle(lifecycle::Error::Faulted))
    ));
}

#[test]
fn invalid_snapshots_are_reported_before_upload_and_fault_the_host() {
    struct Invalid;
    impl lifecycle::Game for Invalid {
        type Error = &'static str;
        fn initialize(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn tick(&mut self, _: &BTreeMap<String, bool>) -> Result<(), Self::Error> {
            Ok(())
        }
        fn command(&mut self, _: &str) -> Result<(), Self::Error> {
            Ok(())
        }
    }
    impl host::Snapshot for Invalid {
        fn validate(&self) -> Result<(), String> {
            Err("invalid transform".into())
        }
        fn upload<E>(
            &self,
            _: impl FnMut(&str, u64, &[u8]) -> Result<(), E>,
        ) -> Result<(), host::SnapshotError<E>> {
            panic!("invalid state must not be uploaded")
        }
    }
    let mut host = host::Host::start(Invalid, 60, BTreeMap::new(), BTreeMap::new()).unwrap();
    assert!(matches!(
        host.frame(Duration::ZERO, |_, _, _| Ok::<(), &str>(())),
        Err(host::Error::InvalidSnapshot(message)) if message == "invalid transform"
    ));
    assert!(matches!(
        host.frame(Duration::ZERO, |_, _, _| Ok::<(), &str>(())),
        Err(host::Error::Faulted)
    ));
}

#[test]
fn host_dispatches_argument_bearing_commands_and_faults_on_errors() {
    struct Parameterized {
        value: u8,
    }
    impl lifecycle::Game for Parameterized {
        type Error = String;
        fn initialize(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn tick(&mut self, _: &BTreeMap<String, bool>) -> Result<(), Self::Error> {
            Ok(())
        }
        fn command(&mut self, name: &str) -> Result<(), Self::Error> {
            Err(format!("unknown command {name}"))
        }
        fn command_with_args(
            &mut self,
            name: &str,
            args: &[lifecycle::ActionArgument],
        ) -> Result<(), Self::Error> {
            if name != "select" || args.len() != 1 {
                return Err("invalid command arguments".into());
            }
            self.value = match &args[0] {
                lifecycle::ActionArgument::Number(value)
                    if value.is_finite() && (0.0..=u8::MAX as f64).contains(value) =>
                {
                    *value as u8
                }
                _ => return Err("invalid selection".into()),
            };
            Ok(())
        }
    }
    impl host::Snapshot for Parameterized {
        fn upload<E>(
            &self,
            mut write: impl FnMut(&str, u64, &[u8]) -> Result<(), E>,
        ) -> Result<(), host::SnapshotError<E>> {
            write("state", 0, &[self.value]).map_err(host::SnapshotError::Upload)
        }
    }

    let mut host = host::Host::start(
        Parameterized { value: 0 },
        60,
        BTreeMap::new(),
        BTreeMap::from([("Escape".to_owned(), "back".to_owned())]),
    )
    .unwrap();
    assert!(host.has_key_binding("Escape"));
    assert!(!host.has_key_binding("Enter"));
    host.command_with_args("select", &[lifecycle::ActionArgument::Number(7.0)])
        .unwrap();
    host.frame(Duration::ZERO, |_, _, bytes| {
        assert_eq!(bytes, [7]);
        Ok::<(), &str>(())
    })
    .unwrap();
    assert!(matches!(
        host.command_with_args(
            "select",
            &[lifecycle::ActionArgument::String("bad".to_owned())]
        ),
        Err(lifecycle::Error::Game(error)) if error == "invalid selection"
    ));
    assert!(matches!(
        host.command_with_args("select", &[lifecycle::ActionArgument::Number(1.0)]),
        Err(lifecycle::Error::Faulted)
    ));
}
