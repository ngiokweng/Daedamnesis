use daedamnesis::*;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Command, Stdio},
    time::Duration,
};

fn get(address: &str, route: &str) -> (String, Value) {
    let mut socket = TcpStream::connect(address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        socket,
        "GET {route} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    let (header, body) = response.split_once("\r\n\r\n").unwrap();
    (
        header.into(),
        serde_json::from_str(body).unwrap_or(Value::Null),
    )
}

fn complete(address: &str, route: &str, input: &Value) -> (String, Value) {
    let mut socket = TcpStream::connect(address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let body = input.to_string();
    write!(socket, "POST {route} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    let (header, body) = response.split_once("\r\n\r\n").unwrap();
    (
        header.into(),
        serde_json::from_str(body).unwrap_or(Value::Null),
    )
}
struct Host(std::process::Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn http_permanent_delete_preserves_workspace_stale_and_retry_contracts() {
    let local = tempfile::tempdir().unwrap();
    let alpha = local.path().join("alpha");
    let beta = local.path().join("beta");
    let workspace = Workspace::initialize(&alpha).unwrap();
    Workspace::initialize(&beta).unwrap();
    let registry = WorkspaceRegistry::at(local.path().join("daedamnesis"));
    registry.add("alpha", &alpha).unwrap();
    registry.add("beta", &beta).unwrap();
    let draft = ExperienceDraft {
        title: "Delete".into(),
        content: "Inspect imports".into(),
        applicability: Applicability::default(),
        tags: vec![],
    };
    let disposable = workspace.admit(draft.clone(), Review::Human).unwrap();
    let retained = workspace.admit(draft, Review::Human).unwrap();
    workspace
        .declare_conflict(disposable.id, retained.id, "Disagreement".into())
        .unwrap();
    let fresh = workspace
        .admit(
            ExperienceDraft {
                title: "Fresh".into(),
                content: "Unused".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let current = workspace.read_current(fresh.id).unwrap().unwrap();
    let mut host = Host(
        Command::new(env!("CARGO_BIN_EXE_ddm"))
            .args(["gui", "--no-open", "--port", "0"])
            .env("LOCALAPPDATA", local.path())
            .env("XDG_DATA_HOME", local.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(host.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let ready: Value = serde_json::from_str(&line).unwrap();
    let address = ready["result"]["url"]
        .as_str()
        .unwrap()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let route = format!(
        "/api/workspaces/alpha/experiences/{}/permanent-delete",
        fresh.id
    );
    let input = json!({"request_id":"delete-http","expected_state":current.state_token});
    assert!(
        complete(address, &route.replace("/alpha/", "/beta/"), &input)
            .0
            .starts_with("HTTP/1.1 404")
    );
    let (header, result) = complete(address, &route, &input);
    assert!(header.starts_with("HTTP/1.1 200"), "{header}: {result}");
    assert_eq!(result["workspace"], json!(alpha.canonicalize().unwrap()));
    assert_eq!(result["result"]["value"]["status"], "deleted");
    assert_eq!(
        complete(address, &route, &input).1["result"]["replayed"],
        true
    );
    assert!(
        get(address, &route.replace("/permanent-delete", ""))
            .0
            .starts_with("HTTP/1.1 404")
    );
    let current = workspace.read_current(retained.id).unwrap().unwrap();
    let route = format!(
        "/api/workspaces/alpha/experiences/{}/permanent-delete",
        retained.id
    );
    workspace
        .update_content(
            retained.id,
            "Changed".into(),
            ContentChange::TextualCorrection,
        )
        .unwrap();
    assert!(
        complete(
            address,
            &route,
            &json!({"request_id":"stale","expected_state":current.state_token})
        )
        .0
        .starts_with("HTTP/1.1 409")
    );
    let current = workspace.read_current(retained.id).unwrap().unwrap();
    let result = complete(
        address,
        &route,
        &json!({"request_id":"blocked","expected_state":current.state_token}),
    )
    .1;
    assert_eq!(result["result"]["value"]["status"], "referenced");
    assert_eq!(
        result["result"]["value"]["references"][0]["collection"],
        "conflicts"
    );
    Workspace::open(&alpha).unwrap().export().unwrap();
}
