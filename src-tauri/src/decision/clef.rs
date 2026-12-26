//! Optional, manager-owned local System One recipe. No client process or
//! client configuration is required. Never download or modify cached weights.
use crate::host;
use crate::profile::{Profile, Result, SparkMode};
use std::net::TcpListener;

pub const MODEL: &str = "Cloudflare/clef-flash";
pub const URL: &str = "http://127.0.0.1:8101";
const IMAGE: &str = "sha256:1c205a259e2e86e5ae4eea22f918d3de24b9cd60fccf8f59bd1ceb0b6b3943fa";
const SNAPSHOT: &str =
    "/cache/models--Cloudflare--clef-flash/snapshots/22b75507981345858dd152fbd9a6f8c0c4068b0a";
const OWNED: &str = "io.github.adrianweidig.eclipse-vllm.decision";
const CACHE: [&str; 2] = ["eclipse-vllm-hf-cache", "skydivelocal-pipeline-hf-cache"];

/// Retain service ownership independently of a client's active connection.
/// The owner check precedes the container ID, label and image check on stop.
#[derive(Clone, PartialEq)]
pub struct Owner {
    pub profile: String,
    distro: String,
}
impl Owner {
    pub fn from(p: &Profile) -> Result<Self> {
        Ok(Self {
            profile: p.id.clone(),
            distro: distro(p)?.to_owned(),
        })
    }
    pub fn matches(&self, p: &Profile) -> bool {
        p.id == self.profile && distro(p).ok() == Some(self.distro.as_str())
    }
}

fn distro(p: &Profile) -> Result<&str> {
    match p.spark_mode {
        Some(SparkMode::Supervisor) => Ok("Debian"),
        Some(SparkMode::Standalone) if crate::profile::atom(&p.target, 96) => Ok(&p.target),
        _ => Err("spark_profile".into()),
    }
}

fn docker(p: &Profile, args: &[&str], seconds: u64) -> Result<String> {
    if !cfg!(windows) {
        return Err("unsupported".into());
    }
    let mut command = host::system("wsl.exe");
    command
        .args([
            "--distribution",
            distro(p)?,
            "--exec",
            "docker",
            "--context",
            "default",
        ])
        .args(args);
    let (ok, raw) = host::bounded(command, Vec::new(), seconds)?;
    if !ok {
        return Err("docker".into());
    }
    String::from_utf8(raw)
        .map(|s| s.trim().to_owned())
        .map_err(|_| "protocol".into())
}

fn name(p: &Profile) -> String {
    format!("eclipse-clef-{}", p.id)
}
fn cid(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit())
}

fn identity(raw: &str, id: &str) -> Result<(String, bool)> {
    let fields: Vec<_> = raw.split('|').collect();
    if fields.len() != 4
        || !cid(fields[0])
        || fields[1] != id
        || fields[2] != IMAGE
        || !matches!(fields[3], "true" | "false")
    {
        return Err("not_owned".into());
    }
    Ok((fields[0].to_owned(), fields[3] == "true"))
}

fn owned(p: &Profile) -> Result<Option<(String, bool)>> {
    let n = name(p);
    let found = docker(
        p,
        &[
            "ps",
            "-a",
            "--no-trunc",
            "--filter",
            &format!("name=^/{n}$"),
            "--format",
            "{{.ID}}",
        ],
        9,
    )?;
    if found.is_empty() {
        return Ok(None);
    }
    if !cid(&found) {
        return Err("not_owned".into());
    }
    let fmt=format!("{{{{.Id}}}}|{{{{index .Config.Labels \"{OWNED}\"}}}}|{{{{.Image}}}}|{{{{.State.Running}}}}");
    let info = identity(
        &docker(
            p,
            &["inspect", "--type", "container", "--format", &fmt, &found],
            8,
        )?,
        &p.id,
    )?;
    if info.0 != found {
        return Err("not_owned".into());
    }
    Ok(Some(info))
}

fn budget(line: &str) -> Result<()> {
    let data: Vec<_> = line
        .split(',')
        .map(|n| n.trim().parse::<u64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| "spark_hardware")?;
    let [total, free, temp] = data.as_slice() else {
        return Err("spark_hardware".into());
    };
    if *total == 0
        || *total > 1024 * 1024
        || free > total
        || *temp >= 80
        || *free < (*total * 42).div_ceil(100) + 12288
    {
        return Err("decision_budget".into());
    }
    Ok(())
}

fn guard_gpu() -> Result<()> {
    let mut cmd = host::system("nvidia-smi.exe");
    cmd.args([
        "--query-gpu=memory.total,memory.free,temperature.gpu",
        "--format=csv,noheader,nounits",
        "--id=0",
    ]);
    let (ok, raw) = host::bounded(cmd, Vec::new(), 10)?;
    if !ok {
        return Err("spark_hardware".into());
    }
    budget(
        std::str::from_utf8(&raw)
            .map_err(|_| "spark_hardware")?
            .trim(),
    )
}

fn launch_args(id: &str, cache: &str) -> Vec<String> {
    let mount = format!("type=volume,source={cache},target=/cache,readonly");
    let label = format!("{OWNED}={id}");
    let container = format!("eclipse-clef-{id}");
    let jit = "type=volume,source=eclipse-clef-jit-1c205a259e2e,target=/jit";
    [
        "run",
        "--detach",
        "--pull",
        "never",
        "--restart=no",
        "--name",
        &container,
        "--label",
        &label,
        "--security-opt",
        "no-new-privileges",
        "--gpus",
        "all",
        "--network",
        "host",
        "--shm-size",
        "2g",
        "--mount",
        &mount,
        "--mount",
        jit,
        "--env",
        "HF_HUB_CACHE=/cache",
        "--env",
        "HF_HUB_OFFLINE=1",
        "--env",
        "FLASHINFER_WORKSPACE_BASE=/jit",
        "--env",
        "FLASHINFER_CACHE_DIR=/jit/.cache/flashinfer",
        "--entrypoint",
        "vllm",
        IMAGE,
        "serve",
        SNAPSHOT,
        "--served-model-name",
        MODEL,
        "--host",
        "127.0.0.1",
        "--port",
        "8101",
        "--dtype",
        "bfloat16",
        "--max-model-len",
        "8192",
        "--gpu-memory-utilization",
        "0.42",
        "--max-num-seqs",
        "16",
        "--max-num-batched-tokens",
        "8192",
        "--enforce-eager",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

pub fn preflight(p: &Profile) -> Result<&'static str> {
    if !cfg!(windows) {
        return Err("unsupported".into());
    }
    if owned(p)?.is_some_and(|(_, up)| up) {
        return Err("active".into());
    }
    TcpListener::bind("127.0.0.1:8101").map_err(|_| "spark_port")?;
    let image = docker(p, &["image", "inspect", "--format", "{{.Id}}", IMAGE], 10)
        .map_err(|_| "decision_cache")?;
    if image != IMAGE {
        return Err("decision_cache".into());
    }
    for cache in CACHE {
        if docker(p, &["volume", "inspect", "--format", "{{.Name}}", cache], 9).as_deref()
            != Ok(cache)
        {
            continue;
        }
        // Verify the exact offline snapshot before releasing an existing
        // service. The check container has neither network nor GPU access.
        let check = r#"import json,sys,pathlib
root=pathlib.Path(sys.argv[1])
shards=list(root.glob('*.safetensors'))
assert (root/'config.json').is_file() and shards and all(x.stat().st_size>1048576 for x in shards)
for index in root.glob('*.safetensors.index.json'):
    assert all((root/x).is_file() for x in json.loads(index.read_text())['weight_map'].values())
print('ok')"#;
        let mount = format!("type=volume,source={cache},target=/cache,readonly");
        let probe = docker(
            p,
            &[
                "run",
                "--rm",
                "--network",
                "none",
                "--pull",
                "never",
                "--read-only",
                "--security-opt",
                "no-new-privileges",
                "--mount",
                &mount,
                "--entrypoint",
                "python3",
                IMAGE,
                "-I",
                "-B",
                "-c",
                check,
                SNAPSHOT,
            ],
            30,
        );
        if probe.as_deref() == Ok("ok") {
            guard_gpu()?;
            return Ok(cache);
        }
    }
    Err("decision_cache".into())
}

pub fn start(p: &Profile, cache: &str) -> Result<()> {
    if !CACHE.contains(&cache) {
        return Err("decision_cache".into());
    }
    guard_gpu()?;
    if let Some((id, running)) = owned(p)? {
        if running {
            return Err("active".into());
        }
        docker(p, &["rm", &id], 12)?;
    }
    let args = launch_args(&p.id, cache);
    let argv: Vec<_> = args.iter().map(String::as_str).collect();
    let result = docker(p, &argv, 75)?;
    if !cid(&result) || owned(p)?.is_none_or(|(id, up)| !up || id != result) {
        return Err("spark_start".into());
    }
    Ok(())
}

pub fn running(p: &Profile) -> Result<bool> {
    Ok(owned(p)?.is_some_and(|(_, up)| up))
}

pub fn stop(p: &Profile) -> Result<()> {
    let Some((id, up)) = owned(p)? else {
        return Err("not_owned".into());
    };
    if up {
        docker(p, &["stop", "--time", "15", &id], 40)?;
    }
    docker(p, &["rm", &id], 15)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_ownership_and_memory_guard() {
        let id = "a".repeat(64);
        assert!(
            identity(&format!("{id}|profile|{IMAGE}|true"), "profile")
                .unwrap()
                .1
        );
        for raw in [
            format!("{id}|foreign|{IMAGE}|true"),
            format!("{id}|profile|other|true"),
            format!("name|profile|{IMAGE}|true"),
        ] {
            assert!(identity(&raw, "profile").is_err())
        }
        assert!(budget("98304, 69000, 57").is_ok());
        for v in [
            "98304, 46000, 57",
            "98304, 84000, 80",
            "unknown, 90000, 58",
            "0,0,0",
        ] {
            assert!(budget(v).is_err())
        }
    }
    #[test]
    fn local_only_offline_command() {
        let args = launch_args("test", CACHE[0]);
        for pair in [
            ["--host", "127.0.0.1"],
            ["--pull", "never"],
            ["--port", "8101"],
            ["--served-model-name", MODEL],
            ["serve", SNAPSHOT],
        ] {
            assert!(args.windows(2).any(|a| a == pair));
        }
        assert!(args.iter().any(|a| a.ends_with("target=/cache,readonly")));
        assert!(!args
            .iter()
            .any(|x| x == "--privileged" || x == "--trust-remote-code"));
    }
}
