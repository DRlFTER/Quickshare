//! Test sender: `qs-receive send <ip:port> <file>...`
//! Plays the phone's role so the receiving side can be tested on one machine.

use anyhow::bail;
use rqs_lib::channel::ChannelDirection;
use rqs_lib::{OutboundPayload, SendInfo, State, Visibility, RQS};

pub async fn run(mut args: Vec<String>) -> Result<(), anyhow::Error> {
    if args.len() < 2 {
        bail!("usage: qs-receive send <ip:port> <file>...");
    }
    let addr = args.remove(0);
    tracing_subscriber::fmt()
        .with_env_filter("warn,rqs_lib::hdl=info,rqs_lib::hdl::outbound=info")
        .init();

    let mut rqs = RQS::new(Visibility::Invisible, None, None);
    let (sender, _ble) = rqs.run().await?;
    let mut events = rqs.message_sender.subscribe();

    sender
        .send(SendInfo {
            id: addr.clone(),
            name: "Test target".to_owned(),
            addr,
            ob: OutboundPayload::Files(args),
        })
        .await?;

    let mut last = None;
    loop {
        let message = match events.recv().await {
            Ok(m) => m,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        if message.direction != ChannelDirection::LibToFront {
            continue;
        }
        let Some(state) = message.state else { continue };
        if last.as_ref() != Some(&state) {
            let pin = message.meta.and_then(|m| m.pin_code).unwrap_or_default();
            println!("{state:?} {pin}");
        }
        match state {
            State::Finished | State::Rejected | State::Cancelled | State::Disconnected => break,
            _ => last = Some(state),
        }
    }

    rqs.stop().await;
    Ok(())
}

/// `qs-receive find`: list the devices we could send to, for three minutes.
pub async fn find() -> Result<(), anyhow::Error> {
    tracing_subscriber::fmt()
        .with_env_filter("warn,rqs_lib::hdl::blea_windows=info")
        .init();

    let mut rqs = RQS::new(Visibility::Invisible, None, None);
    rqs.run().await?;
    let (found, mut devices) = tokio::sync::broadcast::channel(16);
    rqs.discovery(found)?;
    println!("Looking for devices...");

    let until = tokio::time::sleep(std::time::Duration::from_secs(180));
    tokio::pin!(until);
    loop {
        tokio::select! {
            _ = &mut until => break,
            Ok(d) = devices.recv() => match d.name {
                Some(name) => println!("found: {name} at {} ({:?})", d.id, d.rtype),
                None => println!("gone: {}", d.id),
            },
        }
    }

    rqs.stop().await;
    Ok(())
}
