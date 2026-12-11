use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use daedamnesis::{Workspace, WorkspaceRegistry};
use serde_json::Value;

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn get(address: &str, path: &str, host: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn mutate(address: &str, method: &str, path: &str, body: Value) -> Value {
    let response = mutation_response(address, method, path, body);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap()
}

fn mutation_response(address: &str, method: &str, path: &str, body: Value) -> String {
    mutation_response_with_binding(address, method, path, body, "")
}

fn mutation_response_with_binding(
    address: &str,
    method: &str,
    path: &str,
    body: Value,
    binding: &str,
) -> String {
    let body = serde_json::to_string(&body).unwrap();
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\n{binding}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn packaged_gui_serves_registered_workspace_context_without_changing_cli_selection() {
    let root = tempfile::tempdir().unwrap();
    let knowledge = root.path().join("knowledge");
    let workspace = Workspace::initialize(&knowledge).unwrap();
    let admitted = workspace
        .admit(
            daedamnesis::ExperienceDraft {
                title: "HTTP import inspection".into(),
                content: "Inspect imports.".into(),
                applicability: Default::default(),
                tags: vec![],
            },
            daedamnesis::Review::Human,
        )
        .unwrap();
    let registry = WorkspaceRegistry::at(root.path().join("daedamnesis"));
    registry.add("main", &knowledge).unwrap();
    let before = std::fs::read(root.path().join("daedamnesis/workspaces.json")).unwrap();
    let mut child = Host(
        Command::new(env!("CARGO_BIN_EXE_ddm"))
            .args(["gui", "--no-open", "--port", "0"])
            .env("LOCALAPPDATA", root.path())
            .env("XDG_DATA_HOME", root.path())
            .env(
                "DAEDAMNESIS_WORKSPACE",
                root.path().join("irrelevant-override"),
            )
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    let stdout = child.0.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = BufReader::new(stdout).read_line(&mut line).map(|_| line);
        let _ = send.send(result);
    });
    let line = receive
        .recv_timeout(Duration::from_secs(10))
        .expect("host startup timed out")
        .unwrap();
    let ready: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(ready["ok"], true, "{ready}");
    let address = ready["result"]["url"]
        .as_str()
        .unwrap()
        .trim_start_matches("http://")
        .trim_end_matches('/');

    let page = get(address, "/", address);
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("id=\"root\""));
    let response = get(address, "/api/workspaces", address);
    let listing: Value = serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(listing["result"]["workspaces"][0]["name"], "main");
    let response = get(address, "/api/workspaces/main/context", address);
    let context: Value = serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(
        context["workspace"],
        serde_json::json!(knowledge.canonicalize().unwrap())
    );
    assert_eq!(context["result"]["name"], "main");
    let response = get(
        address,
        "/api/workspaces/main/experiences?search=HTTP&page_size=1",
        address,
    );
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let listing: Value = serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(listing["workspace"], context["workspace"]);
    assert_eq!(listing["result"]["items"][0]["title"], admitted.title);
    let response = get(
        address,
        &format!("/api/workspaces/main/experiences/{}", admitted.id),
        address,
    );
    let detail: Value = serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(
        detail["result"]["experience"],
        serde_json::to_value(&admitted).unwrap()
    );
    assert!(detail["result"]["state_token"].is_string());
    let created = mutate(
        address,
        "POST",
        "/api/workspaces/main/experiences",
        serde_json::json!({
            "request_id":"http-admission", "title":"HTTP editor", "content":"# Method\nInspect imports.",
            "applicability":{"facets":{},"conditions":[]},"tags":["http"],"bundle_references":[],"review":"human"
        }),
    );
    assert_eq!(created["workspace"], context["workspace"]);
    let record = &created["result"]["value"];
    let edited = mutate(
        address,
        "POST",
        &format!(
            "/api/workspaces/main/experiences/{}/edit",
            record["experience"]["id"].as_str().unwrap()
        ),
        serde_json::json!({
            "request_id":"http-edit", "expected_state":record["state_token"],
            "edit":{"title":"HTTP editor saved", "content":"# Method\nInspect the imports.",
            "applicability":{"facets":{},"conditions":[]},"tags":["http"],"change":"textual_correction"}
        }),
    );
    assert_eq!(
        edited["result"]["value"]["experience"]["title"],
        "HTTP editor saved"
    );
    let bundle = workspace
        .create_bundle(daedamnesis::BundleDraft {
            name: "HTTP helper".into(),
            version: "2.0".into(),
            usage_contract: daedamnesis::UsageContract {
                instructions: "Run helper externally with INPUT".into(),
            },
            environment: vec![],
            compatibility: Default::default(),
        })
        .unwrap();
    let response = get(address, "/api/workspaces/main/bundles", address);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let catalog: Value = serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(catalog["workspace"], context["workspace"]);
    assert_eq!(catalog["result"][0], serde_json::to_value(&bundle).unwrap());
    let pins_path = format!(
        "/api/workspaces/main/experiences/{}/pins",
        record["experience"]["id"].as_str().unwrap()
    );
    let pins = serde_json::json!({"request_id":"http-pins", "expected_state":edited["result"]["value"]["state_token"], "references":[bundle.reference], "context":{"reason":"Match firmware parser", "summary":"Pin helper 2.0", "triggering_feedback":null}});
    let pinned = mutate(address, "POST", &pins_path, pins.clone());
    assert_eq!(
        pinned["result"]["value"]["experience"]["bundle_references"],
        pins["references"]
    );
    assert_eq!(
        mutate(address, "POST", &pins_path, pins.clone())["result"]["replayed"],
        true
    );
    let mut invalid = pins.clone();
    invalid["request_id"] = "invalid-pins".into();
    invalid["expected_state"] = pinned["result"]["value"]["state_token"].clone();
    invalid["references"][0]["version"] = "missing".into();
    assert!(mutation_response(address, "POST", &pins_path, invalid).contains("not_found"));
    let mut stale = pins.clone();
    stale["request_id"] = "stale-pins".into();
    assert!(mutation_response(address, "POST", &pins_path, stale).contains("stale_state"));
    let mut cosmetic = pins;
    cosmetic["request_id"] = "cosmetic-pins".into();
    cosmetic["change"] = "textual_correction".into();
    assert!(mutation_response(address, "POST", &pins_path, cosmetic).contains("invalid_input"));
    let lifecycle_path = format!("/api/workspaces/main/experiences/{}/lifecycle", admitted.id);
    let retirement = serde_json::json!({
        "request_id": "http-remove", "expected_state": detail["result"]["state_token"],
        "target": "retired", "reason": "Superseded; retain analysis evidence"
    });
    let retired = mutate(address, "POST", &lifecycle_path, retirement.clone());
    assert_eq!(retired["workspace"], context["workspace"]);
    assert_eq!(
        retired["result"]["value"]["experience"]["lifecycle"],
        "retired"
    );
    assert_eq!(
        retired["result"]["value"]["experience"]["lifecycle_reason"],
        retirement["reason"]
    );
    let replay = mutate(address, "POST", &lifecycle_path, retirement.clone());
    assert_eq!(replay["result"]["replayed"], true);
    assert_eq!(replay["result"]["value"], retired["result"]["value"]);
    let mut stale = retirement.clone();
    stale["request_id"] = serde_json::json!("http-stale");
    stale["target"] = serde_json::json!("active");
    let response = mutation_response(address, "POST", &lifecycle_path, stale);
    assert!(response.starts_with("HTTP/1.1 409"), "{response}");
    assert!(response.contains("stale_state"));
    let mut invalid = retirement;
    invalid["request_id"] = serde_json::json!("http-blank-reason");
    invalid["expected_state"] = retired["result"]["value"]["state_token"].clone();
    invalid["target"] = serde_json::json!("active");
    invalid["reason"] = serde_json::json!("   ");
    let response = mutation_response(address, "POST", &lifecycle_path, invalid);
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    assert_eq!(
        workspace.read(admitted.id).unwrap().unwrap().lifecycle,
        daedamnesis::LifecycleState::Retired
    );
    let response = get(
        address,
        "/api/workspaces/main/experiences?page_size=0",
        address,
    );
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    assert_eq!(
        std::fs::read(root.path().join("daedamnesis/workspaces.json")).unwrap(),
        before
    );

    let fresh = root.path().join("fresh");
    let response = mutate(
        address,
        "POST",
        "/api/workspaces/initialize",
        serde_json::json!({"name":"fresh", "path":fresh}),
    );
    assert_eq!(response["result"]["name"], "fresh");
    assert_eq!(
        response["workspace"],
        serde_json::json!(fresh.canonicalize().unwrap())
    );
    let response = mutate(
        address,
        "DELETE",
        "/api/workspaces/main/registration",
        serde_json::json!({}),
    );
    assert_eq!(response["result"]["name"], "main");
    assert_eq!(
        registry.selected().unwrap(),
        Some(knowledge.canonicalize().unwrap())
    );
    let response = mutate(
        address,
        "POST",
        "/api/workspaces/register",
        serde_json::json!({"name":"register", "path":knowledge}),
    );
    assert_eq!(response["result"]["name"], "register");
    assert_eq!(
        response["workspace"],
        serde_json::json!(knowledge.canonicalize().unwrap())
    );
    assert_eq!(registry.list().unwrap().workspaces.len(), 2);
    let response = mutate(
        address,
        "DELETE",
        "/api/workspaces/register/registration",
        serde_json::json!({}),
    );
    assert_eq!(response["result"]["name"], "register");

    // Reusing the alias must fail before route parsing or any knowledge operation.
    let replacement = Workspace::initialize(root.path().join("replacement")).unwrap();
    registry
        .register_for_gui("main", root.path().join("replacement"))
        .unwrap();
    let original_before = workspace.export().unwrap();
    let replacement_before = replacement.export().unwrap();
    let binding = format!("X-Daedamnesis-Workspace: {}\r\n", context["workspace"]);
    let routes = [
        ("GET", "context"),
        ("GET", "experiences"),
        ("GET", "experiences/invalid"),
        ("GET", "bundles"),
        ("GET", "reports"),
        ("GET", "reports/live"),
        ("GET", "reports/invalid"),
        ("GET", "experiences/invalid/report-metrics"),
        ("GET", "feedback/invalid"),
        ("POST", "experiences"),
        ("POST", "experiences/invalid/edit"),
        ("POST", "experiences/invalid/lifecycle"),
        ("POST", "experiences/invalid/permanent-delete"),
        ("POST", "experiences/invalid/pins"),
        ("POST", "reports/invalid/complete"),
        ("POST", "reports/invalid/corrections"),
        ("POST", "reports/invalid/interpretations"),
        ("POST", "feedback/invalid/triage"),
    ];
    for (method, route) in routes {
        let path = format!("/api/workspaces/main/{route}");
        let response = if method == "GET" {
            get(
                address,
                &path,
                &format!("{address}\r\n{}", binding.trim_end()),
            )
        } else {
            mutation_response_with_binding(address, method, &path, serde_json::json!({}), &binding)
        };
        assert!(
            response.starts_with("HTTP/1.1 409"),
            "{method} {path}: {response}"
        );
        assert!(response.contains("workspace_changed"), "{response}");
    }
    assert_eq!(workspace.export().unwrap(), original_before);
    assert_eq!(replacement.export().unwrap(), replacement_before);
    // A mismatch wins even when the replacement cannot be opened: no core recovery or reads occur.
    std::fs::rename(
        root.path().join("replacement"),
        root.path().join("moved-replacement"),
    )
    .unwrap();
    let response = get(
        address,
        "/api/workspaces/main/context",
        &format!("{address}\r\n{}", binding.trim_end()),
    );
    assert!(response.starts_with("HTTP/1.1 409"), "{response}");
    assert!(response.contains("workspace_changed"));

    let response = get(address, "/api/workspaces", "unrelated.example");
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
    let response = get(
        address,
        "/api/workspaces",
        &format!("{address}\r\nOrigin: http://unrelated.example"),
    );
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
}
