#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use wi_daemon::platform::{HotkeyRegistrar, StubHotkeyRegistrar};
use wi_daemon::DaemonState;
use wi_protocol::default_hotkeys;
use wi_store::MemoryStore;

fn print_smoke_summary() {
    let mut daemon = DaemonState::new(MemoryStore::new());
    let mut hotkeys = StubHotkeyRegistrar;
    daemon.hotkey_conflicts = hotkeys.register_global(&default_hotkeys());
    let state = daemon.control_center_state();
    println!(
        "windows-intelligence v{} ready (status={:?}, local_only={}, hotkeys={})",
        env!("CARGO_PKG_VERSION"),
        state.status,
        daemon.policy.kill_switch().is_local_only(),
        default_hotkeys().len()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke-test" || a == "--version") {
        print_smoke_summary();
        return;
    }

    #[cfg(windows)]
    {
        let start_hidden = args.iter().any(|a| a == "--background");
        let initial_file = args
            .windows(2)
            .find(|w| w[0] == "--summarize")
            .map(|w| w[1].clone());
        wi_daemon::windows_app::run(start_hidden, initial_file);
    }

    #[cfg(not(windows))]
    {
        print_smoke_summary();
    }
}
