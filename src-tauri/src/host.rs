use crate::profile::{Kind, Profile, Result};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

const HELPER: &str = include_str!("../host.py");

pub fn system(bin: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let dir = std::path::PathBuf::from(
            std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
        )
        .join("System32");
        let mut cmd = Command::new(dir.join(bin));
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd
    }
    #[cfg(not(windows))]
    Command::new(bin)
}

pub fn bounded(mut cmd: Command, input: Vec<u8>, seconds: u64) -> Result<(bool, Vec<u8>)> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "missing")?;
    let mut stdin = child.stdin.take().ok_or("stdin")?;
    let stdout = child.stdout.take().ok_or("stdout")?;
    // A disconnected SSH or WSL process must never block the desktop thread.
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if stdout.take(262145).read_to_end(&mut buf).is_ok() {
            let _ = send.send(buf);
        }
    });
    let status = match child.wait_timeout(Duration::from_secs(seconds)) {
        Ok(Some(status)) => status,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timeout".into());
        }
    };
    let bytes = recv
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "timeout")?;
    if bytes.len() > 262144 {
        return Err("protocol".into());
    }
    Ok((status.success(), bytes))
}

fn command(p: &Profile) -> Result<Command> {
    let mut cmd = match p.transport() {
        Kind::Spark => return Err("spark_profile".into()),
        Kind::Endpoint => return Err("read_only".into()),
        Kind::Linux => system("/usr/bin/python3"),
        Kind::Wsl => {
            let mut c = system("wsl.exe");
            if !p.target.is_empty() {
                c.args(["--distribution", &p.target]);
            }
            c.args(["--exec", "/usr/bin/python3"]);
            c
        }
        Kind::Ssh => {
            let mut c = system(if cfg!(windows) {
                r"OpenSSH\ssh.exe"
            } else {
                "/usr/bin/ssh"
            });
            c.env("SSH_ASKPASS_REQUIRE", "never");
            c.args([
                "-T",
                "-o",
                "StrictHostKeyChecking=yes",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=7",
                "-o",
                "ForwardAgent=no",
                "-o",
                "ForwardX11=no",
                "-o",
                "ClearAllForwardings=yes",
                "-o",
                "PermitLocalCommand=no",
                "-o",
                "ControlPath=none",
                "-o",
                "RemoteCommand=none",
                "--",
                &p.target,
                "/usr/bin/python3",
            ]);
            c
        }
    };
    cmd.args(["-I", "-"]);
    Ok(cmd)
}

pub fn execute(p: &Profile, action: &str) -> Result<Value> {
    p.validate()?;
    if !matches!(
        action,
        "start" | "stop" | "restart" | "discover" | "probe" | "list"
    ) {
        return Err("invalid".into());
    }
    if action == "list" && p.controller.is_none() {
        return Err("invalid".into());
    }
    if action == "start" && p.controller.is_none() && p.model.is_empty() {
        return Err("model".into());
    }
    let cmd = command(p)?;
    // Only the fixed Python entry point reaches a remote shell. Pass validated
    // arguments as hex-encoded JSON on stdin, never as executable fragments.
    let mut data = json!(p);
    for field in ["name", "url", "target"] {
        data.as_object_mut().unwrap().remove(field);
    }
    let blob = json!({"action":action,"profile":data}).to_string();
    use std::fmt::Write as _;
    let mut input = String::from(HELPER);
    input.push_str("\nmain('");
    for byte in blob.as_bytes() {
        write!(input, "{byte:02x}").unwrap();
    }
    input.push_str("')\n");
    let limit = match action {
        "start" if p.controller.is_none() => 1850,
        "start" | "restart" | "stop" => 95,
        _ => 36,
    };
    let (ok, out) = bounded(cmd, input.into_bytes(), limit)?;
    if !ok {
        return Err(match p.transport() {
            Kind::Ssh => "ssh",
            Kind::Wsl => "wsl",
            _ => "host",
        }
        .into());
    }
    let result: Value = serde_json::from_slice(&out).map_err(|_| "protocol")?;
    if let Some(reason) = result["error"].as_str() {
        return Err(match reason {
            "invalid" | "cache" | "docker" | "not_owned" | "start" | "stop" | "busy"
            | "running" | "unsupported" | "service" | "permission" | "restart" => reason,
            _ => "protocol",
        }
        .into());
    }
    if !result.is_object() {
        return Err("protocol".into());
    }
    Ok(result)
}

pub fn targets() -> Value {
    let mut aliases: Vec<String> = Vec::new();
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let path = std::path::PathBuf::from(home).join(".ssh/config");
        if path.is_file() {
            if let Ok(file) = std::fs::File::open(path) {
                let mut text = String::new();
                let _ = file.take(131072).read_to_string(&mut text);
                for line in text.lines() {
                    let mut fields = line.split('#').next().unwrap_or("").split_whitespace();
                    if fields
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case("host"))
                    {
                        for alias in fields.filter(|s| crate::profile::atom(s, 128)) {
                            if aliases.len() < 128 {
                                aliases.push(alias.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    aliases.sort();
    aliases.dedup();
    let mut distros: Vec<String> = Vec::new();
    if cfg!(windows) {
        let mut cmd = system("wsl.exe");
        cmd.args(["--list", "--quiet"]);
        if let Ok((true, out)) = bounded(cmd, vec![], 8) {
            let names = if out.contains(&0) {
                String::from_utf16_lossy(
                    &out.as_chunks::<2>()
                        .0
                        .iter()
                        .copied()
                        .map(u16::from_le_bytes)
                        .collect::<Vec<_>>(),
                )
            } else {
                String::from_utf8_lossy(&out).into_owned()
            };
            distros = names
                .trim_start_matches('\u{feff}')
                .lines()
                .map(str::trim)
                .filter(|s| crate::profile::atom(s, 96) && !s.starts_with("docker-desktop"))
                .map(String::from)
                .collect();
        }
    }
    json!({"aliases":aliases,"distros":distros})
}
