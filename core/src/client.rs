//! Cliente del movil: descubrimiento, conexion TLS con huella fijada y vinculacion.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::{timeout, Instant};
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::crypto::{ring, verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{self, ClientConfig, DigitallySignedStruct, SignatureScheme};
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use crate::crypto;
use crate::proto::{Announcement, ClientMsg, MonitorInfo, ServerMsg, DISCOVERY_PORT, DISCOVERY_QUERY};

pub type Socket = WebSocketStream<TlsStream<TcpStream>>;

const STEP: Duration = Duration::from_secs(8);

/// Un PC con el que ya se vinculo este movil.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Credentials {
    pub id: String,
    pub token: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone)]
pub enum Login {
    Pair { code: String, device: String },
    Saved(Credentials),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// El codigo no es correcto o ya caduco.
    BadCode,
    /// El PC ya no reconoce este movil.
    Revoked,
    /// El certificado no es el guardado: otro equipo, o MandoPC reinstalado.
    OtherCertificate,
    Network(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::BadCode => f.write_str("Código incorrecto o caducado"),
            Failure::Revoked => f.write_str("El PC ya no reconoce este móvil. Vincúlalo de nuevo"),
            Failure::OtherCertificate => f.write_str("La identidad del PC cambió. Vincúlalo de nuevo"),
            Failure::Network(detail) => write!(f, "No se pudo conectar: {detail}"),
        }
    }
}

impl std::error::Error for Failure {}

pub struct Connected {
    pub socket: Socket,
    pub name: String,
    pub monitors: Vec<MonitorInfo>,
    pub credentials: Credentials,
}

/// Acepta unicamente el certificado fijado. Al vincular aun no hay huella: se anota la
/// vista y la valida despues la prueba del codigo.
#[derive(Debug)]
struct Pinned {
    expected: Option<Vec<u8>>,
    seen: Arc<Mutex<Option<[u8; 32]>>>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fingerprint = crypto::sha256(end_entity);
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(fingerprint);
        match &self.expected {
            Some(expected) if expected.as_slice() != fingerprint => {
                Err(rustls::Error::General("huella distinta".into()))
            }
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

fn network<E: std::fmt::Display>(error: E) -> Failure {
    Failure::Network(error.to_string())
}

pub async fn send(socket: &mut Socket, message: &ClientMsg) -> Result<()> {
    let text = serde_json::to_string(message)?;
    socket.send(Message::Text(text.into())).await.context("conexion cerrada")
}

async fn receive(socket: &mut Socket) -> Result<ServerMsg> {
    loop {
        let message = timeout(STEP, socket.next())
            .await
            .context("el PC no responde")?
            .ok_or_else(|| anyhow!("el PC cerro la conexion"))??;
        match message {
            Message::Text(text) => return Ok(serde_json::from_str(&text)?),
            Message::Close(_) => bail!("el PC cerro la conexion"),
            _ => {}
        }
    }
}

/// `address` admite "ip", "ip:puerto" o un nombre de equipo.
pub async fn connect(address: &str, login: Login) -> Result<Connected, Failure> {
    let address = address.trim();
    let target =
        if address.contains(':') { address.to_string() } else { format!("{address}:{}", crate::proto::PORT) };
    let expected = match &login {
        Login::Saved(c) => Some(crypto::unhex(&c.fingerprint).ok_or(Failure::OtherCertificate)?),
        Login::Pair { .. } => None,
    };
    let tcp = timeout(STEP, TcpStream::connect(&target))
        .await
        .map_err(|_| Failure::Network("sin respuesta (revisa la red y el cortafuegos)".into()))?
        .map_err(network)?;
    tcp.set_nodelay(true).map_err(network)?;

    let seen = Arc::new(Mutex::new(None));
    #[allow(deprecated)] // ring: suficiente aqui y mucho mas facil de compilar que aws-lc.
    let provider = Arc::new(ring::default_provider());
    let verifier = Pinned { expected: expected.clone(), seen: seen.clone(), provider: provider.clone() };
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(network)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let name = ServerName::try_from("mandopc").map_err(network)?;
    let handshake = timeout(STEP, TlsConnector::from(Arc::new(config)).connect(name, tcp))
        .await
        .map_err(|_| Failure::Network("el cifrado no respondio".into()))?;
    let seen = *seen.lock().unwrap_or_else(|e| e.into_inner());
    let tls = match handshake {
        Ok(tls) => tls,
        Err(error) => {
            return Err(match (seen, &expected) {
                (Some(seen), Some(expected)) if expected.as_slice() != seen => Failure::OtherCertificate,
                _ => network(error),
            })
        }
    };
    let fingerprint = seen.ok_or_else(|| Failure::Network("sin certificado".into()))?;

    let mut limits = WebSocketConfig::default();
    limits.max_message_size = Some(8 * 1024 * 1024);
    limits.max_frame_size = Some(8 * 1024 * 1024);
    let (mut socket, _) = timeout(
        STEP,
        tokio_tungstenite::client_async_with_config(format!("wss://{target}/ws"), tls, Some(limits)),
    )
    .await
    .map_err(|_| Failure::Network("el PC no responde".into()))?
    .map_err(network)?;

    let ServerMsg::Hello { nonce: server_nonce, .. } = receive(&mut socket).await.map_err(network)? else {
        return Err(Failure::Network("respuesta inesperada".into()));
    };

    let credentials = match login {
        Login::Saved(credentials) => {
            let auth = ClientMsg::Auth { id: credentials.id.clone(), token: credentials.token.clone() };
            send(&mut socket, &auth).await.map_err(network)?;
            credentials
        }
        Login::Pair { code, device } => {
            let key = crypto::pairing_key(&crypto::normalize_code(&code), &fingerprint);
            let nonce = crypto::hex(&crypto::random::<16>());
            let proof = crypto::proof(&key, "client", &server_nonce, &nonce);
            let pair = ClientMsg::Pair { device, nonce: nonce.clone(), proof };
            send(&mut socket, &pair).await.map_err(network)?;
            match receive(&mut socket).await.map_err(network)? {
                ServerMsg::Paired { id, token, proof }
                    if crypto::verify(&key, "server", &server_nonce, &nonce, &proof) =>
                {
                    Credentials { id, token, fingerprint: crypto::hex(&fingerprint) }
                }
                _ => return Err(Failure::BadCode),
            }
        }
    };

    match receive(&mut socket).await.map_err(network)? {
        ServerMsg::Ready { name, monitors } => Ok(Connected { socket, name, monitors, credentials }),
        ServerMsg::Error { code } if code == "auth" => Err(Failure::Revoked),
        _ => Err(Failure::Network("respuesta inesperada".into())),
    }
}

/// Pregunta por UDP quien tiene MandoPC en la red.
pub async fn discover(wait: Duration) -> Result<Vec<(SocketAddr, Announcement)>> {
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    socket.set_broadcast(true)?;
    let mut targets = vec![Ipv4Addr::BROADCAST];
    // Tambien la difusion de la subred /24 propia: algunos routers filtran la global.
    if let Ok(probe) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if probe.connect("192.0.2.1:9").is_ok() {
            if let Ok(SocketAddr::V4(local)) = probe.local_addr() {
                let [a, b, c, _] = local.ip().octets();
                targets.push(Ipv4Addr::new(a, b, c, 255));
            }
        }
    }
    for target in targets {
        // Una puede fallar (sin red); basta con que salga la otra.
        let _ = socket.send_to(DISCOVERY_QUERY, SocketAddrV4::new(target, DISCOVERY_PORT)).await;
    }
    let mut found: Vec<(SocketAddr, Announcement)> = Vec::new();
    let mut buffer = [0u8; 1024];
    let end = Instant::now() + wait;
    while let Ok(Ok((length, from))) = tokio::time::timeout_at(end, socket.recv_from(&mut buffer)).await {
        let Ok(reply) = serde_json::from_slice::<Announcement>(&buffer[..length]) else { continue };
        if reply.app == "mandopc" && !found.iter().any(|(_, a)| a.fp == reply.fp) {
            found.push((SocketAddr::new(from.ip(), reply.port), reply));
        }
    }
    Ok(found)
}
