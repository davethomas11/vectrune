//! Minimal ANSI + raw-mode terminal backend for `ascii_animator`.

use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Esc,
    CtrlC,
    CtrlU,
    Enter,
    Tab,
    Backspace,
    Left,
    Right,
    Up,
    Down,
    Char(char),
}

pub fn enter_alt_screen(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b[?1049h\x1b[?25l")?;
    out.flush()
}

pub fn leave_alt_screen(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b[0m\x1b[?25h\x1b[?1049l")?;
    out.flush()
}

pub fn move_to(out: &mut impl Write, col: u16, row: u16) -> io::Result<()> {
    write!(out, "\x1b[{};{}H", row + 1, col + 1)
}

pub fn clear_all(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b[2J")
}

pub fn clear_line(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b[2K")
}

pub fn reset_color(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b[0m")
}

#[cfg(unix)]
mod platform {
    use super::Key;
    use anyhow::Result;
    use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
    use nix::sys::termios::{self, SetArg, Termios};
    use std::io::{self, Read};
    use std::os::fd::AsFd;
    use std::time::Duration;

    pub struct RawMode {
        saved: Option<Termios>,
    }

    impl RawMode {
        pub fn enable() -> Result<Self> {
            let stdin = io::stdin();
            let orig = termios::tcgetattr(stdin.as_fd())?;
            let mut raw = orig.clone();
            termios::cfmakeraw(&mut raw);
            termios::tcsetattr(stdin.as_fd(), SetArg::TCSANOW, &raw)?;
            Ok(Self { saved: Some(orig) })
        }

        pub fn disable(&mut self) -> Result<()> {
            if let Some(orig) = self.saved.take() {
                let stdin = io::stdin();
                termios::tcsetattr(stdin.as_fd(), SetArg::TCSANOW, &orig)?;
            }
            Ok(())
        }
    }

    pub fn size() -> Result<(u16, u16)> {
        let mut ws = nix::libc::winsize {
            ws_row: 0,
            ws_col: 0,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let rc = unsafe { nix::libc::ioctl(nix::libc::STDOUT_FILENO, nix::libc::TIOCGWINSZ, &mut ws) };
        if rc == 0 && ws.ws_col > 0 && ws.ws_row > 0 {
            Ok((ws.ws_col, ws.ws_row))
        } else {
            Ok((80, 24))
        }
    }

    pub fn poll_key(wait: Duration) -> Result<Option<Key>> {
        let stdin = io::stdin();
        let timeout_ms = wait.as_millis().min(u16::MAX as u128) as u16;
        let mut fds = [PollFd::new(stdin.as_fd(), PollFlags::POLLIN)];
        let ready = poll(&mut fds, PollTimeout::from(timeout_ms))?;
        if ready == 0 {
            return Ok(None);
        }
        let mut buf = [0u8; 8];
        let n = io::stdin().read(&mut buf)?;
        if n == 0 {
            return Ok(None);
        }
        Ok(decode_key(&buf[..n]))
    }

    pub(super) fn decode_key(bytes: &[u8]) -> Option<Key> {
        match bytes {
            [0x03, ..] => Some(Key::CtrlC),
            [0x15, ..] => Some(Key::CtrlU),
            [b'\r', ..] | [b'\n', ..] => Some(Key::Enter),
            [b'\t', ..] => Some(Key::Tab),
            [0x7f, ..] | [0x08, ..] => Some(Key::Backspace),
            [0x1b] => Some(Key::Esc),
            [0x1b, b'[', b'A', ..] => Some(Key::Up),
            [0x1b, b'[', b'B', ..] => Some(Key::Down),
            [0x1b, b'[', b'C', ..] => Some(Key::Right),
            [0x1b, b'[', b'D', ..] => Some(Key::Left),
            [b, ..] if (32..=126).contains(b) => Some(Key::Char(*b as char)),
            _ => None,
        }
    }
}

#[cfg(not(unix))]
mod platform {
    use super::Key;
    use anyhow::Result;
    use std::time::Duration;

    pub struct RawMode;
    impl RawMode {
        pub fn enable() -> Result<Self> {
            Ok(Self)
        }
        pub fn disable(&mut self) -> Result<()> {
            Ok(())
        }
    }

    pub fn size() -> Result<(u16, u16)> {
        let cols = std::env::var("COLUMNS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(80);
        let rows = std::env::var("LINES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(24);
        Ok((cols, rows))
    }

    pub fn poll_key(wait: Duration) -> Result<Option<Key>> {
        std::thread::sleep(wait);
        Ok(None)
    }
}

pub use platform::{poll_key, size, RawMode};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_escape_helpers_emit_expected_sequences() {
        let mut buf = Vec::new();
        enter_alt_screen(&mut buf).unwrap();
        move_to(&mut buf, 4, 2).unwrap();
        clear_all(&mut buf).unwrap();
        clear_line(&mut buf).unwrap();
        reset_color(&mut buf).unwrap();
        leave_alt_screen(&mut buf).unwrap();
        assert_eq!(
            String::from_utf8(buf).unwrap(),
            "\x1b[?1049h\x1b[?25l\x1b[3;5H\x1b[2J\x1b[2K\x1b[0m\x1b[0m\x1b[?25h\x1b[?1049l"
        );
    }

    #[cfg(unix)]
    #[test]
    fn unix_key_decoder_maps_control_arrows_and_ascii() {
        assert_eq!(platform::decode_key(&[0x1b]), Some(Key::Esc));
        assert_eq!(platform::decode_key(&[0x03]), Some(Key::CtrlC));
        assert_eq!(platform::decode_key(&[0x15]), Some(Key::CtrlU));
        assert_eq!(platform::decode_key(b"\r"), Some(Key::Enter));
        assert_eq!(platform::decode_key(&[0x7f]), Some(Key::Backspace));
        assert_eq!(platform::decode_key(b"\x1b[A"), Some(Key::Up));
        assert_eq!(platform::decode_key(b"\x1b[B"), Some(Key::Down));
        assert_eq!(platform::decode_key(b"\x1b[C"), Some(Key::Right));
        assert_eq!(platform::decode_key(b"\x1b[D"), Some(Key::Left));
        assert_eq!(platform::decode_key(b"q"), Some(Key::Char('q')));
    }
}
