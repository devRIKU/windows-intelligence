use wi_daemon::platform::{HotkeyRegistrar, StubHotkeyRegistrar};
use wi_daemon::DaemonState;
use wi_protocol::default_hotkeys;
use wi_store::MemoryStore;

fn main() {
    let mut daemon = DaemonState::new(MemoryStore::new());
    let mut hotkeys = StubHotkeyRegistrar;
    daemon.hotkey_conflicts = hotkeys.register_global(&default_hotkeys());

    let state = daemon.control_center_state();
    println!(
        "wi-daemon Phase 0 skeleton initialized (status={:?}, local_only={}, hotkeys={})",
        state.status,
        daemon.policy.kill_switch().is_local_only(),
        default_hotkeys().len()
    );
}
