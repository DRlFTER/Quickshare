//! Milestone 1 test receiver: advertise over mDNS, accept a transfer from the
//! console, save it to Downloads. The tray app will replace this later.

#[macro_use]
extern crate log;

use std::io::Write;

use rqs_lib::channel::{ChannelAction, ChannelDirection, ChannelMessage};
use rqs_lib::{State, Visibility, RQS};

#[path = "diag.rs"]
mod diag;
#[path = "send.rs"]
mod send;

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    if std::env::args().nth(1).as_deref() == Some("diag") {
        return diag::run().await;
    }
    if std::env::args().nth(1).as_deref() == Some("find") {
        return send::find().await;
    }
    if std::env::args().nth(1).as_deref() == Some("send") {
        return send::run(std::env::args().skip(2).collect()).await;
    }

    if std::env::var("RUST_LOG").is_err() {
        std::env::set_var(
            "RUST_LOG",
            "info,mdns_sd=error,polling=error,btleplug=warn",
        );
    }
    tracing_subscriber::fmt::init();

    let mut rqs = RQS::new(Visibility::Visible, None, None);
    rqs.run().await?;

    println!();
    println!("Visible as \"{}\". On your phone: Share > Quick Share, and pick this PC.", device_label());
    println!("Phone visibility must be set to Everyone. Ctrl+C to quit.");
    println!();

    let sender = rqs.message_sender.clone();
    let mut rx = rqs.message_sender.subscribe();

    tokio::spawn(async move {
        loop {
            let msg = match rx.recv().await {
                Ok(m) => m,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            if msg.direction != ChannelDirection::LibToFront {
                continue;
            }
            match msg.state {
                Some(State::WaitingForUserConsent) => {
                    let meta = msg.meta.clone().unwrap_or_default();
                    let from = meta.source.map(|s| s.name).unwrap_or_else(|| "unknown".into());
                    println!("\n=== Incoming from {from} ===");
                    println!("PIN: {}", meta.pin_code.unwrap_or_default());
                    if let Some(files) = meta.files {
                        for f in files {
                            println!("  file: {f}");
                        }
                        println!("  total: {}", human(meta.total_bytes));
                    }
                    if let Some(t) = meta.text_description {
                        println!("  text: {t}");
                    }

                    println!("  (answer in the popup window)");

                    // One popup per request, on its own thread, so a stale
                    // request never blocks a newer one.
                    let mut body = format!("{from} wants to send you:\n\n");
                    let meta = msg.meta.clone().unwrap_or_default();
                    if let Some(files) = &meta.files {
                        for f in files.iter().take(8) {
                            body.push_str(&format!("  • {f}\n"));
                        }
                        if files.len() > 8 {
                            body.push_str(&format!("  … and {} more\n", files.len() - 8));
                        }
                        body.push_str(&format!("\nTotal: {}\n", human(meta.total_bytes)));
                    }
                    if let Some(t) = &meta.text_description {
                        body.push_str(&format!("  {t}\n"));
                    }
                    body.push_str(&format!(
                        "\nPIN: {}\nCheck that it matches your phone.\n",
                        meta.pin_code.unwrap_or_default()
                    ));
                    let fast = meta.wifi_pause.clone();
                    match &fast {
                        Some(p) => body.push_str(&format!(
                            "\nYes: accept, faster. This PC leaves {} until it's done \
                             (about {} s instead of {} s).\nNo: accept.\nCancel: decline.",
                            p.network, p.secs_paused, p.secs_shared
                        )),
                        None => body.push_str("\nAccept?"),
                    }

                    let sender = sender.clone();
                    let id = msg.id.clone();
                    tokio::spawn(async move {
                        let three = fast.is_some();
                        let answer = tokio::task::spawn_blocking(move || ask("Quick Share", &body, three))
                            .await
                            .unwrap_or(Answer::Decline);
                        let _ = sender.send(ChannelMessage {
                            id,
                            direction: ChannelDirection::FrontToLib,
                            action: Some(match answer {
                                Answer::Fast => ChannelAction::AcceptTransferFast,
                                Answer::Accept => ChannelAction::AcceptTransfer,
                                Answer::Decline => ChannelAction::RejectTransfer,
                            }),
                            ..Default::default()
                        });
                    });
                }
                Some(State::ReceivingFiles) => {
                    if let Some(m) = &msg.meta {
                        if m.total_bytes > 0 {
                            print!(
                                "\r  {} / {} ({:.0}%)   ",
                                human(m.ack_bytes),
                                human(m.total_bytes),
                                m.ack_bytes as f64 * 100.0 / m.total_bytes as f64
                            );
                            let _ = std::io::stdout().flush();
                        }
                    }
                }
                Some(State::Finished) => {
                    let m = msg.meta.unwrap_or_default();
                    if let Some(text) = m.text_payload {
                        println!("\nReceived text: {text}");
                    } else {
                        println!("\nDone. Saved to {}", m.destination.unwrap_or_default());
                    }
                }
                Some(State::Rejected) => println!("Rejected."),
                Some(State::Cancelled) => println!("\nCancelled by sender."),
                Some(State::Disconnected) => println!("\nDisconnected."),
                _ => {}
            }
        }
    });

    let _ = tokio::signal::ctrl_c().await;
    info!("Stopping service.");
    rqs.stop().await;
    Ok(())
}

#[derive(Clone, Copy)]
enum Answer {
    /// Accept and pause Wi-Fi (only offered when `three`)
    Fast,
    Accept,
    Decline,
}

/// Yes/No, or with `three` Yes (faster) / No (accept) / Cancel (decline).
#[cfg(windows)]
fn ask(title: &str, body: &str, three: bool) -> Answer {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDNO, IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
        MB_YESNOCANCEL,
    };
    let buttons = if three { MB_YESNOCANCEL } else { MB_YESNO };
    let r = unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(body),
            &HSTRING::from(title),
            buttons | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
        )
    };
    match (r, three) {
        (IDYES, true) => Answer::Fast,
        (IDYES, false) | (IDNO, true) => Answer::Accept,
        _ => Answer::Decline,
    }
}

#[cfg(not(windows))]
fn ask(_title: &str, body: &str, three: bool) -> Answer {
    print!("{body} [{}] ", if three { "f/y/N" } else { "y/N" });
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    match line.trim().to_ascii_lowercase().as_str() {
        "f" if three => Answer::Fast,
        "y" => Answer::Accept,
        _ => Answer::Decline,
    }
}

fn device_label() -> String {
    std::env::var("QS_DEVICE_NAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| hostname::get().ok().and_then(|h| h.into_string().ok()))
        .unwrap_or_else(|| "this PC".into())
}

fn human(b: u64) -> String {
    let units = ["B", "KB", "MB", "GB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", units[i])
}
