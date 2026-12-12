use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Wave {
    Sine,
    Square,
    Triangle,
    Sawtooth,
    Noise,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tone {
    pub(super) frequency: f64,
    #[serde(default)]
    pub(super) end_frequency: Option<f64>,
    #[serde(default = "tone_duration")]
    pub(super) duration: f64,
    #[serde(default = "tone_volume")]
    pub(super) volume: f64,
    #[serde(default = "tone_wave")]
    pub(super) wave: Wave,
}
fn tone_duration() -> f64 {
    0.1
}
fn tone_volume() -> f64 {
    0.15
}
fn tone_wave() -> Wave {
    Wave::Sine
}
impl Tone {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (20.0..=8000.0).contains(&self.frequency)
                && self
                    .end_frequency
                    .is_none_or(|f| (20.0..=8000.0).contains(&f)),
            "Tone frequency and end_frequency must be 20-8000 Hz"
        );
        ensure!(
            (0.01..=1.0).contains(&self.duration),
            "Tone duration must be 0.01-1 seconds"
        );
        ensure!(
            (0.0..=0.5).contains(&self.volume),
            "Tone volume must be 0-0.5"
        );
        Ok(())
    }
}
