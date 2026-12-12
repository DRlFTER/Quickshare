use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast::Sender;
use tokio::sync::mpsc::Receiver;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::channel::{ChannelAction, ChannelDirection, ChannelMessage};
use crate::errors::AppError;
use crate::hdl::{InboundRequest, OutboundPayload, OutboundRequest, State};
use crate::utils::RemoteDeviceInfo;

const INNER_NAME: &str = "TcpServer";
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
/// Enough in flight for ~50 MB/s at 80 ms round trip
const SEND_BUFFER: usize = 4 * 1024 * 1024;

#[derive(Debug, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SendInfo {
    pub id: String,
    pub name: String,
    pub addr: String,
    pub ob: OutboundPayload,
}

pub struct TcpServer {
    endpoint_id: [u8; 4],
    tcp_listener: TcpListener,
    sender: Sender<ChannelMessage>,
    connect_receiver: Receiver<SendInfo>,
}

impl TcpServer {
    pub fn new(
        endpoint_id: [u8; 4],
        tcp_listener: TcpListener,
        sender: Sender<ChannelMessage>,
        connect_receiver: Receiver<SendInfo>,
    ) -> Result<Self, anyhow::Error> {
        Ok(Self {
            endpoint_id,
            tcp_listener,
            sender,
            connect_receiver,
        })
    }

    pub async fn run(&mut self, ctk: CancellationToken) -> Result<(), anyhow::Error> {
        info!("{INNER_NAME}: service starting");

        loop {
            let cctk = ctk.clone();

            tokio::select! {
                _ = ctk.cancelled() => {
                    info!("{INNER_NAME}: tracker cancelled, breaking");
                    break;
                }
                Some(i) = self.connect_receiver.recv() => {
                    info!("{INNER_NAME}: sending to {}", i.addr);
                    // On its own task, so sending never blocks receiving
                    let endpoint_id = self.endpoint_id;
                    let sender = self.sender.clone();
                    tokio::spawn(async move {
                        let id = i.id.clone();
                        if let Err(e) = connect(endpoint_id, sender.clone(), cctk, i).await {
                            error!("{INNER_NAME}: error sending: {e}");
                            disconnected(&sender, id);
                        }
                    });
                }
                r = self.tcp_listener.accept() => {
                    match r {
                        Ok((socket, remote_addr)) => {
                            info!("{INNER_NAME}: new client: {remote_addr}");
                            // Small protocol frames (handshake, keep-alive
                            // replies) go out at once instead of waiting on Nagle
                            let _ = socket.set_nodelay(true);
                            let esender = self.sender.clone();
                            let csender = self.sender.clone();

                            tokio::spawn(async move {
                                let mut ir = InboundRequest::new(socket, remote_addr.to_string(), csender);

                                loop {
                                    match ir.handle().await {
                                        Ok(_) => {},
                                        Err(e) => match e.downcast_ref() {
                                            Some(AppError::NotAnError) => break,
                                            None => {
                                                if ir.state.state == State::Initial {
                                                    break;
                                                }

                                                if ir.state.state != State::Finished {
                                                    disconnected(&esender, remote_addr.to_string());
                                                }
                                                error!("{INNER_NAME}: error while handling client: {e} ({:?})", ir.state.state);
                                                break;
                                            }
                                        },
                                    }
                                }
                            });
                        },
                        Err(err) => {
                            error!("{INNER_NAME}: error accepting: {}", err);
                            break;
                        }
                    }
                }
            }
        }

        Ok(())
    }
}

fn disconnected(sender: &Sender<ChannelMessage>, id: String) {
    let _ = sender.send(ChannelMessage {
        id,
        direction: ChannelDirection::LibToFront,
        state: Some(State::Disconnected),
        ..Default::default()
    });
}

/// Resolves when the user cancels the transfer `id`.
async fn cancel_for(commands: &mut tokio::sync::broadcast::Receiver<ChannelMessage>, id: &str) {
    use tokio::sync::broadcast::error::RecvError;
    loop {
        match commands.recv().await {
            Ok(m) => {
                if m.direction == ChannelDirection::FrontToLib
                    && m.id == id
                    && m.action == Some(ChannelAction::CancelTransfer)
                {
                    return;
                }
            }
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => std::future::pending().await,
        }
    }
}

/// Run one outgoing transfer to completion. An `Err` means it never got going.
async fn connect(
    endpoint_id: [u8; 4],
    sender: Sender<ChannelMessage>,
    ctk: CancellationToken,
    si: SendInfo,
) -> Result<(), anyhow::Error> {
    let mut commands = sender.subscribe();
    let connecting = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(si.addr.clone()));
    let socket = tokio::select! {
        socket = connecting => {
            let socket = socket??;
            let _ = socket.set_nodelay(true);
            // Windows gives a socket 64 KB to send from and doesn't grow it for
            // non-blocking sockets, so only 64 KB is ever in flight: ~7.5 MB/s
            // on a fast Wi-Fi link with a few ms round trip (measured 2026-12-12,
            // 700 MB in 93 s with the radio free; receiving the same file: 14 s)
            let raw = socket2::SockRef::from(&socket);
            let _ = raw.set_send_buffer_size(SEND_BUFFER);
            info!("{INNER_NAME}: send buffer {} KB", raw.send_buffer_size().unwrap_or(0) / 1024);
            socket
        },
        _ = cancel_for(&mut commands, &si.id) => {
            let _ = sender.send(ChannelMessage {
                id: si.id,
                direction: ChannelDirection::LibToFront,
                state: Some(State::Cancelled),
                ..Default::default()
            });
            return Ok(());
        }
    };

    let mut or = OutboundRequest::new(
        endpoint_id,
        socket,
        si.id.clone(),
        sender.clone(),
        si.ob,
        RemoteDeviceInfo {
            device_type: crate::DeviceType::Unknown,
            name: si.name,
        },
    );

    // Send connection request
    or.send_connection_request().await?;
    // Send UKEY init
    or.send_ukey2_client_init().await?;

    loop {
        tokio::select! {
            _ = ctk.cancelled() => {
                info!("{INNER_NAME}: tracker cancelled, breaking");
                break;
            },
            r = or.handle() => {
                if let Err(e) = r {
                    match e.downcast_ref() {
                        Some(AppError::NotAnError) => break,
                        None => {
                            if !matches!(
                                or.state.state,
                                State::Finished | State::Cancelled | State::Rejected
                            ) {
                                disconnected(&sender, si.id.clone());
                            }
                            error!("{INNER_NAME}: error while handling client: {e} ({:?})", or.state.state);
                            break;
                        }
                    }
                }
            }
        }
    }

    Ok(())
}
