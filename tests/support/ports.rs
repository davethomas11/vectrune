use std::{
    collections::HashSet,
    net::TcpListener,
    sync::{Mutex, OnceLock},
};

/// Allocate a distinct localhost port outside the OS ephemeral port ranges
/// (Linux 32768+, macOS/Windows 49152+) so parallel tests and short-lived
/// `127.0.0.1:0` sockets cannot collide before a spawned child binds its port.
pub fn next_free_port() -> u16 {
    static PORT_STATE: OnceLock<Mutex<(u16, HashSet<u16>)>> = OnceLock::new();
    const RANGE_START: u16 = 20_000;
    const RANGE_LEN: u16 = 12_000;

    let state = PORT_STATE.get_or_init(|| {
        let seed = ((std::process::id() as u16).wrapping_mul(137)) % RANGE_LEN;
        Mutex::new((seed, HashSet::new()))
    });
    let mut guard = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for _ in 0..RANGE_LEN {
        let offset = guard.0;
        guard.0 = (offset + 1) % RANGE_LEN;
        let candidate = RANGE_START + offset;
        if guard.1.contains(&candidate) {
            continue;
        }
        if TcpListener::bind(("127.0.0.1", candidate)).is_ok() {
            guard.1.insert(candidate);
            return candidate;
        }
    }
    panic!(
        "no free test port available in {RANGE_START}..{}",
        RANGE_START + RANGE_LEN
    );
}
