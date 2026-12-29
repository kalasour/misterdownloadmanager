//! MDM's log says why the server refused a request, and never what the caller sent: not the
//! secret (right or wrong), an address, a header, a folder or a file's name. A test of its own:
//! it takes the process's log.

use std::io::Write;
use std::sync::{Arc, Mutex};

use mdm_aria2::{Config, Server, Status};
use mdm_ipc::aria2::{Answer, Ask, Global, Snapshot};
use serde_json::{Value, json};

const SECRET: &str = "private-secret-0123456789";

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// An app that refuses every add for its folder, as MDM does an add-on's.
struct App;

impl mdm_aria2::rpc::Backend for App {
    fn ask(&self, ask: Ask) -> Option<Answer> {
        Some(match ask {
            Ask::List => Answer::Snapshot(Snapshot {
                rows: Vec::new(),
                global: Global::default(),
            }),
            _ => Answer::Error(
                "dir: from a web page, a browser add-on or the local network, it must be one of \
                 MDM's download folders"
                    .into(),
            ),
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_says_why_a_request_was_refused() {
    let log = Captured::default();
    let sink = log.clone();
    // As MDM logs by default: this crate at info.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || sink.clone())
        .with_ansi(false)
        .init();

    mdm_remote::loopback_only(true);
    let server = Server::new(
        tokio::runtime::Handle::current(),
        Arc::new(App),
        "0.0.0-test",
    );
    server.apply(Config {
        on: true,
        port: 0,
        secret: SECRET.into(),
        ..Default::default()
    });
    let Status::Listening(addrs) = server.status() else {
        panic!("not listening: {:?}", server.status());
    };
    let at = format!("http://{}", addrs[0]);
    let http = reqwest::Client::new();
    let dir = if cfg!(windows) {
        "C:\\private-folder"
    } else {
        "/private-folder"
    };
    let add = json!({
        "jsonrpc": "2.0",
        "id": "private-id",
        "method": "aria2.addUri",
        "params": [
            format!("token:{SECRET}"),
            ["https://private-host.example/private-file?sig=private-sig"],
            {"dir": dir, "out": "private-name", "header": ["Cookie: private-cookie"]},
        ],
    });
    // The answer the program gets names it as before.
    let r = http
        .post(format!("{at}/jsonrpc"))
        .body(add.to_string())
        .send()
        .await
        .unwrap();
    let r: Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
    assert!(r["error"]["message"].as_str().unwrap().starts_with("dir: "));
    // Refused before it is read: a web page, another path.
    let page = http
        .post(format!("{at}/jsonrpc"))
        .header("Origin", "https://private-page.example")
        .body(add.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), 403);
    let path = http
        .post(format!("{at}/private-path"))
        .send()
        .await
        .unwrap();
    assert_eq!(path.status(), 404);
    // A wrong secret, last: its caller is paced after it.
    http.post(format!("{at}/jsonrpc"))
        .body(
            json!({"id": 1, "method": "aria2.getVersion", "params": ["token:private-guess"]})
                .to_string(),
        )
        .send()
        .await
        .unwrap();
    server.stop();

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    for want in [
        "refused aria2.addUri, option dir: from a web page, a browser add-on or the local network, \
         it must be one of MDM's download folders",
        "refused a request (403): web pages may not call MDM",
        "refused a request (404): the path is not /jsonrpc",
        "refused aria2.getVersion: a wrong secret",
    ] {
        assert!(log.contains(want), "{want}\n{log}");
    }
    assert!(!log.contains("private-"), "{log}");
}
