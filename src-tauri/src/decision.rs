//! Eclipse owns the decision lifecycle. Clients can only read a short-lived
//! lease. A display preference, a client installation or an open port alone
//! never selects a model. No prompt, window or client session is inspected.
mod clef;
mod service;
mod target;

use crate::profile::{Library, Profile, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use service::Health;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use target::{Target, CLEF, CLIENT_KEY, NVIDIA};
use tauri::{AppHandle, Manager};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn plain(path: &Path, dir: bool) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if dir {
        meta.is_dir()
    } else {
        meta.is_file()
    }
}

fn atomic(path: &Path, value: &Value) -> Result<()> {
    let dir = path.parent().ok_or("decision_write")?;
    fs::create_dir_all(dir).map_err(|_| "decision_write")?;
    if !plain(dir, true) || (path.symlink_metadata().is_ok() && !plain(path, false)) {
        return Err("decision_write".into());
    }
    let bytes = serde_json::to_vec(value).map_err(|_| "decision_write")?;
    if bytes.len() > 8192 {
        return Err("decision_write".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "decision_write")?;
    tmp.write_all(&bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| "decision_write")?;
    tmp.persist(path).map_err(|_| "decision_write")?;
    Ok(())
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    target: Target,
    // True only when this manager was asked to launch the service.
    started: bool,
}

#[derive(Default)]
pub struct Session {
    selected: Option<Selection>,
    // Only a previously verified selection may outlive a service outage.
    // The public lease has a separate, much shorter lifetime.
    confirmed: bool,
    owned_clef: Option<clef::Owner>,
    generation: u64,
    // Optional credential from this application's current API session only.
    // Never serialized, never obtained from a client or the process environment.
    bearer: String,
    expires: u64,
    loading: Option<Instant>,
    issue: Option<&'static str>,
}

pub struct Controller {
    library: PathBuf,
    preference: PathBuf,
    contract: PathBuf,
    state: Mutex<Session>,
    closing: AtomicBool,
    checking: AtomicBool,
}

impl Controller {
    fn new(config: &Path, local: &Path) -> Self {
        Self {
            library: config.join("profiles.json"),
            preference: config.join("decision-selection.json"),
            contract: local.join("decision.json"),
            state: Mutex::new(Session::default()),
            closing: AtomicBool::new(false),
            checking: AtomicBool::new(false),
        }
    }
    pub fn lock(&self) -> Result<MutexGuard<'_, Session>> {
        self.state.try_lock().map_err(|_| "decision_busy".into())
    }
    fn library(&self) -> Result<Library> {
        Library::load(&self.library)?.ok_or("decision_target".into())
    }

    fn withdraw(&self, s: &mut Session) -> Result<()> {
        s.expires = 0;
        atomic(&self.contract, &target::off())
    }
    pub fn clear(&self, s: &mut Session) -> Result<()> {
        *s = Session {
            generation: s.generation.wrapping_add(1),
            owned_clef: s.owned_clef.take(),
            ..Default::default()
        };
        let lease = self.withdraw(s);
        let preference = atomic(&self.preference, &Value::Null);
        lease.and(preference)
    }

    fn restore(&self, s: &mut Session) -> Result<()> {
        self.withdraw(s)?;
        if !plain(&self.preference, false) {
            return Ok(());
        }
        let mut bytes = Vec::new();
        if fs::File::open(&self.preference)
            .and_then(|f| f.take(8193).read_to_end(&mut bytes))
            .is_err()
            || bytes.len() > 8192
        {
            return Ok(());
        }
        if let Ok(saved) = serde_json::from_slice::<Selection>(&bytes) {
            if let Ok(lib) = self.library() {
                if saved.target.current(&lib) {
                    if saved.target.id == CLEF && saved.started {
                        s.owned_clef = Some(clef::Owner::from(saved.target.profile(&lib)?)?);
                    }
                    s.selected = Some(saved);
                    s.confirmed = true;
                }
            }
        }
        // Only a subsequent, fresh probe may publish a restored selection.
        Ok(())
    }

    fn record(&self, s: &mut Session, health: Health, time: u64) -> Result<()> {
        let Some(sel) = s.selected.as_ref() else {
            return Ok(());
        };
        if self.closing.load(Ordering::Acquire) {
            return self.withdraw(s);
        }
        if health == Health::Ready {
            let renewed = sel.target.wire(time);
            if !s.confirmed {
                atomic(&self.preference, &json!(sel))?;
            }
            atomic(&self.contract, &renewed)?;
            if self.closing.load(Ordering::Acquire) {
                return self.withdraw(s);
            }
            s.expires = time.saturating_add(target::TTL);
            s.confirmed = true;
            s.loading = None;
            s.issue = None;
        } else if s.confirmed && health.transient() {
            // Withdraw once. The existing passive worker rechecks the exact
            // binding even in the tray. It never calls start, stop or switch.
            if s.expires != 0 {
                self.withdraw(s)?;
            }
            s.issue = Some(health.label());
        } else if s.loading.is_some_and(|until| Instant::now() < until)
            && matches!(health, Health::Starting | Health::Off | Health::Timeout)
        {
            if s.expires != 0 {
                self.withdraw(s)?
            }
        } else {
            if sel.target.id == CLEF && health == Health::Off {
                s.owned_clef = None;
            }
            self.clear(s)?;
            s.issue = Some(health.label());
        }
        Ok(())
    }

    fn renew(&self, s: &mut Session) -> Result<()> {
        let Some(sel) = s.selected.as_ref() else {
            return Ok(());
        };
        let lib = match self.library() {
            Ok(lib) if sel.target.current(&lib) => lib,
            _ => return self.clear(s),
        };
        let health = service::verify(&sel.target, &lib, &s.bearer);
        self.record(s, health, now())
    }

    /// Passive verification is never allowed to hold the UI's settings lock
    /// while doing I/O. Any intervening selection or stop invalidates it.
    fn refresh(&self) -> Result<()> {
        if self.checking.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let result = self.refresh_once();
        self.checking.store(false, Ordering::Release);
        result
    }
    fn refresh_once(&self) -> Result<()> {
        let (generation, selected, token, loading) = {
            let s = self.lock()?;
            let Some(selected) = s.selected.as_ref() else {
                return Ok(());
            };
            let now = now();
            if s.expires > now.saturating_add(35) && s.expires <= now.saturating_add(60) {
                return Ok(());
            }
            (
                s.generation,
                selected.clone(),
                s.bearer.clone(),
                s.loading.is_some(),
            )
        };
        let lib = self.library();
        let health = match lib.as_ref() {
            Ok(lib) if selected.target.current(lib) => {
                let h = service::verify(&selected.target, lib, &token);
                if loading
                    && selected.started
                    && selected.target.id == CLEF
                    && matches!(h, Health::Off | Health::Starting | Health::Timeout)
                {
                    let p = selected.target.profile(lib)?;
                    match clef::running(p) {
                        Ok(true) => Health::Starting,
                        _ => Health::Failed,
                    }
                } else {
                    h
                }
            }
            _ => Health::Other,
        };
        let mut s = self.lock()?;
        self.commit_probe(&mut s, generation, &selected, health)
    }
    fn commit_probe(
        &self,
        s: &mut Session,
        generation: u64,
        selected: &Selection,
        health: Health,
    ) -> Result<()> {
        if s.generation != generation
            || s.selected.as_ref() != Some(selected)
            || self.closing.load(Ordering::Acquire)
        {
            return Ok(());
        }
        if selected.target.id == CLEF && s.loading.is_some() && health == Health::Failed {
            s.owned_clef = None;
        }
        if self.record(s, health, now()).is_err() {
            let _ = self.clear(s);
            s.issue = Some("write");
            return Err("decision_write".into());
        }
        Ok(())
    }

    pub fn before_save(&self, s: &mut Session, next: &Library) -> Result<()> {
        if let Some(owner) = &s.owned_clef {
            if !next.profiles.iter().any(|p| owner.matches(p)) {
                return Err("active".into());
            }
        }
        if s.selected.as_ref().is_some_and(|b| !b.target.current(next)) {
            self.clear(s)?
        }
        Ok(())
    }
    pub fn before_change(&self, s: &mut Session, profile: &str, keep_model: bool) -> Result<()> {
        if s.selected
            .as_ref()
            .is_some_and(|b| b.target.profile == profile)
        {
            if keep_model && s.confirmed {
                // Discard any result from before this explicit restart.
                s.generation = s.generation.wrapping_add(1);
                self.withdraw(s)?;
            } else {
                self.clear(s)?;
            }
        }
        Ok(())
    }

    pub fn before_spark(
        &self,
        s: &mut Session,
        p: &Profile,
        req: &Value,
        current_paired: bool,
    ) -> Result<()> {
        let all = matches!(req["action"].as_str(), Some("stop" | "gaming"));
        let selected = s.selected.as_ref().filter(|b| b.target.profile == p.id);
        if all {
            if selected.is_some() {
                self.clear(s)?;
            }
            if s.owned_clef.as_ref().is_some_and(|o| o.matches(p)) {
                if clef::running(p)? {
                    clef::stop(p)?;
                }
                s.owned_clef = None;
            }
            return Ok(());
        }
        let Some(b) = selected else {
            return Ok(());
        };
        if req["action"] == "start" {
            let wants_nvidia = req["variant"] == NVIDIA
                || req["settings"]["with_decision"] == true
                || (req["settings"].is_null() && current_paired);
            if b.target.id == CLEF && wants_nvidia {
                return Err("decision_conflict".into());
            }
            if b.target.id == NVIDIA {
                self.before_change(s, &p.id, wants_nvidia)?;
            }
        }
        Ok(())
    }

    fn status(&self, s: &Session) -> Value {
        let id = s.selected.as_ref().map(|b| b.target.id.as_str());
        let now = now();
        let published = s.expires > now
            && s.expires <= now.saturating_add(60)
            && s.loading.is_none()
            && id.is_some();
        json!({"selected":id, "active":if published{id}else{None},"starting":s.loading.is_some(),
            "reconnecting":s.confirmed && !published && id.is_some(),
            "started":s.selected.as_ref().is_some_and(|b|b.started),"issue":s.issue,
            "clef":null,"clefOwned":s.owned_clef.is_some(),"expiresAt":if published{s.expires}else{0}})
    }
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    Status,
    Use,
    Start,
    Stop,
    Disconnect,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    operation: Operation,
    #[serde(default)]
    id: String,
    #[serde(default)]
    previous: Option<String>,
    #[serde(default)]
    confirm_pair: bool,
    #[serde(default)]
    origin: String,
    #[serde(default)]
    token: String,
}

fn validate_request(req: &Request, t: &Target) -> Result<()> {
    if !req.token.is_empty()
        && (req.token.len() > 4096
            || !req.token.bytes().all(|c| c.is_ascii_graphic())
            || t.builtin()
            || t.auth_ref != CLIENT_KEY
            || target::loopback(&req.origin).as_ref() != Some(&t.url))
    {
        return Err("auth".into());
    }
    Ok(())
}

impl Controller {
    // An explicit first connection uses the same operation as the Use button.
    // Even a saved null is meaningful: the operator disconnected clients.
    fn initial_request(
        &self,
        args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
    ) -> Option<Request> {
        let mut id = None;
        for arg in args {
            let arg = arg.as_ref().to_str()?;
            if matches!(arg, "--bar" | "--tray") {
                continue;
            }
            let value = arg.strip_prefix("--initial-decision=")?;
            if id.is_some()
                || !(matches!(value, NVIDIA | CLEF)
                    || (value.len() == 36 && uuid::Uuid::parse_str(value).is_ok()))
            {
                return None;
            }
            id = Some(value.to_owned());
        }
        let id = id?;
        let state = self.lock().ok()?;
        if state.generation != 0
            || state.selected.is_some()
            || state.issue.is_some()
            || self.preference.try_exists().ok()?
        {
            return None;
        }
        Some(Request {
            operation: Operation::Use,
            id,
            previous: None,
            confirm_pair: false,
            origin: String::new(),
            token: String::new(),
        })
    }

    fn connect(&self, s: &mut Session, lib: &Library, req: Request, t: Target) -> Result<()> {
        validate_request(&req, &t)?;
        let p = t.profile(lib)?;
        let health = service::verify(&t, lib, &req.token);
        let start = match health {
            Health::Ready => false,
            Health::Off | Health::Stopped if req.operation == Operation::Start => true,
            Health::Failed if req.operation == Operation::Start && t.id == NVIDIA => true,
            Health::Other => return Err("decision_other".into()),
            Health::Locked => return Err("auth".into()),
            _ => return Err("not_ready".into()),
        };
        let cache = if start {
            service::preflight(&t, p, req.confirm_pair)?
        } else {
            None
        };
        let same = s.selected.as_ref().is_some_and(|b| b.target == t);
        let previous = s.selected.clone();
        let owned = same && previous.as_ref().is_some_and(|b| b.started);
        if !same {
            if let Some(old) = previous
                .as_ref()
                .filter(|b| b.started && b.target.builtin() && b.target.current(lib))
            {
                // Do not stop externally managed or merely connected services.
                // Withdraw the client address before any service change.
                let owner = old.target.profile(lib)?;
                service::pre_stop(&old.target, owner, req.confirm_pair)?;
                self.clear(s)?;
                service::stop(&old.target, owner, req.confirm_pair)?;
                if old.target.id == CLEF {
                    s.owned_clef = None;
                }
            }
        }
        if s.selected.is_some() || start {
            self.clear(s)?
        }
        if start {
            service::start(&t, p, cache, req.confirm_pair)?;
            if t.id == CLEF {
                s.owned_clef = Some(clef::Owner::from(p)?);
            }
        } else if t.id == CLEF && s.owned_clef.is_none() && clef::running(p).unwrap_or(false) {
            // Recover a still-running, explicitly selected Eclipse container
            // after a disconnect or app restart. Never adopt another runtime.
            s.owned_clef = Some(clef::Owner::from(p)?);
        }
        let managed = t.id == CLEF && s.owned_clef.as_ref().is_some_and(|o| o.matches(p));
        s.selected = Some(Selection {
            target: t,
            started: start || owned || managed,
        });
        s.bearer = req.token;
        s.issue = None;
        s.loading = start.then(|| Instant::now() + Duration::from_secs(900));
        // Recheck even a formerly healthy target after a switch.
        self.renew(s)
    }

    fn perform(&self, req: Request) -> Result<Value> {
        if self.closing.load(Ordering::Acquire) {
            return Err("decision_busy".into());
        }
        if req.operation == Operation::Status {
            self.refresh()?;
            let check =
                Library::load(&self.library)?.and_then(|lib| Target::from_library(&lib, CLEF));
            let (mut value, selected) = {
                let s = self.lock()?;
                (
                    self.status(&s),
                    s.selected.as_ref().is_some_and(|b| b.target.id == CLEF),
                )
            };
            if let Some(t) = check {
                value["clef"] = json!(if selected && value["active"] == CLEF {
                    Health::Ready
                } else if selected && value["starting"] == true {
                    Health::Starting
                } else if selected && value["reconnecting"] == true {
                    // The worker has just checked the selected service.
                    Health::Timeout
                } else {
                    service::check(&t, "")
                }
                .label());
            }
            return Ok(value);
        }
        let mut state = self.lock()?;
        let s = &mut *state;
        if req.previous.as_deref() != s.selected.as_ref().map(|b| b.target.id.as_str()) {
            return Err("decision_changed".into());
        }
        if req.operation == Operation::Disconnect {
            if req.previous.as_deref() != Some(&req.id) {
                return Err("decision_changed".into());
            }
            self.clear(s)?;
            return Ok(self.status(s));
        }
        let lib = self.library()?;
        self.before_save(s, &lib)?;
        let t = Target::from_library(&lib, &req.id).ok_or("decision_target")?;
        if req.operation == Operation::Stop {
            let p = t.profile(&lib)?;
            let selected = s.selected.as_ref().is_some_and(|b| b.target == t);
            if let Err(error) = service::pre_stop(&t, p, req.confirm_pair) {
                // Stop can be the first operation to discover an outage.
                // Forget the selection but still report the failed service stop.
                if selected
                    && s.confirmed
                    && (s.expires <= now() || service::probe_error(&error).transient())
                {
                    self.clear(s)?;
                }
                return Err(error);
            }
            if selected {
                self.clear(s)?
            }
            service::stop(&t, p, req.confirm_pair)?;
            if t.id == CLEF {
                s.owned_clef = None;
            }
        } else {
            self.connect(s, &lib, req, t)?;
        }
        Ok(self.status(s))
    }
}

pub type Managed = Arc<Controller>;

pub fn install(app: &tauri::App) -> tauri::Result<()> {
    let manager = Arc::new(Controller::new(
        &app.path().app_config_dir()?,
        &app.path().app_local_data_dir()?,
    ));
    if let Ok(mut s) = manager.lock() {
        if manager.restore(&mut s).is_err() {
            s.issue = Some("write")
        }
    }
    let weak = Arc::downgrade(&manager);
    app.manage(manager);
    std::thread::spawn(move || {
        if let Some(manager) = weak.upgrade() {
            if let Some(request) = manager.initial_request(std::env::args_os().skip(1)) {
                let _ = manager.perform(request);
            }
        }
        // Refresh without relying on WebView timers, which pause in the tray.
        // The thread can only probe an explicit selection. It cannot launch it.
        while let Some(manager) = weak.upgrade() {
            if manager.closing.load(Ordering::Acquire) {
                break;
            }
            let _ = manager.refresh();
            drop(manager);
            std::thread::sleep(Duration::from_secs(10));
        }
    });
    Ok(())
}

pub fn close(app: &AppHandle) {
    // A second instance that only notified the primary has no managed state.
    if let Some(controller) = app.try_state::<Managed>() {
        controller.closing.store(true, Ordering::Release);
        if let Ok(mut s) = controller.lock() {
            let _ = controller.withdraw(&mut s);
            s.selected = None;
        } else {
            let _ = atomic(&controller.contract, &target::off());
        }
    }
}

#[tauri::command]
pub async fn decision_operation(app: AppHandle, request: Request) -> Result<Value> {
    let manager = app.state::<Managed>().inner().clone();
    crate::worker(move || manager.perform(request)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use target::fixture;
    fn selected(c: &Controller, lib: &Library, id: &str) -> Session {
        let mut s = Session {
            selected: Some(Selection {
                target: Target::from_library(lib, id).unwrap(),
                started: false,
            }),
            bearer: "private-test-key".into(),
            ..Default::default()
        };
        c.record(&mut s, Health::Ready, now()).unwrap();
        s
    }
    fn file(c: &Controller) -> Value {
        serde_json::from_slice(&fs::read(&c.contract).unwrap()).unwrap()
    }
    #[test]
    fn initial_decision_is_attach_only_and_respects_previous_choices() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let flag = "--initial-decision=nemotron-decision";
        let req = c.initial_request(["--bar", flag]).unwrap();
        assert!(req.operation == Operation::Use && req.previous.is_none());
        assert_eq!(req.id, NVIDIA);
        assert!(!req.confirm_pair && req.token.is_empty() && req.origin.is_empty());
        let lib = fixture(true);
        let custom = format!("--initial-decision={}", lib.active);
        assert_eq!(c.initial_request([custom]).unwrap().id, lib.active);
        for args in [
            vec!["--bar"],
            vec!["--startup", flag],
            vec!["--initial-decision=http://127.0.0.1:8002"],
            vec![flag, "--initial-decision=clef-flash"],
            vec!["--initial-decision="],
        ] {
            assert!(c.initial_request(args).is_none());
        }
        // A selection made after parsing wins, even before the next refresh.
        *c.lock().unwrap() = selected(&c, &lib, CLEF);
        assert_eq!(c.perform(req).unwrap_err(), "decision_changed");
        assert!(c.initial_request([flag]).is_none());
        c.clear(&mut c.lock().unwrap()).unwrap();
        let restarted = Controller::new(dir.path(), dir.path());
        assert!(restarted.initial_request([flag]).is_none());
        assert_eq!(file(&restarted), target::off());
    }

    #[test]
    fn only_a_verified_selection_can_issue_a_short_lease() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        lib.save(&c.library).unwrap();
        let mut s = selected(&c, &lib, CLEF);
        let lease = file(&c);
        assert_eq!(lease["state"], "ready");
        assert!(!lease.to_string().contains("private-test-key"));
        assert!(!fs::read_to_string(&c.preference)
            .unwrap()
            .contains("private-test-key"));
        assert_eq!(c.status(&s)["active"], CLEF);
        let mut next = Session::default();
        c.restore(&mut next).unwrap();
        assert_eq!(file(&c), target::off());
        assert_eq!(next.selected.unwrap().target.id, CLEF);
        c.record(&mut s, Health::Other, now()).unwrap();
        assert_eq!(file(&c), target::off());
        assert!(s.selected.is_none());
        let mut s = selected(&c, &lib, NVIDIA);
        c.clear(&mut s).unwrap();
        c.restore(&mut s).unwrap();
        assert_eq!(file(&c), target::off());
        assert!(s.selected.is_none());
        assert!(s.bearer.is_empty());
    }
    #[test]
    fn passive_probes_restore_only_the_same_service_even_after_relaunch() {
        use std::{io::BufRead, net::TcpListener};
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let mut lib = fixture(false);
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        lib.profiles[0].url = format!("http://{}/v1", socket.local_addr().unwrap());
        lib.save(&c.library).unwrap();
        let server = std::thread::spawn(move || {
            // Use + recheck, outage, still starting after relaunch, recovery, foreign ID.
            for (code, model) in [
                (200, "lab/eye"),
                (200, "lab/eye"),
                (502, ""),
                (503, ""),
                (200, "lab/eye"),
                (200, "other"),
            ] {
                let (mut stream, _) = socket.accept().unwrap();
                let mut lines = std::io::BufReader::new(&stream).lines();
                assert_eq!(lines.next().unwrap().unwrap(), "GET /v1/models HTTP/1.1");
                for header in lines {
                    let header = header.unwrap();
                    if header.is_empty() {
                        break;
                    }
                    assert!(!header.to_ascii_lowercase().starts_with("authorization:"));
                }
                let body = json!({"data":[{"id":model,"owned_by":"vllm"}]}).to_string();
                write!(
                    stream,
                    "HTTP/1.1 {code} Test\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let req = serde_json::from_value(json!({"operation":"use","id":lib.active})).unwrap();
        assert_eq!(c.perform(req).unwrap()["active"], lib.active);
        let saved = fs::read(&c.preference).unwrap();
        c.lock().unwrap().expires = now();
        c.refresh().unwrap();
        assert_eq!(file(&c), target::off());
        assert_eq!(fs::read(&c.preference).unwrap(), saved);
        drop(c);
        let c = Controller::new(dir.path(), dir.path());
        c.restore(&mut c.lock().unwrap()).unwrap();
        c.refresh().unwrap();
        assert_eq!(file(&c), target::off());
        let pending = c.status(&c.lock().unwrap());
        assert_eq!(pending["reconnecting"], true);
        assert_eq!(pending["selected"], lib.active);
        assert!(pending["active"].is_null());
        c.refresh().unwrap();
        assert_eq!(file(&c)["model"], "lab/eye");
        assert!(file(&c)["expires_at"].as_u64().unwrap() > now());
        assert_eq!(fs::read(&c.preference).unwrap(), saved);
        assert_eq!(c.status(&c.lock().unwrap())["reconnecting"], false);
        c.lock().unwrap().expires = now();
        c.refresh().unwrap();
        assert_eq!(file(&c), target::off());
        assert!(c.lock().unwrap().selected.is_none());
        server.join().unwrap();
    }

    #[test]
    fn verified_nvidia_recovers_but_stops_disconnects_and_invalid_bindings_are_durable() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        lib.save(&c.library).unwrap();
        let p = &lib.profiles[1];
        let mut s = selected(&c, &lib, NVIDIA);
        for h in [
            Health::Off,
            Health::Failed,
            Health::Starting,
            Health::Timeout,
        ] {
            c.record(&mut s, h, now()).unwrap();
            assert_eq!(file(&c), target::off());
            assert_eq!(c.status(&s)["reconnecting"], true);
        }
        c.before_spark(
            &mut s,
            p,
            &json!({"action":"start","settings":{"with_decision":true}}),
            false,
        )
        .unwrap();
        c.record(&mut s, Health::Ready, now()).unwrap();
        assert_eq!(c.status(&s)["active"], NVIDIA);
        for reason in [
            "stop",
            "gaming",
            "unpair",
            "disconnect",
            "stopped",
            "auth",
            "other",
        ] {
            let mut s = selected(&c, &lib, NVIDIA);
            c.record(&mut s, Health::Failed, now()).unwrap();
            let prior = s.selected.clone().unwrap();
            let generation = s.generation;
            match reason {
                "disconnect" => {
                    *c.lock().unwrap() = s;
                    let req = serde_json::from_value(
                        json!({"operation":"disconnect","previous":NVIDIA,"id":NVIDIA}),
                    )
                    .unwrap();
                    c.perform(req).unwrap();
                    s = std::mem::take(&mut *c.lock().unwrap());
                }
                "stopped" => c.record(&mut s, Health::Stopped, now()).unwrap(),
                "auth" => c.record(&mut s, Health::Locked, now()).unwrap(),
                "other" => c.record(&mut s, Health::Other, now()).unwrap(),
                "unpair" => c
                    .before_spark(
                        &mut s,
                        p,
                        &json!({"action":"start","settings":{"with_decision":false}}),
                        true,
                    )
                    .unwrap(),
                _ => c
                    .before_spark(&mut s, p, &json!({"action":reason}), true)
                    .unwrap(),
            }
            assert!(s.selected.is_none(), "{reason}");
            c.commit_probe(&mut s, generation, &prior, Health::Ready)
                .unwrap();
            assert_eq!(file(&c), target::off(), "{reason}");
            let mut restored = Session::default();
            c.restore(&mut restored).unwrap();
            assert!(restored.selected.is_none(), "{reason}");
        }
    }

    #[test]
    fn restart_rechecks_a_saved_host_but_stop_cancels_the_pending_probe() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(false);
        let mut s = selected(&c, &lib, &lib.active);
        let prior = s.selected.clone().unwrap();
        let old = s.generation;
        c.before_change(&mut s, &lib.active, true).unwrap();
        c.commit_probe(&mut s, old, &prior, Health::Ready).unwrap();
        assert_eq!(file(&c), target::off());
        let retry = s.generation;
        assert_eq!(c.status(&s)["reconnecting"], true);
        c.before_change(&mut s, &lib.active, false).unwrap();
        c.commit_probe(&mut s, retry, &prior, Health::Ready)
            .unwrap();
        assert_eq!(file(&c), target::off());
        assert!(s.selected.is_none());
    }

    #[test]
    fn a_slow_start_never_publishes_until_a_real_ready_probe() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        let mut s = Session {
            selected: Some(Selection {
                target: Target::from_library(&lib, CLEF).unwrap(),
                started: true,
            }),
            loading: Some(Instant::now() + Duration::from_secs(60)),
            ..Default::default()
        };
        c.withdraw(&mut s).unwrap();
        for h in [Health::Off, Health::Timeout, Health::Starting] {
            c.record(&mut s, h, now()).unwrap();
            assert_eq!(file(&c), target::off());
            assert!(c.status(&s)["active"].is_null());
            assert_eq!(c.status(&s)["starting"], true);
        }
        c.record(&mut s, Health::Ready, now()).unwrap();
        assert_eq!(c.status(&s)["active"], CLEF);
        c.record(&mut s, Health::Timeout, now()).unwrap();
        assert_eq!(file(&c), target::off());
    }

    #[test]
    fn delayed_probe_cannot_republish_after_off_or_a_new_selection() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        let mut s = selected(&c, &lib, CLEF);
        let prior = s.selected.clone().unwrap();
        let old = s.generation;
        c.clear(&mut s).unwrap();
        c.commit_probe(&mut s, old, &prior, Health::Ready).unwrap();
        assert_eq!(file(&c), target::off());
        s.selected = Some(prior.clone());
        c.commit_probe(&mut s, old, &prior, Health::Ready).unwrap();
        assert_eq!(file(&c), target::off());
        c.closing.store(true, Ordering::Release);
        c.record(&mut s, Health::Ready, now()).unwrap();
        assert_eq!(file(&c), target::off());
    }

    #[test]
    fn disconnect_is_independent_of_service_ownership_and_stale_stop_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        let mut s = selected(&c, &lib, CLEF);
        let spark = s.selected.as_ref().unwrap().target.profile(&lib).unwrap();
        s.owned_clef = Some(clef::Owner::from(spark).unwrap());
        c.clear(&mut s).unwrap();
        assert_eq!(file(&c), target::off());
        assert!(c.status(&s)["selected"].is_null());
        assert_eq!(c.status(&s)["clefOwned"], true);
        assert!(c.before_save(&mut s, &fixture(false)).is_err());
        assert!(c.before_save(&mut s, &lib).is_ok());
    }
    #[test]
    fn a_borrowed_service_is_withdrawn_without_a_host_action() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        let mut s = selected(&c, &lib, CLEF);
        let p = s.selected.as_ref().unwrap().target.profile(&lib).unwrap();
        assert!(c
            .before_spark(
                &mut s,
                p,
                &json!({"action":"start","variant":NVIDIA}),
                false
            )
            .is_err());
        assert_eq!(file(&c)["state"], "ready");
        c.before_spark(&mut s, p, &json!({"action":"gaming"}), false)
            .unwrap();
        assert_eq!(file(&c), target::off());
        assert!(s.owned_clef.is_none());
    }
    #[test]
    fn changed_api_with_same_uuid_revokes_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let mut lib = fixture(false);
        let mut s = selected(&c, &lib, &lib.active);
        lib.profiles[0].name = "Other title".into();
        c.before_save(&mut s, &lib).unwrap();
        assert_eq!(file(&c)["state"], "ready");
        lib.profiles[0].url = "http://127.0.0.1:8123".into();
        c.before_save(&mut s, &lib).unwrap();
        assert_eq!(file(&c), target::off());
    }
    #[test]
    fn cannot_submit_a_secret_or_fabricate_an_endpoint() {
        let lib = fixture(true);
        let request: Request =
            serde_json::from_value(json!({"operation":"use","id":NVIDIA,"token":"private"}))
                .unwrap();
        assert!(validate_request(&request, &Target::from_library(&lib, NVIDIA).unwrap()).is_err());
        assert!(serde_json::from_value::<Request>(
            json!({"operation":"use","id":CLEF,"url":"http://127.0.0.1:9000"})
        )
        .is_err());
        assert!(
            serde_json::from_value::<Request>(json!({"operation":"use","auth_ref":"path"}))
                .is_err()
        );
    }
    #[test]
    fn a_stale_command_cannot_interrupt_a_new_selection() {
        let dir = tempfile::tempdir().unwrap();
        let c = Controller::new(dir.path(), dir.path());
        let lib = fixture(true);
        *c.lock().unwrap() = selected(&c, &lib, CLEF);
        let request =
            serde_json::from_value(json!({"operation":"stop","id":NVIDIA,"previous":NVIDIA}))
                .unwrap();
        assert_eq!(c.perform(request).unwrap_err(), "decision_changed");
        assert_eq!(file(&c)["model"], clef::MODEL);
        let wrong =
            serde_json::from_value(json!({"operation":"disconnect","previous":CLEF,"id":NVIDIA}))
                .unwrap();
        assert_eq!(c.perform(wrong).unwrap_err(), "decision_changed");
        assert_eq!(file(&c)["model"], clef::MODEL);
        let request =
            serde_json::from_value(json!({"operation":"disconnect","previous":CLEF,"id":CLEF}))
                .unwrap();
        assert!(c.perform(request).unwrap()["active"].is_null());
        assert_eq!(file(&c), target::off());
    }
}
