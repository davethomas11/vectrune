use super::config::Buffer;
use anyhow::{ensure, Context, Result};

/// Validate a byte upload to a named storage buffer before submitting it to wgpu.
pub fn validate(buffers: &[Buffer], name: &str, offset: u64, size: usize) -> Result<usize> {
    let index = buffers
        .iter()
        .position(|buffer| buffer.name == name)
        .with_context(|| format!("unknown GPU buffer {name}"))?;
    let buffer = &buffers[index];
    let size = u64::try_from(size).context("GPU upload size exceeds u64")?;
    ensure!(size > 0, "GPU upload cannot be empty");
    ensure!(
        offset % 4 == 0 && size % 4 == 0,
        "GPU uploads must be aligned to four bytes"
    );
    let end = offset
        .checked_add(size)
        .context("GPU upload range overflow")?;
    let capacity = u64::from(buffer.count) * u64::from(buffer.stride);
    ensure!(end <= capacity, "GPU upload exceeds buffer {name}");
    Ok(index)
}
