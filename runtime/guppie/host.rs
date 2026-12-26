//! Presentation-independent adapter between compiled game logic and a GPU host.

use super::lifecycle::{ActionArgument, Game, Lifecycle};
use std::{collections::BTreeMap, time::Duration};

#[derive(Debug)]
pub enum SnapshotError<E> {
    Invalid(String),
    Upload(E),
}

impl<E: std::fmt::Display> std::fmt::Display for SnapshotError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(error) => write!(f, "invalid snapshot: {error}"),
            Self::Upload(error) => write!(f, "snapshot upload failed: {error}"),
        }
    }
}

impl<E: std::fmt::Debug + std::fmt::Display> std::error::Error for SnapshotError<E> {}

pub trait Snapshot {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
    fn storage_requirements(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    fn draw_counts(&self) -> Vec<(&'static str, u32, u32)> {
        Vec::new()
    }
    fn upload<E>(
        &self,
        upload: impl FnMut(&str, u64, &[u8]) -> Result<(), E>,
    ) -> Result<(), SnapshotError<E>>;
}

pub trait Display {
    fn display(&self) -> Vec<(String, String)>;
}

#[derive(Debug)]
pub enum Error<G, U> {
    Lifecycle(super::lifecycle::Error<G>),
    Upload(U),
    InvalidSnapshot(String),
    Faulted,
}

impl<G: Game + Snapshot + Display> Host<G> {
    pub fn display(&self) -> Vec<(String, String)> {
        self.game.display()
    }
}

impl<G> Host<G> {
    #[allow(dead_code)]
    pub fn game(&self) -> &G {
        &self.game
    }

    #[allow(dead_code)]
    pub fn game_mut(&mut self) -> &mut G {
        &mut self.game
    }
}

pub struct Host<G> {
    game: G,
    lifecycle: Lifecycle,
    faulted: bool,
}

impl<G: Game + Snapshot> Host<G> {
    pub fn persistence_snapshot(&self) -> Result<String, G::Error>
    where
        G::Error: From<String>,
    {
        self.game.persistence_snapshot()
    }

    pub fn has_key_binding(&self, code: &str) -> bool {
        self.lifecycle.has_binding(code)
    }

    pub fn has_action(&self, name: &str) -> bool {
        self.game.has_action(name)
    }

    pub fn render_requirements(&self) -> (Vec<(&'static str, u32)>, Vec<(&'static str, u32, u32)>) {
        (self.game.storage_requirements(), self.game.draw_counts())
    }
    pub fn start(
        mut game: G,
        tick_rate: u32,
        keys: BTreeMap<String, String>,
        commands: BTreeMap<String, String>,
    ) -> Result<Self, super::lifecycle::Error<G::Error>> {
        let lifecycle = Lifecycle::start(tick_rate, keys, commands, &mut game)?;
        Ok(Self {
            game,
            lifecycle,
            faulted: false,
        })
    }

    pub fn key_down<U>(&mut self, code: &str, repeat: bool) -> Result<(), Error<G::Error, U>> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        self.lifecycle
            .key_down(code, repeat, &mut self.game)
            .map_err(Error::Lifecycle)
    }

    pub fn key_up<U>(&mut self, code: &str) -> Result<(), Error<G::Error, U>> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        self.lifecycle.key_up(code).map_err(Error::Lifecycle)
    }

    pub fn suspend<U>(&mut self) -> Result<(), Error<G::Error, U>> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        self.lifecycle.suspend().map_err(Error::Lifecycle)
    }

    pub fn drain_audio_events(&mut self) -> Vec<String> {
        self.game.drain_audio_events()
    }

    /// Run a generated parameterized action and fault the lifecycle on failure.
    pub fn command_with_args(
        &mut self,
        name: &str,
        args: &[ActionArgument],
    ) -> Result<(), super::lifecycle::Error<G::Error>>
    where
        G::Error: From<String>,
    {
        if self.faulted {
            return Err(super::lifecycle::Error::Faulted);
        }
        self.lifecycle.command_with_args(name, args, &mut self.game)
    }

    /// Upload the current snapshot before rendering. The first call initializes
    /// the clock and uploads the initialized state without advancing the game.
    pub fn frame<U>(
        &mut self,
        now: Duration,
        upload: impl FnMut(&str, u64, &[u8]) -> Result<(), U>,
    ) -> Result<u32, Error<G::Error, U>> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        let steps = self
            .lifecycle
            .advance(now, &mut self.game)
            .map_err(Error::Lifecycle)?;
        if let Err(error) = self.game.validate() {
            self.faulted = true;
            return Err(Error::InvalidSnapshot(error));
        }
        if let Err(error) = self.game.upload(upload) {
            self.faulted = true;
            return Err(match error {
                SnapshotError::Invalid(error) => Error::InvalidSnapshot(error),
                SnapshotError::Upload(error) => Error::Upload(error),
            });
        }
        Ok(steps)
    }
}
