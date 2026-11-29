//! Bucle de una conexion abierta: envia ordenes, recibe pantalla y vigila que siga viva.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{interval, timeout, Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::Message;

use crate::client::Socket;
use crate::proto::{ClientMsg, ServerMsg};

const PING: Duration = Duration::from_secs(5);
const SILENCE: Duration = Duration::from_secs(16);

pub enum Event {
    Frame(Vec<u8>),
    Server(ServerMsg),
}

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// La aplicacion cerro el canal de ordenes.
    Closed,
    Lost,
}

pub async fn run(
    mut socket: Socket,
    commands: &mut UnboundedReceiver<ClientMsg>,
    mut event: impl FnMut(Event),
) -> End {
    let mut ping = interval(PING);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = Instant::now();
    loop {
        let outgoing = tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else {
                    let _ = timeout(Duration::from_secs(1), socket.close(None)).await;
                    return End::Closed;
                };
                match serde_json::to_string(&command) {
                    Ok(text) => Message::Text(text.into()),
                    Err(_) => continue,
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > SILENCE {
                    return End::Lost;
                }
                Message::Ping(Default::default())
            }
            incoming = socket.next() => {
                heard = Instant::now();
                match incoming {
                    Some(Ok(Message::Binary(data))) => event(Event::Frame(data.into())),
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(message) = serde_json::from_str(&text) {
                            event(Event::Server(message));
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return End::Lost,
                    Some(Ok(_)) => {}
                }
                continue;
            }
        };
        if !matches!(timeout(SILENCE, socket.send(outgoing)).await, Ok(Ok(()))) {
            return End::Lost;
        }
    }
}
