//! The desktop's own emoji window: KDE Plasma's, or IBus's while its daemon runs (GNOME, and any
//! desktop with IBus input). Both put the emoji on the clipboard. A desktop that has its own key
//! for one (Plasma: Super+.) takes the press before the app sees it.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

type Program = &'static [&'static str];

const PLASMA: Program = &["plasma-emojier"];
const IBUS: Program = &["ibus", "emoji"];

fn programs(desktop: &str, ibus: bool) -> Vec<Program> {
    let plasma = desktop.split(':').any(|name| name == "KDE");
    [(plasma, PLASMA), (ibus, IBUS)]
        .into_iter()
        .filter_map(|(offered, program)| offered.then_some(program))
        .collect()
}

/// IBus writes a file for each display with the id of its daemon. The file stays after a crash, so
/// the process must still be the daemon.
fn ibus_runs(config: &Path, proc: &Path) -> bool {
    let Ok(files) = std::fs::read_dir(config.join("ibus/bus")) else {
        return false;
    };
    files
        .flatten()
        .filter_map(|f| std::fs::read_to_string(f.path()).ok())
        .filter_map(|text| {
            let pid = text
                .lines()
                .find_map(|l| l.strip_prefix("IBUS_DAEMON_PID="));
            pid?.trim().parse::<u32>().ok()
        })
        .any(|pid| {
            std::fs::read_to_string(proc.join(pid.to_string()).join("comm"))
                .is_ok_and(|name| name.trim() == "ibus-daemon")
        })
}

/// True when the program still runs after a moment, or ended well.
fn opened(child: &mut Child) -> bool {
    for _ in 0..10 {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    true
}

/// Runs the first program that opens; false when none does. It returns when the window closes.
fn run_first(programs: &[Program]) -> bool {
    for program in programs {
        let child = Command::new(program[0])
            .args(&program[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { continue };
        if opened(&mut child) {
            let _ = child.wait();
            return true;
        }
        let _ = child.wait();
    }
    false
}

pub fn run() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(Into::into)
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")));
    let ibus = config.is_some_and(|config| ibus_runs(&config, Path::new("/proc")));
    run_first(&programs(&desktop, ibus))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_with_no_emoji_window_gets_the_built_in_panel() {
        assert!(programs("ICEWM", false).is_empty());
        assert_eq!(programs("KDE", false), [PLASMA]);
        assert_eq!(programs("ubuntu:GNOME", true), [IBUS]);
        assert_eq!(programs("KDE", true), [PLASMA, IBUS]);
    }

    #[test]
    fn a_program_that_is_missing_or_fails_opens_nothing() {
        assert!(!run_first(&[]));
        assert!(!run_first(&[&["hyperbox-no-such-program"], &["false"]]));
        assert!(run_first(&[&["false"], &["true"]]));
    }

    #[test]
    fn ibus_runs_only_with_a_live_daemon() {
        let dir = tempfile::tempdir().unwrap();
        let (config, proc) = (dir.path().join("config"), dir.path().join("proc"));
        assert!(!ibus_runs(&config, &proc));
        std::fs::create_dir_all(config.join("ibus/bus")).unwrap();
        std::fs::create_dir_all(proc.join("42")).unwrap();
        let file = config.join("ibus/bus/machine-unix-0");
        std::fs::write(file, "# file\nIBUS_ADDRESS=unix:x\nIBUS_DAEMON_PID=42\n").unwrap();
        assert!(!ibus_runs(&config, &proc), "a stale file");
        std::fs::write(proc.join("42/comm"), "firefox\n").unwrap();
        assert!(!ibus_runs(&config, &proc), "another process has its id");
        std::fs::write(proc.join("42/comm"), "ibus-daemon\n").unwrap();
        assert!(ibus_runs(&config, &proc));
    }
}
