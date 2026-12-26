//! Optional bridge to an already installed Windows supervisor. No discovery, service
//! creation or model wake-up. Addresses, credentials and commands never come from a URL.
use crate::profile::Result;
use reqwest::{
    blocking::{Client, Response},
    redirect::Policy,
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const CONTROL: &str = "http://127.0.0.1:8137";

/// Recheck the engine listener before offering the fixed ASUS auth reference.
/// A matching model name on another loopback process is insufficient.
pub(super) fn verify_decision_listener() -> Result<()> {
    let dir = home().ok_or("missing")?;
    platform::verify(&dir, 8002)?;
    if !plain(&dir.join(ENGINE_KEY), false) {
        return Err("spark_key".into());
    }
    Ok(())
}
const CHAT: &str = "http://127.0.0.1:8000/v1/chat/completions";
pub(super) const DECIDE: &str = "http://127.0.0.1:8002/v1/decide";
pub(super) const DECISION: &str = "nemotron-decision";
const MISTRAL: &str = "mistral-5-nano";
const CHECKPOINT: &str = "nvidia/NVIDIA-Nemotron-3.5-Decision-8B-NVFP4";
const JSON_LIMIT: usize = 512 * 1024;
const STREAM_LIMIT: u64 = 4 * 1024 * 1024;
const OPERATOR_KEY: &str = "secrets/operator.key";
const ENGINE_KEY: &str = "secrets/engine.key";

pub(crate) fn plain(path: &Path, directory: bool) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject junctions and other reparse points as well as symlinks.
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }
}

fn home() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ASUS-Qwen4");
    if !dir.is_absolute()
        || dir.to_string_lossy().starts_with(r"\\")
        || !["", "app", "app/runtime", "secrets", "venv", "venv/Scripts"]
            .iter()
            .all(|p| plain(&dir.join(p), true))
        || ![
            "app/supervisor.py",
            "app/control_server.py",
            "app/runtime/model_profiles.py",
            "venv/Scripts/pythonw.exe",
            OPERATOR_KEY,
            ENGINE_KEY,
        ]
        .iter()
        .all(|p| plain(&dir.join(p), false))
    {
        return None;
    }
    Some(dir)
}

pub fn installed() -> bool {
    home().is_some()
}

fn read_bytes(reader: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "protocol")?;
    if bytes.len() > max {
        return Err("protocol".into());
    }
    Ok(bytes)
}

fn read_local(path: &Path, max: usize) -> Result<Vec<u8>> {
    if !plain(path, false) {
        return Err("missing".into());
    }
    read_bytes(std::fs::File::open(path).map_err(|_| "missing")?, max)
}

fn secret(dir: &Path, name: &str) -> Result<String> {
    let data = read_local(&dir.join(name), 128)?;
    let value = std::str::from_utf8(&data).map_err(|_| "auth")?.trim();
    // The local service generates secrets.token_urlsafe(40).
    if value.len() != 54
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("auth".into());
    }
    Ok(value.to_owned())
}

fn bar_preferences(raw: &Value) -> Value {
    // Keep absent or malformed optional fields usable on first launch.
    let mut prefs = json!({"position":0.5,"screen":"","pinned":true,"transparency":10,
        "compact":true,"minimized":false,"hidden":[]});
    if raw["position"]
        .as_f64()
        .is_some_and(|x| (0.0..=1.0).contains(&x))
    {
        prefs["position"] = raw["position"].clone();
    }
    if raw["transparency"].as_u64().is_some_and(|n| n <= 75) {
        prefs["transparency"] = raw["transparency"].clone();
    }
    for k in ["pinned", "compact", "minimized"] {
        if raw[k].is_boolean() {
            prefs[k] = raw[k].clone();
        }
    }
    if let Some(screen) = raw["screen"]
        .as_str()
        .filter(|s| s.is_empty() || s.len() == 20 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        prefs["screen"] = json!(screen);
    }
    if let Some(hidden) = raw["hidden"].as_array() {
        prefs["hidden"] = Value::Array(
            ["qwen4", MISTRAL, DECISION, "vram", "shared", "ram"]
                .into_iter()
                .filter(|k| hidden.iter().any(|v| v == *k))
                .map(Value::from)
                .collect(),
        );
    }
    prefs
}

pub fn preferences() -> Value {
    home()
        .and_then(|d| read_local(&d.join("bar.json"), 8192).ok())
        .and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok())
        .map(|v| bar_preferences(&v))
        .unwrap_or_else(|| bar_preferences(&Value::Null))
}

// Keep the first item of each range in sync with the supervisor's default. A
// missing setting resets it to that default, including in an inactive preset.
fn ranges() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| {
        let qwen = json!({
            "context_window":[262144,8192,32768,65536,131072],
            "reasoning_effort":["auto","none","low","high","xhigh"],
            "ssd_offload":[false,true],"max_num_seqs":[16,8,4,1],"mtp":[3,2,1,0],
            "with_decision":[false,true]
        });
        let mut long = qwen.clone();
        long["context_window"] = json!([1048576]);
        long["mtp"] = json!([1, 0]);
        json!({
            "nvfp4-256k":qwen,"nvfp4":long,
            (MISTRAL):{
                "context_window":[262144,8192,32768,65536,131072,1048576],
                "reasoning_effort":["low","high","max"],"ssd_offload":[false,true],
                "vision":[true,false],"acceleration":["mtp3","eager"],
                "max_num_seqs":[0,1,2,4,8],"with_decision":[false,true]
            },
            (DECISION):{"precision":["nvfp4"],"ssd_offload":[false]}
        })
    })
}

fn settings(variant: &str, values: &Value, sparse: bool) -> Result<Value> {
    let schema = ranges()[variant].as_object().ok_or("invalid")?;
    let mut out = json!({});
    for (field, value) in values.as_object().ok_or("invalid")? {
        let options = schema
            .get(field)
            .and_then(Value::as_array)
            .ok_or("invalid")?;
        if !options.contains(value) {
            return Err("invalid".into());
        }
        if !sparse || value != &options[0] {
            out[field] = value.clone();
        }
    }
    Ok(out)
}

fn numeric(data: &Value, names: &[&str]) -> Value {
    let mut result = json!({});
    for &name in names {
        if data[name].as_f64().is_some_and(|n| n >= 0.0) {
            result[name] = data[name].clone();
        }
    }
    result
}

fn decision_ready(s: &Value) -> bool {
    let e = &s["engine"];
    if s["decision_ready"] != true
        || s["desired"] != "on"
        || s["ready"] != true
        || s["state"] != "ready"
    {
        return false;
    }
    if s["model"] == DECISION {
        s["quant"] == "nvfp4"
            && s["settings"]["precision"] == "nvfp4"
            && s["settings"]["ssd_offload"] == false
            && e["precision"] == "nvfp4"
            && e["checkpoint"] == CHECKPOINT
    } else {
        matches!(s["model"].as_str(), Some("qwen4" | MISTRAL))
            && s["chat_ready"] == true
            && s["settings"]["with_decision"] == true
            && e["decision_container"]
                .as_str()
                .is_some_and(|id| !id.is_empty())
            && e["decision_context"] == 8192
            && e["decision_precision"] == "nvfp4"
            && e["decision_checkpoint"] == CHECKPOINT
            && e["decision_ssd"] == false
    }
}

// Never forward free-form diagnostics, host/container identifiers, traces,
// paths or arbitrary nested JSON from the existing service to the webview.
fn status(raw: &Value) -> Result<Value> {
    let variant = raw["variant"].as_str().ok_or("protocol")?;
    let (model, quant, name) = match variant {
        "nvfp4" | "nvfp4-256k" => {
            let context = raw["context_window"].as_u64().ok_or("protocol")?;
            let label = if context == 1048576 {
                "1M".into()
            } else {
                format!("{}K", context / 1024)
            };
            ("qwen4", "nvfp4", format!("Qwen 4 FP4 · {label}"))
        }
        MISTRAL => (MISTRAL, "mxfp4", "Mistral 5 Nano".into()),
        DECISION => (DECISION, "nvfp4", "Nemotron Decision".into()),
        _ => return Err("protocol".into()),
    };
    if raw["model"] != model
        || raw["quant"] != quant
        || !matches!(raw["desired"].as_str(), Some("on" | "off"))
        || !matches!(raw["profile"].as_str(), Some("gaming" | "normal"))
        || !matches!(
            raw["state"].as_str(),
            Some(
                "off"
                    | "starting"
                    | "checking"
                    | "stopping"
                    | "ready"
                    | "failed"
                    | "battery"
                    | "maintenance"
                    | "gaming"
            )
        )
        || !raw["ready"].is_boolean()
    {
        return Err("protocol".into());
    }
    let mut out = numeric(
        raw,
        &[
            "phase_seconds",
            "context_window",
            "active",
            "queued",
            "cache_usage",
            "free_system_gib",
            "concurrency_limit",
            "metrics_at",
        ],
    );
    for key in ["desired", "state", "profile", "model", "variant", "quant"] {
        out[key] = raw[key].clone();
    }
    for key in ["ac_power", "keep_display", "already_selected"] {
        if raw[key].is_boolean() {
            out[key] = raw[key].clone();
        }
    }
    let ready = raw["ready"] == true && raw["state"] == "ready" && raw["desired"] == "on";
    out["ready"] = json!(ready);
    // Some controllers deliberately latch a regular Docker exit until the
    // user requests a retry. Only forward the classification, never the log.
    if raw["state"] == "failed"
        && raw["detail"]
            .as_str()
            .is_some_and(|s| s.ends_with("Container exited, exit 0, OOMKilled=False"))
    {
        out["clean_exit"] = json!(true);
    }
    if model == MISTRAL
        && raw["state"] == "starting"
        && raw["detail"] == "Mistral wartet auf freien Speicher für den lokalen Bilddienst."
    {
        out["waiting_for_vision"] = json!(true);
    }
    out["chat_ready"] = json!(ready && model != DECISION && raw["chat_ready"] == true);
    out["decision_ready"] = json!(decision_ready(raw));
    out["model_name"] = json!(name);
    if matches!(raw["qwen_variant"].as_str(), Some("nvfp4" | "nvfp4-256k")) {
        out["qwen_variant"] = raw["qwen_variant"].clone();
    }
    if matches!(
        raw["reasoning_effort"].as_str(),
        Some("none" | "low" | "high" | "xhigh" | "max")
    ) {
        out["reasoning_effort"] = raw["reasoning_effort"].clone();
    }
    out["settings"] = settings(variant, &raw["settings"], false).map_err(|_| "protocol")?;
    out["model_options"] = json!({});
    for key in ["nvfp4", "nvfp4-256k", MISTRAL, DECISION] {
        if let Some(saved) = raw["model_options"].get(key) {
            out["model_options"][key] = settings(key, saved, true).map_err(|_| "protocol")?;
        }
    }
    if let Some(items) = raw["capabilities"].as_array() {
        out["capabilities"] = Value::Array(
            ["chat", "tools", "vision", "video", "decision"]
                .into_iter()
                .filter(|k| items.iter().any(|v| v == *k))
                .map(Value::from)
                .collect(),
        );
    }
    out["gpu_segments"] = numeric(
        &raw["gpu_segments"],
        &[
            "dedicated_bytes",
            "dedicated_used_bytes",
            "shared_bytes",
            "shared_used_bytes",
            "committed_bytes",
        ],
    );
    for key in ["vllm", "decision_metrics"] {
        out[key] = numeric(
            &raw[key],
            &["running", "waiting", "cache", "completed", "preemptions"],
        );
    }
    let e = &raw["engine"];
    out["engine"] = numeric(
        e,
        &[
            "max_model_len",
            "api_max_model_len",
            "max_num_seqs",
            "gpu_memory_utilization",
            "mtp",
            "gpu_total_bytes",
            "gpu_free_bytes",
            "wddm_accounted_bytes",
            "cuda_context_free_bytes",
            "gpu_dedicated_free_bytes",
            "max_num_batched_tokens",
            "startup_ms",
            "load_ms",
            "warmup_ms",
            "decision_context",
            "decision_max_seqs",
        ],
    );
    for key in [
        "vision",
        "ssd_offload",
        "decision_ssd",
        "flashinfer_autotune",
        "prompt_tokens_details",
    ] {
        if e[key].is_boolean() {
            out["engine"][key] = e[key].clone();
        }
    }
    for key in ["precision", "decision_precision"] {
        if e[key] == "nvfp4" {
            out["engine"][key] = e[key].clone();
        }
    }
    if let Some(time) = raw["last_inference"].as_str().filter(|t| {
        t.len() <= 32
            && t.bytes()
                .all(|b| b.is_ascii_digit() || b"-:+.TZ".contains(&b))
    }) {
        out["last_inference"] = json!(time);
    }
    Ok(out)
}

fn operator(req: &Value, current: &Value) -> Result<(&'static str, Option<Value>)> {
    let action = req["action"].as_str().ok_or("invalid")?;
    let verb = match action {
        "stop" => "off",
        "normal" => "normal",
        "gaming" => "gaming",
        "toggle-display" => "toggle-display",
        "start" | "save" => {
            let start = action == "start";
            if start && current["profile"] == "gaming" {
                return Err("gaming".into());
            }
            let variant = req["variant"].as_str().ok_or("invalid")?;
            let quick = match variant {
                "nvfp4" => "start-nvfp4",
                "nvfp4-256k" => "start-nvfp4-256k",
                MISTRAL => "start-mistral",
                DECISION => "start-decision",
                _ => return Err("invalid".into()),
            };
            // An empty settings object resets defaults. A missing one must
            // use the existing quick command to preserve personal settings.
            if start && req["settings"].is_null() {
                return Ok((quick, None));
            }
            let values = settings(variant, &req["settings"], false)?;
            if !start && current["desired"] == "on" && current["variant"] == variant {
                // The old configure endpoint *can* restart a running service
                // even with start:false. Only reasoning is request-local.
                let launch = |values: &Value| -> Result<Value> {
                    let mut opts = settings(variant, values, true)?;
                    opts.as_object_mut()
                        .ok_or("invalid")?
                        .remove("reasoning_effort");
                    Ok(opts)
                };
                if current["profile"] == "gaming"
                    || launch(&current["settings"])? != launch(&values)?
                {
                    return Err("active".into());
                }
            }
            return Ok((
                "configure",
                Some(json!({
                    "variant":variant,"settings":values,"start":start
                })),
            ));
        }
        _ => return Err("invalid".into()),
    };
    Ok((verb, None))
}

fn checked(res: reqwest::Result<Response>) -> Result<Response> {
    let res = res.map_err(|e| if e.is_timeout() { "timeout" } else { "network" })?;
    match res.status().as_u16() {
        200 => Ok(res),
        401 | 403 => Err("auth".into()),
        400 | 413 | 422 => Err("invalid".into()),
        408 | 429 | 500..=599 => Err("not_ready".into()),
        _ => Err("protocol".into()),
    }
}

fn read_json(reader: impl Read) -> Result<Value> {
    serde_json::from_slice(&read_bytes(reader, JSON_LIMIT)?).map_err(|_| "protocol".into())
}

fn trial_payload(req: &Value, current: &Value) -> Result<Value> {
    let t = &req["trial"];
    let question = t["question"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("invalid")?;
    let context = match &t["context"] {
        Value::Null => "",
        Value::String(s) => s.as_str(),
        _ => return Err("invalid".into()),
    };
    let kind = t["kind"].as_str().ok_or("invalid")?;
    let variant = req["variant"].as_str().ok_or("invalid")?;
    if kind == "chat" {
        if current["chat_ready"] != true
            || current["variant"] != variant
            || !matches!(current["model"].as_str(), Some("qwen4" | MISTRAL))
        {
            return Err("not_ready".into());
        }
        let max_tokens = match t.get("max_tokens") {
            None | Some(Value::Null) => 1024,
            Some(n) => n
                .as_u64()
                .filter(|n| (1..=8192).contains(n))
                .ok_or("invalid")?,
        };
        let prompt = if context.is_empty() {
            question.to_owned()
        } else {
            format!("{context}\n\n{question}")
        };
        let mut data = json!({
            "model": current["model"],
            "messages":[{"role":"user","content":prompt}],
            "max_tokens":max_tokens, "stream":true, "stream_options":{"include_usage":true}
        });
        if current["model"] == MISTRAL {
            data["reasoning_effort"] = current["reasoning_effort"].clone();
            data["temperature"] = json!(1.0);
            data["top_p"] = json!(1.0);
            data["min_p"] = json!(0.005);
        } else {
            // The local quick test uses low effort for an automatic Qwen preset.
            data["reasoning_effort"] = match current["settings"]["reasoning_effort"].as_str() {
                Some("auto") | None => json!("low"),
                Some(value) => json!(value),
            };
        }
        return Ok(data);
    }
    if variant != DECISION || !matches!(kind, "choice" | "noul" | "score") {
        return Err("invalid".into());
    }
    if current["decision_ready"] != true {
        return Err("not_ready".into());
    }
    let supplied = t["options"].as_array().ok_or("invalid")?;
    if !(2..=256).contains(&supplied.len()) || (kind == "noul" && supplied.len() != 2) {
        return Err("invalid".into());
    }
    let mut options = Vec::new();
    for item in supplied {
        let text = item
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("invalid")?;
        if options.contains(&text) {
            return Err("invalid".into());
        }
        options.push(text);
    }
    Ok(json!({"context":context,"question":question,"options":options,"type":kind}))
}

fn milliseconds(start: Instant) -> f64 {
    (start.elapsed().as_secs_f64() * 10000.0).round() / 10.0
}

fn read_decision(raw: &Value, payload: &Value, start: Instant) -> Result<Value> {
    let options = payload["options"].as_array().ok_or("invalid")?;
    let index = raw["choice_index"]
        .as_u64()
        .filter(|i| *i < options.len() as u64)
        .ok_or("protocol")? as usize;
    let weights = raw["probabilities"].as_array().ok_or("protocol")?;
    if raw["model"] != DECISION
        || raw["checkpoint"] != CHECKPOINT
        || raw
            .get("type")
            .map_or(payload["type"] != "choice", |t| *t != payload["type"])
        || options[index] != raw["choice"]
        || weights.len() != options.len()
    {
        return Err("protocol".into());
    }
    let best = weights[index].as_f64().ok_or("protocol")?;
    let (mut sum, mut score) = (0.0, 0.0);
    for (i, n) in weights.iter().enumerate() {
        let p = n
            .as_f64()
            .filter(|p| (0.0..=1.0).contains(p) && *p <= best)
            .ok_or("protocol")?;
        sum += p;
        score += i as f64 * p;
    }
    if (sum - 1.0).abs() > 0.001 {
        return Err("protocol".into());
    }
    let mut out = numeric(raw, &["input_tokens", "duration_ms", "confidence"]);
    if payload["type"] == "score" {
        let reported = raw["score"]
            .as_f64()
            .filter(|s| (score - s).abs() <= 0.001)
            .ok_or("protocol")?;
        out["score"] = json!(reported);
    } else if payload["type"] == "noul" {
        out["probability_true"] = weights[1].clone();
    }
    out["type"] = payload["type"].clone();
    out["model"] = json!(DECISION);
    out["choice_index"] = json!(index);
    out["choice"] = options[index].clone();
    out["probabilities"] = raw["probabilities"].clone();
    out["elapsed_ms"] = json!(milliseconds(start));
    Ok(out)
}

fn read_chat(reader: impl Read, model: &str, start: Instant, emit: &dyn Fn(&str)) -> Result<Value> {
    let mut input = BufReader::new(reader.take(STREAM_LIMIT + 1));
    let mut line = String::new();
    let mut text = String::new();
    let mut first = None;
    let mut usage = json!({});
    let mut finish = Value::Null;
    let mut bytes = 0;
    let mut sent = 0;
    let mut updated = start;
    loop {
        line.clear();
        let size = input.read_line(&mut line).map_err(|_| "protocol")?;
        bytes += size as u64;
        if size == 0 || bytes > STREAM_LIMIT {
            return Err("protocol".into());
        }
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            break;
        }
        let event: Value = serde_json::from_str(data).map_err(|_| "protocol")?;
        if !event["error"].is_null() || event.get("model").is_some_and(|s| s != model) {
            return Err("protocol".into());
        }
        if event["usage"].is_object() {
            usage = numeric(
                &event["usage"],
                &["prompt_tokens", "completion_tokens", "total_tokens"],
            );
        }
        let choice = &event["choices"][0];
        if matches!(
            choice["finish_reason"].as_str(),
            Some("stop" | "length" | "tool_calls" | "content_filter")
        ) {
            finish = choice["finish_reason"].clone();
        }
        if let Some(part) = choice["delta"]["content"].as_str() {
            // Skip role headers, hidden reasoning, and whitespace for TTFT.
            if first.is_none() && !part.trim().is_empty() {
                first = Some(milliseconds(start));
            }
            text.push_str(part);
            if text.len() > sent
                && first.is_some()
                && (sent == 0 || updated.elapsed() >= Duration::from_millis(70))
            {
                emit(&text[sent..]);
                sent = text.len();
                updated = Instant::now();
            }
        }
    }
    let ttft = first.ok_or("no_text")?;
    let elapsed = milliseconds(start);
    if sent < text.len() {
        emit(&text[sent..]);
    }
    Ok(
        json!({"model":model,"text":text,"ttft_ms":ttft,"elapsed_ms":elapsed,
        "usage":usage,"finish_reason":finish}),
    )
}

fn trial(
    client: &Client,
    dir: &Path,
    req: &Value,
    current: &Value,
    emit: &dyn Fn(&str),
) -> Result<Value> {
    let payload = trial_payload(req, current)?;
    let body = serde_json::to_vec(&payload).map_err(|_| "invalid")?;
    if body.len() > JSON_LIMIT {
        return Err("invalid".into());
    }
    let chat = req["trial"]["kind"] == "chat";
    let (url, port, seconds) = if chat {
        (CHAT, 8000, 240)
    } else {
        (DECIDE, 8002, 120)
    };
    platform::verify(dir, port)?;
    let request = client
        .post(url)
        .timeout(Duration::from_secs(seconds))
        .header("Content-Type", "application/json")
        .bearer_auth(secret(dir, ENGINE_KEY)?)
        .body(body);
    let start = Instant::now();
    let response = checked(request.send())?;
    if chat {
        read_chat(
            response,
            current["model"].as_str().ok_or("protocol")?,
            start,
            emit,
        )
    } else {
        read_decision(&read_json(response)?, &payload, start)
    }
}

pub fn execute(req: &Value, emit: &dyn Fn(&str)) -> Result<Value> {
    static MUTATION: Mutex<()> = Mutex::new(());
    let action = req["action"].as_str().ok_or("invalid")?;
    let _guard = match action {
        "probe" | "info" | "trial" | "open-web" | "copy-key" => None,
        "start" | "save" | "stop" | "gaming" | "normal" | "toggle-display" => {
            Some(MUTATION.try_lock().map_err(|_| "active")?)
        }
        _ => return Err("invalid".into()),
    };
    let dir = home().ok_or("missing")?;
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "network")?;
    let response = checked(client.get(format!("{CONTROL}/healthz")).send())?;
    let current = status(&read_json(response)?)?;
    platform::verify(&dir, 8137)?;
    match action {
        "probe" | "info" => Ok(current),
        "trial" => trial(&client, &dir, req, &current, emit),
        "open-web" if current["chat_ready"] != true => Err("not_ready".into()),
        "open-web" => {
            platform::verify(&dir, 8000)?;
            platform::open_web()
        }
        // Only the native clipboard handler may consume this result.
        "copy-key" => {
            // Both engines use the same local inference key. The operator
            // key never leaves authenticated control requests.
            let port = if current["chat_ready"] == true {
                8000
            } else if current["decision_ready"] == true {
                8002
            } else {
                return Err("not_ready".into());
            };
            platform::verify(&dir, port)?;
            Ok(json!({"key":secret(&dir,ENGINE_KEY)?}))
        }
        _ => {
            let (command, data) = operator(req, &current)?;
            let mut request = client
                .post(format!("{CONTROL}/operator/{command}"))
                .bearer_auth(secret(&dir, OPERATOR_KEY)?);
            if let Some(body) = data {
                request = request
                    .header("Content-Type", "application/json")
                    .body(serde_json::to_vec(&body).map_err(|_| "invalid")?);
            }
            status(&read_json(checked(request.send())?)?)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub fn verify(_: &Path, _: u16) -> Result<()> {
        Err("missing".into())
    }
    pub fn open_web() -> Result<Value> {
        Err("missing".into())
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::ptr::{null, null_mut};

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(
            table: *mut c_void,
            len: *mut u32,
            sort: i32,
            family: u32,
            kind: i32,
            reserved: u32,
        ) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> RawHandle;
        fn GetCurrentProcess() -> RawHandle;
        fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
        fn QueryFullProcessImageNameW(
            process: RawHandle,
            flags: u32,
            name: *mut u16,
            len: *mut u32,
        ) -> i32;
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: RawHandle, access: u32, token: *mut RawHandle) -> i32;
        fn GetTokenInformation(
            token: RawHandle,
            class: i32,
            buffer: *mut c_void,
            len: u32,
            used: *mut u32,
        ) -> i32;
        fn EqualSid(a: *const c_void, b: *const c_void) -> i32;
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(
            process: RawHandle,
            class: i32,
            buffer: *mut c_void,
            len: u32,
            used: *mut u32,
        ) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            parent: RawHandle,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }

    fn listener(port: u16) -> Option<u32> {
        // MIB_TCPTABLE_OWNER_PID contains one count and six DWORDs per
        // IPv4 row. Restrict to a unique loopback listener. No wildcard bind.
        let mut table = vec![0u32; 4096];
        let mut size = (table.len() * 4) as u32;
        // SAFETY: the OS writes at most size bytes into this aligned buffer.
        let code = unsafe { GetExtendedTcpTable(table.as_mut_ptr().cast(), &mut size, 0, 2, 3, 0) };
        if code != 0 {
            return None;
        }
        let mut rows = table
            .get(1..1 + table[0] as usize * 6)?
            .as_chunks::<6>()
            .0
            .iter()
            .filter(|r| {
                r[1] == u32::from_ne_bytes([127, 0, 0, 1]) && u16::from_be(r[2] as u16) == port
            });
        let pid = rows.next()?[5];
        (rows.next().is_none() && pid != 0).then_some(pid)
    }

    fn session(pid: u32) -> Option<u32> {
        let mut value = 0;
        // SAFETY: the function receives one writable DWORD.
        (unsafe { ProcessIdToSessionId(pid, &mut value) } != 0).then_some(value)
    }

    fn user(process: RawHandle) -> Option<Vec<usize>> {
        let mut token = null_mut();
        let mut data = vec![0usize; 64];
        let mut used = 0;
        // SAFETY: TOKEN_QUERY, TokenUser. TOKEN_USER and its SID stay in
        // the same owned heap allocation until after EqualSid returns.
        unsafe {
            if OpenProcessToken(process, 8, &mut token) == 0 {
                return None;
            }
            let token = OwnedHandle::from_raw_handle(token);
            let ok = GetTokenInformation(
                token.as_raw_handle(),
                1,
                data.as_mut_ptr().cast(),
                std::mem::size_of_val(data.as_slice()) as u32,
                &mut used,
            );
            (ok != 0 && data[0] != 0).then_some(data)
        }
    }

    fn command_line(process: RawHandle) -> Option<String> {
        // A venv launcher spawns the base Python executable. Verify the
        // launcher AND exact script, not simply the interpreter's filename.
        let mut data = vec![0usize; 2048];
        let capacity = std::mem::size_of_val(data.as_slice());
        let mut used = 0;
        // SAFETY: ProcessCommandLineInformation returns a UNICODE_STRING
        // followed by UTF-16 data. Validate its byte range within this
        // buffer before reading; never dereference an external pointer.
        let status = unsafe {
            NtQueryInformationProcess(
                process,
                60,
                data.as_mut_ptr().cast(),
                capacity as u32,
                &mut used,
            )
        };
        let count = data[0] as u16 as usize;
        let offset = data[1].checked_sub(data.as_ptr() as usize)?;
        if status != 0
            || count == 0
            || !count.is_multiple_of(2)
            || !offset.is_multiple_of(2)
            || offset < 2 * size_of::<usize>()
            || offset.checked_add(count)? > (used as usize).min(capacity)
        {
            return None;
        }
        // SAFETY: offset is aligned, and the complete read stays in data.
        let text = unsafe {
            std::slice::from_raw_parts(data.as_ptr().cast::<u16>().add(offset / 2), count / 2)
        };
        String::from_utf16(text).ok()
    }

    fn trusted(dir: &Path, port: u16) -> Option<()> {
        let pid = listener(port)?;
        if session(pid)? != session(std::process::id())? {
            return None;
        }
        // SAFETY: PROCESS_QUERY_LIMITED_INFORMATION. A successful OpenProcess
        // yields a new owned handle, closed on every return path.
        let handle = unsafe { OpenProcess(0x1000, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
        let process = owned.as_raw_handle();
        let theirs = user(process)?;
        let ours = user(unsafe { GetCurrentProcess() })?;
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        // SAFETY: both SID buffers are live and path has room for len WCHARs.
        unsafe {
            if EqualSid(ours[0] as *const _, theirs[0] as *const _) == 0
                || QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) == 0
            {
                return None;
            }
        }
        let image = String::from_utf16(path.get(..len as usize)?).ok()?;
        let matched = match port {
            8137 => {
                let script = dir.join(r"app\supervisor.py");
                let launcher = dir.join(r"venv\Scripts\pythonw.exe");
                let expected = format!("{} {}", launcher.display(), script.display());
                image.to_ascii_lowercase().ends_with(r"\pythonw.exe")
                    && command_line(process)?
                        .trim()
                        .replace('"', "")
                        .replace('/', "\\")
                        .eq_ignore_ascii_case(&expected)
            }
            8000 | 8002 => {
                let relay =
                    PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"WSL\wslrelay.exe");
                image.eq_ignore_ascii_case(&relay.to_string_lossy())
            }
            _ => false,
        };
        (matched && listener(port)? == pid).then_some(())
    }

    pub fn verify(dir: &Path, port: u16) -> Result<()> {
        if trusted(dir, port).is_some() {
            Ok(())
        } else if listener(port).is_none() {
            // WSL can drop the relay before the next supervisor health report.
            Err("not_ready".into())
        } else {
            Err("auth".into())
        }
    }

    pub fn open_web() -> Result<Value> {
        let url: Vec<u16> = format!("{CONTROL}/\0").encode_utf16().collect();
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        // SAFETY: only static, NUL-terminated values and no extra parameters.
        let result =
            unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), url.as_ptr(), null(), null(), 1) };
        if result <= 32 {
            return Err("display".into());
        }
        Ok(json!({"opened":true}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    #[ignore = "Two synthetic inference requests against an already-running local pair; never starts a model"]
    fn installed_pair_trials() {
        let current = execute(&json!({"action":"probe"}), &|_| {}).unwrap();
        assert_eq!(current["chat_ready"], true);
        assert_eq!(current["decision_ready"], true);
        assert_eq!(current["queued"].as_f64().unwrap_or_default(), 0.0);
        let decision=execute(&json!({"action":"trial","variant":DECISION,"trial":{
            "kind":"choice","context":"The meeting is on Tuesday.","question":"On which day is the meeting?",
            "options":["Monday","Tuesday"]}}),&|_|{}).unwrap();
        assert_eq!(decision["choice_index"], 1);
        println!("Decision total {} ms", decision["elapsed_ms"]);
        let stream = RefCell::new(String::new());
        let chat = execute(
            &json!({"action":"trial","variant":current["variant"],"trial":{
            "kind":"chat","question":"Reply with the single word OK.","max_tokens":384}}),
            &|part| stream.borrow_mut().push_str(part),
        )
        .unwrap();
        let visible = stream.into_inner();
        assert!(!visible.trim().is_empty());
        assert_eq!(chat["text"], visible);
        assert!(chat["ttft_ms"].as_f64().unwrap() <= chat["elapsed_ms"].as_f64().unwrap());
        println!(
            "{} first visible {} ms, total {} ms",
            chat["model"], chat["ttft_ms"], chat["elapsed_ms"]
        );
    }

    fn fixture() -> Value {
        json!({
            "state":"ready","desired":"on","profile":"normal","ready":true,"chat_ready":true,
            "model":"qwen4","variant":"nvfp4-256k","quant":"nvfp4","context_window":262144,
            "settings":{"context_window":262144,"reasoning_effort":"auto","mtp":3,
                "max_num_seqs":16,"ssd_offload":false,"with_decision":true},
            "model_options":{"nvfp4-256k":{"with_decision":true}},
            "decision_ready":true,"engine":{"decision_context":8192,"decision_ssd":false,
                "decision_container":"fixture","decision_precision":"nvfp4","decision_checkpoint":CHECKPOINT}
        })
    }

    #[test]
    #[ignore = "requires an existing Windows supervisor; one unauthenticated health read only"]
    fn installed_supervisor_health() {
        let dir = home().expect("installation markers");
        let result = execute(&json!({"action":"probe"}), &|_| panic!("unexpected stream"))
            .expect("local supervisor health and identity");
        assert!(result["model_options"].is_object() && result["settings"].is_object());
        assert!(result["ready"].is_boolean() && result["keep_display"].is_boolean());
        assert!(result["chat_ready"].is_boolean() && result["decision_ready"].is_boolean());
        assert!(result["active"].is_number() && result["queued"].is_number());
        assert!(result.get("key").is_none() && result.get("hermes_traces").is_none());
        let variant = result["variant"].as_str().expect("profile identity");
        if result["profile"] == "normal" {
            let retained = settings(variant, &result["settings"], true).expect("known settings");
            let saved = result["model_options"]
                .get(variant)
                .cloned()
                .unwrap_or_else(|| json!({}));
            assert!(
                retained == saved,
                "saved settings do not match selected preset"
            );
        }
        if result["chat_ready"] == true {
            platform::verify(&dir, 8000).expect("local chat listener");
        }
        if result["decision_ready"] == true {
            platform::verify(&dir, 8002).expect("local Decision listener");
        }
        let prefs = preferences();
        assert!(prefs["hidden"].is_array() && prefs["pinned"].is_boolean());
    }

    #[test]
    fn clean_exit_is_distinct_from_an_oom_and_redacts_logs() {
        let mut raw = fixture();
        raw["state"] = json!("failed");
        raw["ready"] = json!(false);
        raw["detail"] = json!("private. Container exited, exit 0, OOMKilled=False");
        let output = status(&raw).unwrap();
        assert_eq!(output["clean_exit"], true);
        assert!(!output.to_string().contains("private"));
        raw["detail"] = json!("Container exited, exit 137, OOMKilled=True");
        assert!(status(&raw).unwrap().get("clean_exit").is_none());
    }

    #[test]
    fn legacy_bar_and_status_drop_unrecognised_values() {
        let prefs = bar_preferences(
            &json!({"position":0.65,"hidden":["shared","unknown","shared"],
            "screen":"private","pinned":false,"file":"private","transparency":99}),
        );
        assert_eq!(
            prefs,
            json!({"position":0.65,"hidden":["shared"],"pinned":false,"screen":"",
                "transparency":10,"compact":true,"minimized":false})
        );
        let mut raw = fixture();
        raw["detail"] = json!("private");
        raw["engine"]["image"] = json!("private");
        raw["gpu_segments"] = json!({"dedicated_bytes":123,"committed_bytes":"private"});
        raw["capabilities"] = json!(["vision", "private", "chat"]);
        raw["hermes_traces"] = json!({"trace":"private"});
        let out = status(&raw).unwrap();
        assert_eq!(out["gpu_segments"], json!({"dedicated_bytes":123}));
        assert_eq!(out["capabilities"], json!(["chat", "vision"]));
        assert!(!out.to_string().contains("private"));
        assert!(read_bytes(&[1, 2, 3][..], 2).is_err());
    }

    #[test]
    fn quick_commands_preserve_options_and_save_never_switches_a_live_model() {
        let current = status(&fixture()).unwrap();
        for (variant, expected) in [
            ("nvfp4-256k", "start-nvfp4-256k"),
            ("nvfp4", "start-nvfp4"),
            (MISTRAL, "start-mistral"),
            (DECISION, "start-decision"),
        ] {
            let req = json!({"action":"start","variant":variant,"settings":null});
            assert_eq!(operator(&req, &current).unwrap(), (expected, None));
        }
        let mut req = json!({"action":"save","variant":"nvfp4-256k","settings":{}});
        assert_eq!(operator(&req, &current).unwrap_err(), "active");
        req["settings"] = json!({"with_decision":true,"reasoning_effort":"high"});
        let (op, body) = operator(&req, &current).unwrap();
        assert_eq!(op, "configure");
        assert_eq!(body.unwrap()["start"], false);
        req["variant"] = json!(MISTRAL);
        req["settings"] = json!({"acceleration":"mtp3","vision":false,"ssd_offload":true});
        assert_eq!(operator(&req, &current).unwrap().1.unwrap()["start"], false);
        assert!(operator(&json!({"action":"reload"}), &current).is_err());
        assert_eq!(
            operator(&json!({"action":"stop"}), &current).unwrap(),
            ("off", None)
        );
    }

    #[test]
    fn settings_are_typed_and_bounded_for_each_profile() {
        for (variant, invalid) in [
            ("nvfp4", json!({"mtp":3})),
            ("nvfp4-256k", json!({"context_window":1048576})),
            ("nvfp4-256k", json!({"with_decision":1})),
            (MISTRAL, json!({"max_num_seqs":16})),
            (MISTRAL, json!({"vision":"true"})),
            (DECISION, json!({"precision":"bf16"})),
            (DECISION, json!({"ssd_offload":true})),
            (DECISION, json!({"flags":"custom"})),
        ] {
            assert!(settings(variant, &invalid, false).is_err());
        }
        assert_eq!(
            settings(
                DECISION,
                &json!({"precision":"nvfp4","ssd_offload":false}),
                true
            )
            .unwrap(),
            json!({})
        );
    }

    #[test]
    fn decision_requires_verified_fp4_and_checks_the_answer() {
        let mut raw = fixture();
        let mut req = json!({"variant":DECISION,"trial":{"kind":"score","context":"",
            "question":"Test","options":["A"," B "]}});
        let payload = trial_payload(&req, &status(&raw).unwrap()).unwrap();
        assert_eq!(payload["options"], json!(["A", "B"]));
        let mut result = json!({"model":DECISION,"checkpoint":CHECKPOINT,"type":"score","choice":"B",
            "choice_index":1,"probabilities":[0.2,0.8],"score":0.8,"unknown":"private"});
        let out = read_decision(&result, &payload, Instant::now()).unwrap();
        assert_eq!(out["score"], 0.8);
        assert!(out.get("unknown").is_none());
        result["score"] = json!(0.1);
        assert!(read_decision(&result, &payload, Instant::now()).is_err());
        result["probabilities"] = json!([0.9, 0.1]);
        assert!(read_decision(&result, &payload, Instant::now()).is_err());
        raw["engine"]["decision_ssd"] = json!(true);
        assert_eq!(
            trial_payload(&req, &status(&raw).unwrap()).unwrap_err(),
            "not_ready"
        );
        raw["model"] = json!(DECISION);
        raw["variant"] = json!(DECISION);
        raw["chat_ready"] = json!(false);
        raw["settings"] = json!({"precision":"nvfp4","ssd_offload":false});
        raw["engine"] = json!({"precision":"nvfp4","checkpoint":CHECKPOINT});
        assert_eq!(status(&raw).unwrap()["decision_ready"], true);
        req["trial"]["options"] = json!(["A", " A "]);
        assert!(trial_payload(&req, &status(&raw).unwrap()).is_err());
        raw["engine"]["checkpoint"] = json!("other");
        assert_eq!(status(&raw).unwrap()["decision_ready"], false);
    }

    #[test]
    fn streaming_times_first_visible_content_and_requires_completion() {
        let req = json!({"variant":"nvfp4-256k","trial":{"kind":"chat","question":"Test"}});
        let body = trial_payload(&req, &status(&fixture()).unwrap()).unwrap();
        assert_eq!(body["model"], "qwen4");
        assert_eq!(body["reasoning_effort"], "low");
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hidden\"}}]}\n\n",
            "data: {\"model\":\"qwen4\",\"choices\":[{\"delta\":{\"content\":\" \"}}]}\n\n",
            "data: {\"model\":\"qwen4\",\"choices\":[{\"delta\":{\"content\":\"Grüße\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"!\"},\"finish_reason\":\"stop\"}]}\n",
            "data: {\"choices\":[],\"usage\":{\"completion_tokens\":9}}\n",
            "data: [DONE]\n"
        );
        let emitted = RefCell::new(String::new());
        let reply = read_chat(sse.as_bytes(), "qwen4", Instant::now(), &|delta| {
            emitted.borrow_mut().push_str(delta)
        })
        .unwrap();
        assert_eq!(reply["text"], " Grüße!");
        assert_eq!(reply["text"], emitted.into_inner());
        assert_eq!(reply["usage"]["completion_tokens"], 9);
        assert!(reply["ttft_ms"].as_f64().unwrap() <= reply["elapsed_ms"].as_f64().unwrap());
        for broken in [
            sse.split("data: [DONE]").next().unwrap(),
            "data: [DONE]\n",
            "data: invalid\n",
        ] {
            assert!(read_chat(broken.as_bytes(), "qwen4", Instant::now(), &|_| {}).is_err());
        }
    }
}
