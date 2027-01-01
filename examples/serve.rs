//! Only the server, without a window; for trying the page in a browser.
//! cargo run --example serve -- <port> <empty directory> [claude directory]
use faust::auth::load_or_create_token;
use faust::server::{serve, Config, Hub, Shell};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Claude Code in its terminals runs this program for its events.
    if std::env::args().nth(1).as_deref() == Some("speak-hook") {
        faust::speak::hook();
        return Ok(());
    }
    let mut args = std::env::args().skip(1);
    let port: u16 = args.next().expect("port").parse()?;
    let dir = PathBuf::from(args.next().expect("directory"));
    let claude_dir = args.next().map_or_else(|| dir.join(".claude"), PathBuf::from);
    let shell = Shell::zsh(&dir.join("zsh"))?;
    let token = load_or_create_token(&dir.join("token"))?;
    let hub = Hub::new(Config { token: token.clone(), shell, claude_dir, settings: dir.join("config.toml"), cwd: dir });
    hub.watch_claude(true, true);
    let listener = serve(hub, ([127, 0, 0, 1], port).into()).await?;
    println!("http://{}/#t={token}", listener.addr);
    Ok(listener.task.await?)
}
