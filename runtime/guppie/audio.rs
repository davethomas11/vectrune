//! Audio bridge for native games, backed by the shared Rune-Web synthesizer.

use super::native_audio::{Bridge, Output};
use anyhow::{anyhow, Context, Result};
use rquickjs::{CaughtError, Context as JsContext, Runtime};

pub struct Host {
    context: Option<JsContext>,
    _runtime: Option<Runtime>,
    _output: Option<Output>,
}

pub(super) fn install_audio(
    context: &JsContext,
    bridge: &Bridge,
    assets: &serde_json::Value,
    native_audio_runtime: &str,
    guppie_audio_runtime: &str,
) -> Result<()> {
    bridge.install(context, native_audio_runtime)?;
    context.with(|ctx| -> Result<()> {
        ctx.eval::<(), _>(guppie_audio_runtime)
            .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))?;
        let config = serde_json::to_string(assets)?;
        ctx.eval::<(), _>(format!("__RuneGuppieAudio.install({config})"))
            .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))?;
        Ok(())
    })
}

impl Host {
    pub fn new(
        assets: &str,
        native_audio_runtime: &str,
        guppie_audio_runtime: &str,
    ) -> Result<Self> {
        let assets_json: serde_json::Value =
            serde_json::from_str(assets).context("invalid embedded audio assets")?;
        let sounds = assets_json
            .get("sounds")
            .and_then(serde_json::Value::as_object)
            .context("embedded audio assets need a sounds object")?;
        let music = assets_json
            .get("music")
            .and_then(serde_json::Value::as_object)
            .context("embedded audio assets need a music object")?;
        if sounds.is_empty() && music.is_empty() {
            return Ok(Self {
                context: None,
                _runtime: None,
                _output: None,
            });
        }

        let output = match Output::open() {
            Ok(output) => output,
            Err(error) => {
                eprintln!("Native audio unavailable: {error:#}. The game will continue silently.");
                Output::silent()
            }
        };
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(64 * 1024 * 1024);
        runtime.set_max_stack_size(1024 * 1024);
        let context = JsContext::full(&runtime)?;
        install_audio(
            &context,
            &output.bridge,
            &assets_json,
            native_audio_runtime,
            guppie_audio_runtime,
        )?;
        Ok(Self {
            context: Some(context),
            _runtime: Some(runtime),
            _output: Some(output),
        })
    }

    fn eval(&self, source: &str) -> Result<()> {
        let Some(context) = &self.context else {
            return Ok(());
        };
        context.with(|ctx| {
            ctx.eval::<(), _>(source)
                .map_err(|error| anyhow!(CaughtError::from_error(&ctx, error).to_string()))
        })
    }

    pub fn event(&self, event: &str) -> Result<()> {
        let (operation, arguments) = event
            .split_once('\0')
            .context("invalid native audio event")?;
        match operation {
            "sound.play" => {
                let name = serde_json::to_string(arguments)?;
                self.eval(&format!("__RuneGuppieAudio.playSound({name})"))
            }
            "music.play" => {
                let mut args = arguments.split('\0');
                let name = serde_json::to_string(args.next().context("missing music name")?)?;
                let beat = args.next();
                let fade = args.next();
                Self::ensure_audio_args_end(&mut args)?;
                let options = match (beat, fade) {
                    (None, None) => String::new(),
                    (Some(beat), Some(fade)) => {
                        let beat = Self::finite_audio_number(beat)?;
                        let fade = Self::finite_audio_number(fade)?;
                        format!(", {beat:?}, {fade:?}")
                    }
                    _ => return Err(anyhow!("invalid native music options")),
                };
                self.eval(&format!("__RuneGuppieAudio.playMusic({name}{options})"))
            }
            "music.tempo" => {
                let tempo = Self::finite_audio_number(arguments)?;
                self.eval(&format!("__RuneGuppieAudio.setMusicTempo({tempo:?})"))
            }
            "music.stop" => self.eval("__RuneGuppieAudio.stopMusic()"),
            "music.pause" => self.pause_music(),
            "music.resume" => self.resume_music(),
            _ => Err(anyhow!("unsupported native audio event {operation}")),
        }
    }

    fn finite_audio_number(value: &str) -> Result<f64> {
        let value: f64 = value.parse().context("invalid native audio number")?;
        if !value.is_finite() {
            return Err(anyhow!("native audio number must be finite"));
        }
        Ok(value)
    }

    fn ensure_audio_args_end(args: &mut std::str::Split<'_, char>) -> Result<()> {
        if args.next().is_some() {
            return Err(anyhow!("unexpected native audio arguments"));
        }
        Ok(())
    }

    pub fn pump(&self) -> Result<()> {
        self.eval("__RuneNativeAudio.pump()")
    }

    pub fn pause_music(&self) -> Result<()> {
        self.eval("__RuneGuppieAudio.pauseMusic()")
    }

    pub fn resume_music(&self) -> Result<()> {
        self.eval("__RuneGuppieAudio.resumeMusic()")
    }
}
