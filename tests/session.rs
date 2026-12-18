use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
};
struct Client {
    child: Child,
    root: PathBuf,
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.root);
    }
}
impl Client {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("cle-{}-{name}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_cryless"))
            .arg("session")
            .arg("--project")
            .arg(&root)
            .arg("--captures")
            .arg(root.join("shots"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self { child, root }
    }
    fn raw(&mut self, line: &str) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
        let mut s = String::new();
        BufReader::new(self.child.stdout.as_mut().unwrap())
            .read_line(&mut s)
            .unwrap();
        serde_json::from_str(&s).unwrap()
    }
    fn call(&mut self, mut v: Value) -> Value {
        v["schema"] = json!(1);
        v["request_id"] = json!("a");
        self.raw(&v.to_string())
    }
    fn open(&mut self) {
        fs::write(
            self.root.join("cryless.json"),
            r#"{"schema":1,"id":"demo"}"#,
        )
        .unwrap();
        assert_eq!(
            self.call(json!({"op":"project.open"}))["data"],
            json!({"project_id":"demo","scenes":[]})
        );
    }
    fn create(&mut self) -> Value {
        let v: Value = serde_json::from_str(include_str!("../examples/scenes/pair.json")).unwrap();
        self.call(json!({"op":"scene.create","project_id":"demo","state":v["state"]}))
    }
}
#[test]
fn open_recovers_after_bad_line() {
    let mut c = Client::new("bad");
    assert_eq!(c.raw("{")["ok"], false);
    assert_eq!(c.raw(&"x".repeat(65537))["error"]["code"], "input_limit");
    c.open();
}
#[test]
fn invalid_manifest() {
    let mut c = Client::new("manifest");
    for s in ["", r#"[1,"demo"]"#, "{\"schema\":1,\"id\":\"../\"}"] {
        if !s.is_empty() {
            fs::write(c.root.join("cryless.json"), s).unwrap();
        }
        assert_eq!(
            c.call(json!({"op":"project.open"}))["error"]["code"],
            "invalid_project"
        );
    }
}
#[test]
fn invalid_transform_is_atomic() {
    let mut c = Client::new("invalid");
    c.open();
    let mut v: Value = serde_json::from_str(include_str!("../examples/scenes/pair.json")).unwrap();
    v["state"]["objects"][0]["transform"]["scale"] = json!([0, 0, 0]);
    assert_eq!(
        c.call(json!({"op":"scene.create","project_id":"demo","state":v["state"]}))["ok"],
        false
    );
    assert_eq!(c.create()["ok"], true);
}
#[test]
fn missing_scene_keeps_state() {
    let mut c = Client::new("missing");
    c.open();
    assert_eq!(c.create()["ok"], true);
    for _ in 0..129 {
        assert_eq!(
            c.call(json!({"op":"run.start","project_id":"demo","scene_id":"absent"}))["error"]["code"],
            "scene_not_found"
        );
    }
    let v = c.call(json!({"op":"diagnostics.list","project_id":"demo"}));
    assert_eq!(v["data"]["events"].as_array().unwrap().len(), 128);
    assert_eq!(v["data"]["dropped"], 1);
    assert_eq!(c.create()["ok"], false);
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], false);
    assert_eq!(
        c.call(json!({"op":"diagnostics.list","project_id":"other"}))["ok"],
        false
    );
}
#[test]
fn closed_reader_exits() {
    let mut c = Client::new("disconnect");
    drop(c.child.stdout.take());
    writeln!(c.child.stdin.as_mut().unwrap(), "bad").unwrap();
    for _ in 0..200 {
        if c.child.try_wait().unwrap().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("engine did not exit")
}
#[test]
#[ignore]
fn live_session() {
    let mut c = Client::new("live");
    c.open();
    let scene = c.create()["data"]["state"]["id"].clone();
    for n in 1..=2 {
        let r = c.call(json!({"op":"run.start","project_id":"demo","scene_id":scene}));
        assert_eq!(r["ok"], true, "{r}");
        let id = format!("run-{n}");
        assert_eq!(r["data"]["run_id"], id);
        assert_eq!(r["data"]["status"], "running");
        assert!(r["data"]["frame"].as_u64().unwrap() > 0);
        if n == 2 {
            assert_eq!(
                c.call(json!({"op":"run.stop","run_id":"run-1"}))["ok"],
                false
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        let a = c.call(json!({"op":"run.state","run_id":id}))["data"]["frame"]
            .as_u64()
            .unwrap();
        assert!(a > 1);
        if n == 1 {
            let dest = c.root.join("shots");
            fs::write(&dest, "keep").unwrap();
            assert_eq!(
                c.call(json!({"op":"run.capture","run_id":id}))["error"]["code"],
                "capture"
            );
            assert_eq!(fs::read_to_string(&dest).unwrap(), "keep");
            fs::remove_file(dest).unwrap();
        }
        let v = c.call(json!({"op":"run.capture","run_id":id}));
        assert_eq!(v["ok"], true, "{v}");
        let bytes = fs::read(
            c.root
                .join("shots")
                .join(v["data"]["path"].as_str().unwrap()),
        )
        .unwrap();
        assert_eq!(bytes.len(), 15 + 768 * 512 * 3);
        assert!(
            bytes[15..]
                .as_chunks::<3>()
                .0
                .iter()
                .any(|p| p[0] > 160 && p[2] < 100)
        );
        let b = v["data"]["frame"].as_u64().unwrap();
        assert!(b >= a);
        assert!(
            c.call(json!({"op":"run.state","run_id":id}))["data"]["frame"]
                .as_u64()
                .unwrap()
                >= b
        );
        if n == 1 {
            assert_eq!(c.call(json!({"op":"run.stop","run_id":id}))["ok"], true);
        }
    }
    drop(c.child.stdin.take());
    assert!(c.child.wait().unwrap().success());
}
