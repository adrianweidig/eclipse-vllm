use crate::profile::{endpoint, Result};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

fn get(client: &Client, url: &str, token: &str, limit: u64) -> Result<String> {
    let mut request = client.get(url);
    if !token.is_empty() {
        request = request.bearer_auth(token);
    }
    let res = request.send().map_err(|_| "network")?;
    if matches!(res.status().as_u16(), 401 | 403) {
        return Err("auth".into());
    }
    if !res.status().is_success() {
        return Err("unsupported".into());
    }
    let mut text = String::new();
    res.take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| "protocol")?;
    if text.len() as u64 > limit {
        return Err("protocol".into());
    }
    Ok(text)
}

fn metrics(text: &str, state: &mut Value) {
    for line in text.lines() {
        let Some((key, _)) = line.split_once(['{', ' ']) else {
            continue;
        };
        let field = match key {
            "vllm:num_requests_running" => "active",
            "vllm:num_requests_waiting" => "waiting",
            "vllm:kv_cache_usage_perc" | "vllm:gpu_cache_usage_perc" => "cache",
            _ => continue,
        };
        let Some(v) = line
            .split_whitespace()
            .next_back()
            .and_then(|v| v.parse::<f64>().ok())
        else {
            continue;
        };
        if !(0.0..=1e9).contains(&v) {
            continue;
        }
        let last = state[field].as_f64().unwrap_or_default();
        state[field] = json!(if field == "cache" {
            last.max(v)
        } else {
            last + v
        });
    }
}

pub fn probe(origin: &str, token: &str) -> Result<Value> {
    let base = endpoint(origin)?;
    if token.len() > 4096 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("auth".into());
    }
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(3))
        .build()
        .map_err(|_| "network")?;
    let version: Value =
        serde_json::from_str(&get(&client, &format!("{base}/version"), token, 8192)?)
            .map_err(|_| "unsupported")?;
    let v = version["version"]
        .as_str()
        .filter(|v| {
            v.len() <= 96
                && v.as_bytes().first().is_some_and(u8::is_ascii_digit)
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".+_-".contains(&b))
        })
        .ok_or("unsupported")?;
    let models: Value =
        serde_json::from_str(&get(&client, &format!("{base}/v1/models"), token, 524288)?)
            .map_err(|_| "unsupported")?;
    let data = models["data"].as_array().ok_or("unsupported")?;
    let report = get(&client, &format!("{base}/metrics"), token, 1048576).unwrap_or_default();
    if !data.iter().any(|m| m["owned_by"] == "vllm") && !report.contains("vllm:") {
        return Err("unsupported".into());
    }
    let ids: Vec<_> = data
        .iter()
        .take(128)
        .filter_map(|m| m["id"].as_str())
        .filter(|s| s.len() <= 192)
        .collect();
    let mut state = json!({"state":"ready","version":v,"models":ids});
    metrics(&report, &mut state);
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener};
    #[test]
    fn identifies_vllm_and_rejects_redirects() {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let join = std::thread::spawn(move || {
            for (path,body) in [
                ("/version",r#"{"version":"0.35.0"}"#),
                ("/v1/models",r#"{"data":[{"id":"test/model","owned_by":"vllm"}]}"#),
                ("/metrics","vllm:num_requests_running{model_name=\"test/model\"} 3\nvllm:kv_cache_usage_perc 0.4\n"),
                ("/version","redirect")
            ] {
                let (mut stream,_)=socket.accept().unwrap();
                let mut buf=[0;2048];
                let n=stream.read(&mut buf).unwrap();
                let req=String::from_utf8_lossy(&buf[..n]);
                assert!(req.starts_with(&format!("GET {path} ")));
                assert!(req.to_ascii_lowercase().contains("authorization: bearer test-only"));
                let code=if body=="redirect" {"302 Found\r\nLocation: /v1/models"} else {"200 OK"};
                write!(stream,"HTTP/1.1 {code}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let value = probe(&base, "test-only").unwrap();
        assert_eq!(value["models"][0], "test/model");
        assert_eq!(value["active"], 3.0);
        assert_eq!(value["cache"], 0.4);
        assert_eq!(probe(&base, "test-only").unwrap_err(), "unsupported");
        join.join().unwrap();
    }
}
