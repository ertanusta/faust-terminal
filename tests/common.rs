#![allow(dead_code)]
use base64::{engine::general_purpose::STANDARD, Engine};
use faust::server::{serve, Config, Hub, Shell};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio_tungstenite::tungstenite::Message;

pub const TOKEN: &str = "test-token";
pub type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub async fn start(shell: Shell, cwd: &std::path::Path) -> SocketAddr { start_hub(shell, cwd).await.0 }

pub async fn start_hub(shell: Shell, cwd: &std::path::Path) -> (SocketAddr, Arc<Hub>) {
    let hub: Arc<Hub> = Hub::new(Config {
        token: TOKEN.into(), shell, cwd: cwd.into(), claude_dir: cwd.join(".claude"), settings: cwd.join("config.toml"),
    });
    (serve(hub.clone(), "127.0.0.1:0".parse().unwrap()).await.unwrap().addr, hub)
}

pub struct Client { pub ws: Socket, pub screen: String, pub frames: usize }

impl Client {
    pub async fn connect(addr: SocketAddr, token: &str) -> Client {
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await.unwrap();
        let mut c = Client { ws, screen: String::new(), frames: 0 };
        c.send(json!({"t":"auth","token":token})).await;
        c
    }
    pub async fn send(&mut self, v: Value) {
        self.ws.send(Message::text(v.to_string())).await.unwrap();
    }
    /// The next message; terminal output collects in `screen`. None if the connection closes.
    pub async fn next(&mut self) -> Option<Value> {
        loop {
            let m = tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await
                .unwrap_or_else(|_| panic!("timed out; screen: {:?}", self.screen))?.ok()?;
            // Output: 4 bytes of pane number, then raw bytes.
            if let Message::Binary(b) = &m {
                self.frames += 1;
                self.screen.push_str(&String::from_utf8_lossy(&b[4..]));
                return Some(json!({"t": "out", "id": u32::from_be_bytes(b[..4].try_into().unwrap())}));
            }
            let Message::Text(text) = m else { continue };
            let v: Value = serde_json::from_str(&text).unwrap();
            let parts = match v["t"].as_str() {
                Some("replay") => v["parts"].as_array().cloned().unwrap_or_default(),
                _ => vec![],
            };
            for part in parts {
                let bytes = STANDARD.decode(part["d"].as_str().unwrap()).unwrap();
                self.screen.push_str(&String::from_utf8_lossy(&bytes));
            }
            return Some(v);
        }
    }
    pub async fn until(&mut self, kind: &str) -> Value {
        loop {
            let v = self.next().await.expect("connection closed");
            if v["t"] == kind { return v; }
        }
    }
    pub async fn see(&mut self, needle: &str) {
        while !self.screen.contains(needle) { self.next().await.expect("connection closed"); }
    }
    /// Opens a new tab and returns the pane number.
    pub async fn new_tab(&mut self) -> u64 {
        self.send(json!({"t":"new_tab","cols":120,"rows":30})).await;
        loop {
            let s = self.until("state").await;
            let found = s["tabs"].as_array().unwrap().iter().find(|t| t["id"] == s["active"]).cloned();
            if let Some(t) = found { return t["panes"][0].as_u64().unwrap(); }
        }
    }
    /// The tab a pane is in; asks for a new state by activating the tab that is active anyway.
    pub async fn tab_of(&mut self, pane: u64) -> u64 {
        self.send(json!({"t":"activate","tab":0})).await;
        let s = self.until("state").await;
        s["tabs"].as_array().unwrap().iter().find(|t| t["panes"].as_array().unwrap().contains(&json!(pane))).unwrap()["id"].as_u64().unwrap()
    }
    pub async fn input(&mut self, id: u64, d: &str) {
        self.send(json!({"t":"in","id":id,"d":d})).await;
    }
}
