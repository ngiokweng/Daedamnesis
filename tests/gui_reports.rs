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
fn http_reads_cli_registered_pending_report_in_explicit_workspace() {
    let local = tempfile::tempdir().unwrap();
    let alpha = local.path().join("alpha");
    let beta = local.path().join("beta");
    let workspace = Workspace::initialize(&alpha).unwrap();
    Workspace::initialize(&beta).unwrap();
    let registry = WorkspaceRegistry::at(local.path().join("daedamnesis"));
    registry.add("alpha", &alpha).unwrap();
    registry.add("beta", &beta).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "HTTP report".into(),
                content: "Preserve the exact selected method".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let selection = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let input = json!({"request_id":"http-evidence","selection":{"source":"current","experience_id":experience.id,"content_id":selection.content_id,"statistics_group":selection.statistics_group},"agent":"agent-one","task":"imports","session":"one","reason":"Inspect imported runtime"});
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(&alpha)
        .args(["report", "start"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let started: Value = serde_json::from_slice(&output.stdout).unwrap();
    let id = started["result"]["report"]["id"].as_str().unwrap();
    let mut host = Host(
        Command::new(env!("CARGO_BIN_EXE_ddm"))
            .args(["gui", "--no-open", "--port", "0"])
            .env("LOCALAPPDATA", local.path())
            .env("XDG_DATA_HOME", local.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = host.0.stdout.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(stdout).read_line(&mut line).map(|_| line);
        let _ = send.send(result);
    });
    let ready: Value = serde_json::from_str(
        &receive
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let address = ready["result"]["url"]
        .as_str()
        .unwrap()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let (header, list) = get(
        address,
        "/api/workspaces/alpha/reports?agent=agent-one&page_size=1",
    );
    assert!(header.starts_with("HTTP/1.1 200"), "{header}");
    assert_eq!(list["workspace"], json!(alpha.canonicalize().unwrap()));
    assert_eq!(list["result"]["total"], 1);
    assert_eq!(list["result"]["items"][0]["status"], "pending");
    let (_, detail) = get(address, &format!("/api/workspaces/alpha/reports/{id}"));
    assert_eq!(
        detail["result"]["snapshot"]["selection"]["experience"]["content"],
        "Preserve the exact selected method"
    );
    assert!(
        get(address, &format!("/api/workspaces/beta/reports/{id}"))
            .0
            .starts_with("HTTP/1.1 404")
    );
    assert_eq!(
        get(address, "/api/workspaces/beta/reports").1["result"]["total"],
        0
    );
    assert!(
        get(address, "/api/workspaces/alpha/reports?page_size=0")
            .0
            .starts_with("HTTP/1.1 400")
    );
    assert_eq!(registry.list().unwrap().current.as_deref(), Some("alpha"));
    let (header, live) = get(
        address,
        "/api/workspaces/alpha/reports/live?agent=agent-one&page_size=1",
    );
    assert!(header.starts_with("HTTP/1.1 200"), "{header}");
    assert_eq!(live["result"]["page"]["total"], 1);
    assert_eq!(live["result"]["new_activity"], 0);
    let cursor = live["result"]["activity_cursor"].as_u64().unwrap();
    let finish = json!({"request_id":"http-completion","outcome":"inconclusive"});
    let route = format!("/api/workspaces/alpha/reports/{id}/complete");
    let (header, completed) = complete(address, &route, &finish);
    assert!(header.starts_with("HTTP/1.1 200"), "{header}: {completed}");
    assert_eq!(completed["result"]["value"]["status"], "inconclusive");
    let retry = complete(address, &route, &finish).1;
    assert_eq!(retry["result"]["replayed"], true);
    assert_eq!(retry["result"]["value"], completed["result"]["value"]);
    assert!(
        complete(
            address,
            &route,
            &json!({"request_id":"http-completion", "outcome":"success"})
        )
        .0
        .starts_with("HTTP/1.1 409")
    );
    assert!(
        complete(address, &route.replace("/alpha/", "/beta/"), &finish)
            .0
            .starts_with("HTTP/1.1 404")
    );
    let (_, frozen) = get(
        address,
        &format!("/api/workspaces/alpha/reports/live?cursor={cursor}&status=pending"),
    );
    assert_eq!(frozen["result"]["new_activity"], 1);
    assert_eq!(frozen["result"]["page"]["items"][0]["status"], "pending");
    assert_eq!(
        get(address, "/api/workspaces/beta/reports/live").1["result"]["page"]["total"],
        0
    );
    let (_, metrics) = get(
        address,
        &format!(
            "/api/workspaces/alpha/experiences/{}/report-metrics",
            experience.id
        ),
    );
    assert_eq!(metrics["result"]["lifetime"]["usage"], 1);
    assert_eq!(metrics["result"]["lifetime"]["inconclusive"], 1);
    let (_, page) = get(address, "/api/workspaces/alpha/experiences");
    assert_eq!(
        page["result"]["items"][0]["report_metrics"],
        metrics["result"]
    );
    let mut input: ReportStart = serde_json::from_value({
        let mut start = input.clone();
        start.as_object_mut().unwrap().remove("request_id");
        start
    })
    .unwrap();
    input.reason = "Failure requiring review".into();
    let failed = workspace
        .start_report("http-failed-start", input)
        .unwrap()
        .value;
    let route = format!("/api/workspaces/alpha/reports/{}/complete", failed.id);
    let request = json!({"request_id":"http-failure","outcome":"failure","feedback":{"analysis_context":"Packed PE","initial_category":"experience_content_error","observation":"Compiler mismatch","trace_id":null,"external_result":null}});
    let (header, completion) = complete(address, &route, &request);
    assert!(header.starts_with("HTTP/1.1 200"), "{header}: {completion}");
    assert_eq!(
        complete(address, &route, &request).1["result"]["replayed"],
        true
    );
    let feedback_id = completion["result"]["value"]["completion"]["feedback_id"]
        .as_str()
        .unwrap();
    let triage =
        json!({"request_id":"http-triage","triage":{"unresolved":{"reason":"Need reproduction"}}});
    let triage_route = format!("/api/workspaces/alpha/feedback/{feedback_id}/triage");
    assert!(
        complete(address, &triage_route, &triage)
            .0
            .starts_with("HTTP/1.1 200")
    );
    assert!(
        complete(address, &triage_route.replace("/alpha/", "/beta/"), &triage)
            .0
            .starts_with("HTTP/1.1 404")
    );
    let review = json!({"request_id":"http-review","reviewer":"Human analyst","interpretation":"Evidence insufficient"});
    let route = format!(
        "/api/workspaces/alpha/reports/{}/interpretations",
        failed.id
    );
    assert!(
        complete(address, &route, &review)
            .0
            .starts_with("HTTP/1.1 200")
    );
    assert_eq!(
        complete(address, &route, &review).1["result"]["replayed"],
        true
    );
    let detail = get(
        address,
        &format!("/api/workspaces/alpha/reports/{}", failed.id),
    )
    .1;
    assert_eq!(
        detail["result"]["linked_feedback"][0]["feedback"]["triage"],
        triage["triage"]
    );
    assert_eq!(detail["result"]["linked_feedback"][0]["trace"], Value::Null);
    assert_eq!(
        detail["result"]["report"]["completion"]["outcome"],
        "failure"
    );
    assert_eq!(
        detail["result"]["report"]["interpretations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let original_cursor =
        get(address, "/api/workspaces/alpha/reports/live").1["result"]["activity_cursor"]
            .as_u64()
            .unwrap();
    let correction = json!({"request_id":"http-correct","agent":"agent-one","reason":"Reproduction succeeded","outcome":"success"});
    let correction_route = format!("/api/workspaces/alpha/reports/{}/corrections", failed.id);
    let (header, corrected) = complete(address, &correction_route, &correction);
    assert!(header.starts_with("HTTP/1.1 200"), "{header}: {corrected}");
    assert_eq!(corrected["result"]["value"]["status"], "success");
    assert_eq!(
        corrected["result"]["value"]["completion"]["outcome"],
        "failure"
    );
    assert_eq!(
        complete(address, &correction_route, &correction).1["result"]["replayed"],
        true
    );
    assert!(
        complete(
            address,
            &correction_route.replace("/alpha/", "/beta/"),
            &correction
        )
        .0
        .starts_with("HTTP/1.1 404")
    );
    let historical_route = format!(
        "/api/workspaces/alpha/reports/{}?cursor={original_cursor}",
        failed.id
    );
    let historical = get(address, &historical_route).1;
    assert_eq!(historical["result"]["report"]["status"], "failure");
    assert!(
        historical["result"]["report"]["corrections"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let mut failure_correction = request.clone();
    failure_correction["request_id"] = json!("http-correct-failure");
    failure_correction["agent"] = json!("agent-one");
    failure_correction["reason"] = json!("A second reproduction failed");
    let (header, corrected) = complete(address, &correction_route, &failure_correction);
    assert!(header.starts_with("HTTP/1.1 200"), "{header}: {corrected}");
    assert_eq!(
        get(address, &historical_route).1["result"]["linked_feedback"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let updated = workspace
        .update_content(
            experience.id,
            "Revised method".into(),
            ContentChange::MeaningfulRevision(RevisionContext {
                reason: "Method changed".into(),
                summary: "Revised imports".into(),
                triggering_feedback: None,
            }),
        )
        .unwrap();
    let (_, totals) = get(
        address,
        &format!(
            "/api/workspaces/alpha/experiences/{}/report-metrics",
            experience.id
        ),
    );
    assert_eq!(
        totals["result"]["statistics_group"],
        json!(updated.statistics_group)
    );
    assert_eq!(totals["result"]["lifetime"]["usage"], 2);
    assert_eq!(totals["result"]["current_group"]["usage"], 0);
    for (group, total) in [
        (experience.statistics_group, 2),
        (updated.statistics_group, 0),
    ] {
        for route in ["reports", "reports/live"] {
            let (header, response) = get(
                address,
                &format!(
                    "/api/workspaces/alpha/{route}?experience_id={}&statistics_group={group}",
                    experience.id
                ),
            );
            assert!(header.starts_with("HTTP/1.1 200"), "{header}: {response}");
            let page = if route.ends_with("live") {
                &response["result"]["page"]
            } else {
                &response["result"]
            };
            assert_eq!(page["total"], total);
        }
    }
}
