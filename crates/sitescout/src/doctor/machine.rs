//! Looks at this machine.

use super::{Machine, Needs, VersionCommand};
use std::io::{self, Read};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const COMMAND_TIME: Duration = Duration::from_secs(10);
const PORT_TIME: Duration = Duration::from_millis(500);

impl Machine {
    /// Looks at this machine for the project of `dir`. Of all commands, only
    /// those that print the version of a tool are run.
    pub fn inspect(dir: impl AsRef<Path>, needs: &Needs) -> Self {
        let dir = dir.as_ref();
        let root = dir.join(&needs.root_dir);
        let mut machine = Self {
            paths: needs
                .paths
                .iter()
                .filter(|p| dir.join(p).exists())
                .cloned()
                .collect(),
            env_files: needs
                .env_files
                .iter()
                .filter_map(|p| {
                    let bytes = std::fs::read(dir.join(p)).ok()?;
                    Some((p.clone(), String::from_utf8_lossy(&bytes).into_owned()))
                })
                .collect(),
            variables: std::env::vars_os()
                .filter(|(_, value)| !value.is_empty())
                .filter_map(|(name, _)| name.into_string().ok())
                .collect(),
            ..Self::default()
        };
        std::thread::scope(|scope| {
            let versions: Vec<_> = needs
                .commands
                .iter()
                .map(|c| (&c.name, scope.spawn(|| version(c, &root))))
                .collect();
            let ports: Vec<_> = needs
                .ports
                .iter()
                .map(|p| (*p, scope.spawn(|| answers(*p))))
                .collect();
            for (name, found) in versions {
                if let Ok(Some(output)) = found.join() {
                    machine.versions.entry(name.clone()).or_insert(output);
                }
            }
            for (port, found) in ports {
                if found.join().unwrap_or(false) {
                    machine.ports.insert(port);
                }
            }
        });
        machine
    }
}

/// What a command prints, or nothing when it fails. `None`: it does not exist.
fn version(command: &VersionCommand, root: &Path) -> Option<String> {
    // Windows looks for programs in the current folder first, where the
    // project could have put its own.
    let folder = if command.in_project && !cfg!(windows) {
        root.to_path_buf()
    } else {
        std::env::temp_dir()
    };
    let mut run = if cfg!(windows) {
        // For npm and others, which are scripts there.
        let mut run = Command::new("cmd");
        run.args(["/D", "/C", &command.program]);
        run
    } else {
        Command::new(&command.program)
    };
    let started = run
        .args(&command.args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => return Some(String::new()),
    };
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < COMMAND_TIME => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Some(String::new());
            }
        }
    };
    // `cmd` says so when there is no such program.
    if cfg!(windows) && matches!(status.code(), Some(1 | 9009)) {
        return None;
    }
    let mut output = Vec::new();
    if status.success()
        && let Some(stdout) = child.stdout
    {
        let _ = stdout.take(4096).read_to_end(&mut output);
    }
    Some(String::from_utf8_lossy(&output).into_owned())
}

fn answers(port: u16) -> bool {
    let addresses = [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
    ];
    addresses
        .iter()
        .any(|a| TcpStream::connect_timeout(a, PORT_TIME).is_ok())
}
