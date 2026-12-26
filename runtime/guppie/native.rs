//! Native fixed-step and keyboard lifecycle for compiled Guppie applications.
//!
//! The presentation host owns the clock and forwards physical key events. Any
//! callback error faults the lifecycle; it must not be resumed after a partial
//! game action.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const TICKS_PER_SECOND: u128 = 1_000_000_000;
const MAX_STEPS: u32 = 5;

pub trait Game {
    type Error;

    fn initialize(&mut self) -> Result<(), Self::Error>;
    fn tick(&mut self, input: &BTreeMap<String, bool>) -> Result<(), Self::Error>;
    fn command(&mut self, name: &str) -> Result<(), Self::Error>;
    fn has_action(&self, _name: &str) -> bool {
        false
    }
    /// Dispatch an externally supplied parameterized action; implementations validate arguments.
    fn command_with_args(&mut self, name: &str, args: &[ActionArgument]) -> Result<(), Self::Error>
    where
        Self::Error: From<String>,
    {
        if args.is_empty() {
            self.command(name)
        } else {
            Err(format!("command {name} does not accept arguments").into())
        }
    }
    fn drain_audio_events(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn persistence_snapshot(&self) -> Result<String, Self::Error>
    where
        Self::Error: From<String>,
    {
        Err("persistence is not configured".to_owned().into())
    }
    fn persistence_restore(&mut self, _data: &str) -> Result<(), Self::Error>
    where
        Self::Error: From<String>,
    {
        Err("persistence is not configured".to_owned().into())
    }
}

/// A checked value accepted by native parameterized actions.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionArgument {
    Bool(bool),
    Number(f64),
    String(String),
    Record(BTreeMap<String, ActionValue>),
}

/// A scalar or null field value supplied to a flat-record action parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    InvalidTickRate,
    InvalidBinding(String),
    ClockMovedBackwards,
    Faulted,
    Game(E),
}

pub struct Lifecycle {
    rate: u32,
    keys: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    held: BTreeSet<String>,
    pending: BTreeSet<String>,
    previous: Option<Duration>,
    accumulated: u128,
    faulted: bool,
}

fn identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Lifecycle {
    pub fn start<G: Game>(
        rate: u32,
        keys: BTreeMap<String, String>,
        commands: BTreeMap<String, String>,
        game: &mut G,
    ) -> Result<Self, Error<G::Error>> {
        if !(1..=120).contains(&rate) {
            return Err(Error::InvalidTickRate);
        }
        for (code, target) in keys.iter().chain(commands.iter()) {
            if code.is_empty()
                || !identifier(target)
                || keys.contains_key(code) && commands.contains_key(code)
            {
                return Err(Error::InvalidBinding(code.clone()));
            }
        }
        game.initialize().map_err(Error::Game)?;
        Ok(Self {
            rate,
            keys,
            commands,
            held: BTreeSet::new(),
            pending: BTreeSet::new(),
            previous: None,
            accumulated: 0,
            faulted: false,
        })
    }

    fn check<E>(&self) -> Result<(), Error<E>> {
        if self.faulted {
            Err(Error::Faulted)
        } else {
            Ok(())
        }
    }

    pub fn has_binding(&self, code: &str) -> bool {
        self.keys.contains_key(code) || self.commands.contains_key(code)
    }

    pub fn key_down<G: Game>(
        &mut self,
        code: &str,
        repeat: bool,
        game: &mut G,
    ) -> Result<(), Error<G::Error>> {
        self.check()?;
        if repeat || self.held.contains(code) {
            return Ok(());
        }
        if self.keys.contains_key(code) || self.commands.contains_key(code) {
            self.held.insert(code.to_owned());
        }
        if let Some(input) = self.keys.get(code) {
            self.pending.insert(input.clone());
        }
        if let Some(command) = self.commands.get(code) {
            if let Err(error) = game.command(command) {
                self.faulted = true;
                return Err(Error::Game(error));
            }
        }
        Ok(())
    }

    pub fn key_up<E>(&mut self, code: &str) -> Result<(), Error<E>> {
        self.check()?;
        self.held.remove(code);
        Ok(())
    }

    pub fn command_with_args<G: Game>(
        &mut self,
        name: &str,
        args: &[ActionArgument],
        game: &mut G,
    ) -> Result<(), Error<G::Error>>
    where
        G::Error: From<String>,
    {
        self.check()?;
        if let Err(error) = game.command_with_args(name, args) {
            self.faulted = true;
            return Err(Error::Game(error));
        }
        Ok(())
    }

    /// Call on focus loss or suspension; the host must stop advancing until resumed.
    pub fn suspend<E>(&mut self) -> Result<(), Error<E>> {
        self.check()?;
        self.held.clear();
        self.pending.clear();
        self.previous = None;
        self.accumulated = 0;
        Ok(())
    }

    /// Advance using a monotonic timestamp; rendering is the host's responsibility.
    pub fn advance<G: Game>(
        &mut self,
        now: Duration,
        game: &mut G,
    ) -> Result<u32, Error<G::Error>> {
        self.check()?;
        if let Some(previous) = self.previous {
            let elapsed = now
                .checked_sub(previous)
                .ok_or(Error::ClockMovedBackwards)?;
            self.accumulated += elapsed.as_nanos() * u128::from(self.rate);
        }
        self.previous = Some(now);
        let mut steps = 0;
        while self.accumulated >= TICKS_PER_SECOND && steps < MAX_STEPS {
            let mut input: BTreeMap<String, bool> = self
                .keys
                .values()
                .map(|name| (name.clone(), false))
                .collect();
            for code in &self.held {
                if let Some(name) = self.keys.get(code) {
                    input.insert(name.clone(), true);
                }
            }
            for name in std::mem::take(&mut self.pending) {
                input.insert(name, true);
            }
            if let Err(error) = game.tick(&input) {
                self.faulted = true;
                return Err(Error::Game(error));
            }
            self.accumulated -= TICKS_PER_SECOND;
            steps += 1;
        }
        if steps == MAX_STEPS {
            self.accumulated %= TICKS_PER_SECOND;
        }
        Ok(steps)
    }
}
