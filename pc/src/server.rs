//! Servidor: WebSocket cifrado (control y pantalla) y descubrimiento por UDP.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use mandopc_core::crypto;
use mandopc_core::proto::*;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, Notify};
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;

use crate::capture::{Monitor, Screens};
use crate::input::Input;
use crate::security::{is_local_address, Devices, Identity, Pairing};

/// Tiempo total para cifrar, saludar e identificarse.
const AUTH_TIMEOUT: Duration = Duration::from_secs(8);
/// El movil envia algo al menos cada pocos segundos; sin nada, la conexion esta muerta.
const IDLE_TIMEOUT: Duration = Duration::from_secs(25);
/// Conexiones sin identificar, en total y por direccion. Al pasarse se corta la mas antigua:
/// quien ocupe huecos sin identificarse no puede dejar fuera al movil de verdad.
const MAX_WAITING: usize = 32;
const MAX_WAITING_PER_ADDRESS: usize = 4;
/// Cada cuanto se comprueba si cambiaron los monitores.
const MONITOR_CHECK: Duration = Duration::from_secs(1);
const MAX_MESSAGE: usize = 64 * 1024;

pub struct Server {
    pub name: String,
    pub identity: Identity,
    pub pairing: Pairing,
    pub devices: Devices,
    input: Arc<dyn Input>,
    screens: Arc<dyn Screens>,
    port: AtomicU32,
    /// Conexiones identificadas: numero -> (id del movil, aviso para cortarla).
    sessions: Mutex<HashMap<u64, (String, Arc<Notify>)>>,
    /// Conexiones que aun no se identifican, de la mas antigua a la mas nueva.
    waiting: Mutex<Vec<(u64, IpAddr, Arc<Notify>)>>,
    next_session: AtomicU64,
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_rustls::server::TlsStream<TcpStream>>;

enum Outgoing {
    Message(Message),
    Close,
}

fn json(message: &ServerMsg) -> Message {
    // Estos tipos siempre se pueden serializar.
    Message::Text(serde_json::to_string(message).unwrap_or_default().into())
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Server {
    pub fn new(
        folder: &Path,
        name: String,
        input: Arc<dyn Input>,
        screens: Arc<dyn Screens>,
    ) -> Result<Arc<Self>> {
        let identity = Identity::load_or_create(folder)?;
        Ok(Arc::new(Server {
            name,
            pairing: Pairing::new(identity.fingerprint),
            devices: Devices::load(folder),
            identity,
            input,
            screens,
            port: AtomicU32::new(0),
            sessions: Mutex::new(HashMap::new()),
            waiting: Mutex::new(Vec::new()),
            next_session: AtomicU64::new(1),
        }))
    }

    pub fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed) as u16
    }

    pub fn connected(&self) -> Vec<String> {
        locked(&self.sessions).values().map(|(id, _)| id.clone()).collect()
    }

    /// Quita un movil y corta su conexion.
    pub fn revoke(&self, id: &str) -> Result<()> {
        let removed = self.devices.remove(id);
        self.disconnect(id);
        removed
    }

    fn disconnect(&self, id: &str) {
        for (device, cut) in locked(&self.sessions).values() {
            if device == id {
                cut.notify_one();
            }
        }
    }

    /// Anota una conexion sin identificar y corta la que sobre.
    fn admit(&self, number: u64, address: IpAddr) -> Arc<Notify> {
        let cut = Arc::new(Notify::new());
        let mut waiting = locked(&self.waiting);
        waiting.push((number, address, cut.clone()));
        let same = waiting.iter().filter(|(_, ip, _)| *ip == address).count();
        let extra = if same > MAX_WAITING_PER_ADDRESS {
            waiting.iter().position(|(_, ip, _)| *ip == address)
        } else {
            (waiting.len() > MAX_WAITING).then_some(0)
        };
        if let Some(index) = extra {
            waiting.remove(index).2.notify_one();
        }
        cut
    }

    fn identified(&self, number: u64) {
        locked(&self.waiting).retain(|(n, _, _)| *n != number);
    }

    /// Abre los puertos y atiende en segundo plano. Devuelve el puerto TCP usado.
    pub async fn start(self: &Arc<Self>, host: Ipv4Addr, port: u16, discovery_port: u16) -> Result<u16> {
        #[allow(deprecated)] // ring: suficiente aqui y mucho mas facil de compilar que aws-lc.
        let provider = Arc::new(ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.identity.cert_der.clone())],
                PrivatePkcs8KeyDer::from(self.identity.key_der.clone()).into(),
            )?;
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind((host, port))
            .await
            .with_context(|| format!("no se pudo abrir el puerto {port}"))?;
        let port = listener.local_addr()?.port();
        self.port.store(port as u32, Ordering::Relaxed);

        // Sin descubrimiento el movil aun puede conectarse escribiendo la IP.
        if let Ok(udp) = UdpSocket::bind((host, discovery_port)).await {
            tokio::spawn(self.clone().announce(udp));
        }

        let server = self.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, address)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                if !is_local_address(address.ip()) {
                    continue;
                }
                let number = server.next_session.fetch_add(1, Ordering::Relaxed);
                let cut = server.admit(number, address.ip());
                let (server, acceptor) = (server.clone(), acceptor.clone());
                tokio::spawn(async move {
                    // Una conexion que falla no afecta a las demas.
                    let entered = tokio::select! {
                        _ = cut.notified() => None,
                        entered = timeout(AUTH_TIMEOUT, server.authenticate(stream, acceptor)) => {
                            entered.ok().and_then(Result::ok).flatten()
                        }
                    };
                    server.identified(number);
                    if let Some((socket, device)) = entered {
                        let _ = server.session(number, socket, device).await;
                    }
                });
            }
        });
        Ok(port)
    }

    async fn announce(self: Arc<Self>, udp: UdpSocket) {
        let mut buffer = [0u8; 64];
        loop {
            let Ok((length, from)) = udp.recv_from(&mut buffer).await else {
                // En Windows un destino inalcanzable aparece como error de lectura.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if &buffer[..length] != DISCOVERY_QUERY || !is_local_address(from.ip()) {
                continue;
            }
            let reply = Announcement {
                app: "mandopc".into(),
                name: self.name.clone(),
                port: self.port(),
                fp: crypto::hex(&self.identity.fingerprint),
            };
            if let Ok(data) = serde_json::to_vec(&reply) {
                let _ = udp.send_to(&data, from).await;
            }
        }
    }

    /// Devuelve la conexion y el movil, o `None` si no supo identificarse. Quien llama limita
    /// el tiempo total.
    async fn authenticate(
        &self,
        stream: TcpStream,
        acceptor: TlsAcceptor,
    ) -> Result<Option<(Socket, String)>> {
        stream.set_nodelay(true)?;
        let tls = acceptor.accept(stream).await?;
        let mut limits = WebSocketConfig::default();
        limits.max_message_size = Some(MAX_MESSAGE);
        limits.max_frame_size = Some(MAX_MESSAGE);
        // Un navegador siempre envia Origin y la app no: asi ninguna pagina web puede entrar.
        #[allow(clippy::result_large_err)]
        let check = |request: &Request, response: Response| {
            if request.headers().contains_key("origin") || request.uri().path() != "/ws" {
                let mut denied = ErrorResponse::new(None);
                *denied.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::FORBIDDEN;
                return Err(denied);
            }
            Ok(response)
        };
        let mut socket = tokio_tungstenite::accept_hdr_async_with_config(tls, check, Some(limits)).await?;

        // Hasta identificarse no se acepta ninguna orden.
        let nonce = crypto::hex(&crypto::random::<16>());
        socket
            .send(json(&ServerMsg::Hello {
                name: self.name.clone(),
                nonce: nonce.clone(),
                version: env!("CARGO_PKG_VERSION").into(),
            }))
            .await?;
        let first = socket.next().await.context("sin saludo")??;
        let Message::Text(first) = first else { bail!("saludo no valido") };
        let device = match serde_json::from_str(&first)? {
            ClientMsg::Pair { device, nonce: client_nonce, proof } => {
                match self.pairing.verify(&nonce, &client_nonce, &proof) {
                    Some(answer) => {
                        let (id, token) = self.devices.add(&device)?;
                        socket
                            .send(json(&ServerMsg::Paired { id: id.clone(), token, proof: answer }))
                            .await?;
                        Some(id)
                    }
                    None => None,
                }
                .ok_or("pair")
            }
            ClientMsg::Auth { id, token } => {
                if self.devices.check(&id, &token) {
                    Ok(id)
                } else {
                    Err("auth")
                }
            }
            _ => bail!("orden sin autenticar"),
        };
        match device {
            Ok(id) => Ok(Some((socket, id))),
            Err(code) => {
                tokio::time::sleep(Duration::from_millis(800)).await;
                socket.send(json(&ServerMsg::Error { code: code.into() })).await?;
                socket.close(None).await?;
                Ok(None)
            }
        }
    }

    async fn session(self: Arc<Self>, number: u64, socket: Socket, device: String) -> Result<()> {
        let (mut sink, mut source) = socket.split();
        let monitors = self.screens.monitors();
        sink.send(json(&ServerMsg::Ready { name: self.name.clone(), monitors: describe(&monitors) })).await?;

        let (sender, mut queue) = mpsc::channel::<Outgoing>(8);
        let writer = tokio::spawn(async move {
            while let Some(Outgoing::Message(message)) = queue.recv().await {
                // Si el movil deja de leer, no se espera para siempre.
                if !matches!(timeout(IDLE_TIMEOUT, sink.send(message)).await, Ok(Ok(()))) {
                    break;
                }
            }
            let _ = timeout(Duration::from_secs(2), sink.close()).await;
        });

        // Una sola conexion por movil: la nueva reemplaza a la que hubiera quedado colgada.
        self.disconnect(&device);
        let cut = Arc::new(Notify::new());
        locked(&self.sessions).insert(number, (device.clone(), cut.clone()));
        let mut session = Session::new(self.clone(), monitors, sender.clone());
        let mut writer = writer;
        loop {
            let message = tokio::select! {
                // Movil revocado o reemplazado por una conexion nueva.
                _ = cut.notified() => break,
                // Termina el escritor: conexion rota.
                _ = &mut writer => break,
                message = timeout(IDLE_TIMEOUT, source.next()) => message,
            };
            let Ok(Some(Ok(message))) = message else { break };
            // Puede haberse revocado justo antes de registrar la sesion.
            if !self.devices.exists(&device) {
                break;
            }
            match message {
                Message::Text(text) => {
                    if let Ok(message) = serde_json::from_str::<ClientMsg>(&text) {
                        session.handle(message).await;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        locked(&self.sessions).remove(&number);
        drop(session);
        let _ = sender.try_send(Outgoing::Close);
        if !writer.is_finished() && timeout(Duration::from_secs(3), &mut writer).await.is_err() {
            writer.abort();
        }
        Ok(())
    }
}

#[derive(Default)]
struct StreamState {
    view: Mutex<Option<View>>,
    pending: AtomicU32,
    stop: AtomicBool,
}

fn describe(monitors: &[Monitor]) -> Vec<MonitorInfo> {
    monitors.iter().map(|m| MonitorInfo { w: m.width, h: m.height }).collect()
}

/// Monitores de la sesion, que pueden cambiar mientras el movil esta conectado.
struct Layout {
    screens: Arc<dyn Screens>,
    state: Mutex<(Vec<Monitor>, Instant)>,
}

impl Layout {
    /// Lista actual y, si acaba de cambiar, el aviso para el movil.
    fn current(&self) -> (Vec<Monitor>, Option<ServerMsg>) {
        let mut state = locked(&self.state);
        let mut notice = None;
        if state.1.elapsed() >= MONITOR_CHECK {
            state.1 = Instant::now();
            let now = self.screens.monitors();
            // Sin ninguno (pantallas apagandose) se conserva la lista anterior.
            if !now.is_empty() && now != state.0 {
                notice = Some(ServerMsg::Monitors { monitors: describe(&now) });
                state.0 = now;
            }
        }
        (state.0.clone(), notice)
    }
}

/// Estado de un movil ya autenticado.
struct Session {
    server: Arc<Server>,
    layout: Arc<Layout>,
    sender: mpsc::Sender<Outgoing>,
    held: Vec<Button>,
    movement: (f32, f32),
    wheel: (f32, f32),
    stream: Option<Arc<StreamState>>,
}

/// Acumula los decimales para que los movimientos lentos no se pierdan.
fn whole(rest: &mut (f32, f32), dx: f32, dy: f32, limit: f32) -> (i32, i32) {
    let safe = |v: f32| if v.is_finite() { v.clamp(-limit, limit) } else { 0.0 };
    rest.0 += safe(dx);
    rest.1 += safe(dy);
    let result = (rest.0.trunc(), rest.1.trunc());
    rest.0 -= result.0;
    rest.1 -= result.1;
    (result.0 as i32, result.1 as i32)
}

fn monitor_point(monitor: Monitor, x: f32, y: f32) -> (i32, i32) {
    let place = |value: f32, size: u32| (value.clamp(0.0, 1.0) * (size - 1) as f32).round() as i32;
    (monitor.left + place(x, monitor.width), monitor.top + place(y, monitor.height))
}

impl Session {
    fn new(server: Arc<Server>, monitors: Vec<Monitor>, sender: mpsc::Sender<Outgoing>) -> Self {
        let layout =
            Layout { screens: server.screens.clone(), state: Mutex::new((monitors, Instant::now())) };
        Session {
            server,
            layout: Arc::new(layout),
            sender,
            held: Vec::new(),
            movement: (0.0, 0.0),
            wheel: (0.0, 0.0),
            stream: None,
        }
    }

    async fn handle(&mut self, message: ClientMsg) {
        let input = self.server.input.clone();
        match message {
            ClientMsg::Move { dx, dy } => {
                let (x, y) = whole(&mut self.movement, dx, dy, 2000.0);
                if (x, y) != (0, 0) {
                    input.move_by(x, y);
                }
            }
            ClientMsg::Scroll { dx, dy } => {
                let (x, y) = whole(&mut self.wheel, dx, dy, 2400.0);
                if (x, y) != (0, 0) {
                    input.scroll(x, y);
                }
            }
            ClientMsg::Point { m, x, y } => {
                let (monitors, notice) = self.layout.current();
                if let Some(notice) = notice {
                    let _ = self.sender.try_send(Outgoing::Message(json(&notice)));
                }
                if let Some(&monitor) = monitors.get(m as usize) {
                    if x.is_finite() && y.is_finite() {
                        let (px, py) = monitor_point(monitor, x, y);
                        input.move_to(px, py);
                    }
                }
            }
            ClientMsg::Button { b, a } => match a {
                Press::Down => {
                    if !self.held.contains(&b) {
                        self.held.push(b);
                    }
                    input.button(b, true);
                }
                Press::Up => {
                    self.held.retain(|&held| held != b);
                    input.button(b, false);
                }
                Press::Click | Press::Double => {
                    for _ in 0..if a == Press::Double { 2 } else { 1 } {
                        input.button(b, true);
                        input.button(b, false);
                    }
                    self.held.retain(|&held| held != b);
                }
            },
            ClientMsg::Text { s } => {
                let text: String = s.chars().take(MAX_TEXT).collect();
                input.text(&text);
            }
            ClientMsg::Key { k, mods } => input.key(&k.to_lowercase(), mods),
            ClientMsg::Media { k } => input.media(k),
            ClientMsg::Power { a } => {
                // Apagar y suspender pueden tardar: fuera del hilo de red.
                let _ = tokio::task::spawn_blocking(move || input.power(a)).await;
            }
            ClientMsg::Screen { view } => self.screen(view),
            ClientMsg::Ack => {
                if let Some(stream) = &self.stream {
                    let _ =
                        stream.pending.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
                }
            }
            ClientMsg::Pair { .. } | ClientMsg::Auth { .. } => {}
        }
    }

    fn screen(&mut self, view: Option<View>) {
        let monitors = self.layout.current().0.len();
        let Some(view) = view.filter(|_| monitors > 0) else {
            self.stop_stream();
            return;
        };
        let view = view.clamped(monitors);
        if let Some(stream) = &self.stream {
            *locked(&stream.view) = Some(view);
            return;
        }
        let stream = Arc::new(StreamState::default());
        *locked(&stream.view) = Some(view);
        self.stream = Some(stream.clone());
        let (screens, input) = (self.server.screens.clone(), self.server.input.clone());
        let (layout, sender) = (self.layout.clone(), self.sender.clone());
        // La captura usa objetos graficos que deben quedarse en su propio hilo.
        std::thread::spawn(move || {
            let mut capture = screens.capture();
            let mut cursor = None;
            let mut failing = false;
            while !stream.stop.load(Ordering::Relaxed) && !sender.is_closed() {
                let started = Instant::now();
                let Some(view) = *locked(&stream.view) else { break };
                let (monitors, notice) = layout.current();
                if let Some(notice) = notice {
                    if sender.blocking_send(Outgoing::Message(json(&notice))).is_err() {
                        break;
                    }
                }
                // Si se desconecto el monitor que se veia, se pasa al principal.
                let Some(&monitor) = monitors.get(view.monitor as usize).or(monitors.first()) else { break };
                let (x, y) = input.cursor();
                let position = (x - monitor.left, y - monitor.top, view.monitor);
                if cursor != Some(position) {
                    cursor = Some(position);
                    let visible = (0..monitor.width as i32).contains(&position.0)
                        && (0..monitor.height as i32).contains(&position.1);
                    let message = ServerMsg::Cursor {
                        x: position.0 as f32 / monitor.width as f32,
                        y: position.1 as f32 / monitor.height as f32,
                        visible,
                    };
                    if sender.blocking_send(Outgoing::Message(json(&message))).is_err() {
                        break;
                    }
                }
                if stream.pending.load(Ordering::SeqCst) >= MAX_PENDING_FRAMES {
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }
                match capture.frame(monitor, view) {
                    Ok(frame) => {
                        failing = false;
                        if let Some(frame) = frame {
                            stream.pending.fetch_add(1, Ordering::SeqCst);
                            if sender.blocking_send(Outgoing::Message(Message::Binary(frame.into()))).is_err()
                            {
                                break;
                            }
                        }
                    }
                    Err(_) => {
                        // Pantalla bloqueada o aviso de administrador (UAC).
                        if !failing {
                            let notice = ServerMsg::Notice {
                                msg: "El PC no permite ver la pantalla ahora (bloqueo o aviso de administrador)".into(),
                            };
                            if sender.blocking_send(Outgoing::Message(json(&notice))).is_err() {
                                break;
                            }
                        }
                        failing = true;
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
                let period = Duration::from_secs(1) / view.fps as u32;
                std::thread::sleep(period.saturating_sub(started.elapsed()).max(Duration::from_millis(2)));
            }
        });
    }

    fn stop_stream(&mut self) {
        if let Some(stream) = self.stream.take() {
            stream.stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop_stream();
        // Nunca dejar un boton pulsado si se corta la conexion.
        for button in self.held.drain(..) {
            self.server.input.button(button, false);
        }
    }
}

/// Direccion IPv4 con la que el movil puede llegar a este PC, o `None` sin red.
pub fn local_address() -> Option<IpAddr> {
    let usable = |ip: IpAddr| matches!(ip, IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified());
    // `connect` en UDP no envia nada: solo elige la interfaz de salida.
    let routed = std::net::UdpSocket::bind("0.0.0.0:0").ok().and_then(|probe| {
        probe.connect("192.0.2.1:9").ok()?;
        Some(probe.local_addr().ok()?.ip())
    });
    routed.filter(|&ip| usable(ip)).or_else(|| {
        // Una red local sin salida a internet: se pregunta por el nombre del equipo.
        let name = std::env::var("COMPUTERNAME").ok()?;
        let found = std::net::ToSocketAddrs::to_socket_addrs(&(name.as_str(), 0)).ok()?;
        found.map(|a| a.ip()).find(|&ip| usable(ip))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_and_points() {
        let mut rest = (0.0, 0.0);
        assert_eq!(whole(&mut rest, 0.6, 0.0, 100.0), (0, 0));
        assert_eq!(whole(&mut rest, 0.6, f32::NAN, 100.0), (1, 0));
        assert_eq!(whole(&mut rest, 1e9, -3.0, 100.0), (100, -3));
        let monitor = Monitor { left: 1920, top: 6, width: 1280, height: 720 };
        assert_eq!(monitor_point(monitor, 1.0, 0.0), (3199, 6));
        assert_eq!(monitor_point(monitor, -4.0, 9.0), (1920, 725));
    }
}
