//! One running copy at a time. A second launch (Explorer's "Send with Quick
//! Share" starts one per file) hands its arguments to the first and exits.

use std::io::Write;

use tokio::io::AsyncReadExt;
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::runtime::Handle;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

fn pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!(r"\\.\pipe\QuickShare-Native-{user}")
}

/// Pass the arguments to a copy that's already running. True if there was one.
pub fn forward(args: &[String]) -> bool {
    let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(pipe_name()) else {
        return false;
    };
    // Let the running copy bring its window to the front
    unsafe {
        let _ = AllowSetForegroundWindow(u32::MAX);
    }
    pipe.write_all(args.join("\n").as_bytes()).is_ok()
}

/// Listen for later launches. `on_args` runs on a background thread.
pub fn serve(
    runtime: &Handle,
    on_args: impl Fn(Vec<String>) + Send + Sync + 'static,
) -> std::io::Result<()> {
    let name = pipe_name();
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&name)?;

    runtime.spawn(async move {
        loop {
            if server.connect().await.is_err() {
                break;
            }
            let connected = server;
            server = match ServerOptions::new().reject_remote_clients(true).create(&name) {
                Ok(next) => next,
                Err(e) => {
                    log::error!("Couldn't listen for other launches: {e}");
                    break;
                }
            };

            let mut text = String::new();
            let mut reader = connected.take(64 * 1024);
            if reader.read_to_string(&mut text).await.is_ok() {
                on_args(text.split('\n').map(str::to_owned).collect());
            }
        }
    });
    Ok(())
}
