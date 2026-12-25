//! El cliente real del movil contra el servidor real, con raton y pantalla falsos.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use futures_util::StreamExt;
use mandopc::capture::{Capture, Monitor, Screens};
use mandopc::input::Input;
use mandopc::server::Server;
use mandopc_core::client::{connect, send, Connected, Credentials, Failure, Login, Socket};
use mandopc_core::proto::*;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
struct FakeInput(Mutex<Vec<String>>);

impl FakeInput {
    fn add(&self, call: String) {
        self.0.lock().unwrap().push(call);
    }

    async fn wait(&self, count: usize) -> Vec<String> {
        for _ in 0..300 {
            if self.0.lock().unwrap().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.0.lock().unwrap().clone()
    }
}

impl Input for FakeInput {
    fn move_by(&self, dx: i32, dy: i32) {
        self.add(format!("move {dx} {dy}"));
    }
    fn move_to(&self, x: i32, y: i32) {
        self.add(format!("to {x} {y}"));
    }
    fn cursor(&self) -> (i32, i32) {
        (960, 540)
    }
    fn button(&self, button: Button, down: bool) {
        self.add(format!("button {button:?} {down}"));
    }
    fn scroll(&self, dx: i32, dy: i32) {
        self.add(format!("scroll {dx} {dy}"));
    }
    fn text(&self, text: &str) {
        self.add(format!("text {text}"));
    }
    fn key(&self, name: &str, mods: u8) {
        self.add(format!("key {name} {mods}"));
    }
    fn media(&self, key: Media) {
        self.add(format!("media {key:?}"));
    }
    fn power(&self, action: Power) {
        self.add(format!("power {action:?}"));
    }
}

#[derive(Default)]
struct FakeScreens(std::sync::atomic::AtomicBool);
struct FakeCapture;

impl Capture for FakeCapture {
    fn frame(&mut self, _: Monitor, _: View) -> Result<Option<Vec<u8>>> {
        Ok(Some(vec![1, 2, 3]))
    }
}

impl Screens for FakeScreens {
    fn monitors(&self) -> Vec<Monitor> {
        if self.0.load(std::sync::atomic::Ordering::SeqCst) {
            return vec![Monitor { left: 0, top: 0, width: 800, height: 600 }];
        }
        vec![
            Monitor { left: 0, top: 0, width: 1920, height: 1080 },
            Monitor { left: 1920, top: 6, width: 1280, height: 720 },
        ]
    }
    fn capture(&self) -> Box<dyn Capture> {
        Box::new(FakeCapture)
    }
}

struct Fixture {
    server: Arc<Server>,
    input: Arc<FakeInput>,
    screens: Arc<FakeScreens>,
    address: String,
    folder: std::path::PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn start() -> Fixture {
    let unique = mandopc_core::crypto::hex(&mandopc_core::crypto::random::<8>());
    let folder = std::env::temp_dir().join(format!("mandopc-test-{unique}"));
    std::fs::create_dir_all(&folder).unwrap();
    let input = Arc::new(FakeInput::default());
    let screens = Arc::new(FakeScreens::default());
    let server = Server::new(&folder, "PRUEBA".into(), input.clone(), screens.clone()).unwrap();
    let port = server.start(Ipv4Addr::LOCALHOST, 0, 0).await.unwrap();
    Fixture { server, input, screens, address: format!("127.0.0.1:{port}"), folder }
}

async fn pair(fixture: &Fixture) -> Connected {
    let code = fixture.server.pairing.open();
    // Con espacios y minusculas, como lo escribiria una persona.
    let typed = format!(" {} {} ", code[..4].to_lowercase(), &code[4..]);
    connect(&fixture.address, Login::Pair { code: typed, device: "Pixel 9".into() }).await.unwrap()
}

async fn next(socket: &mut Socket) -> Option<Message> {
    timeout(Duration::from_secs(3), socket.next()).await.ok()?.and_then(Result::ok)
}

#[tokio::test]
async fn pair_reconnect_and_control() {
    let fixture = start().await;
    let first = pair(&fixture).await;
    assert_eq!(first.name, "PRUEBA");
    assert_eq!(first.monitors.len(), 2);
    let saved = first.credentials.clone();
    drop(first);
    let stored = std::fs::read_to_string(fixture.folder.join("devices.json")).unwrap();
    assert!(!stored.contains(&saved.token));

    let mut session = connect(&fixture.address, Login::Saved(saved)).await.unwrap();
    for message in [
        ClientMsg::Move { dx: 0.6, dy: 0.0 },
        ClientMsg::Move { dx: 0.6, dy: 3.0 },
        ClientMsg::Button { b: Button::Left, a: Press::Click },
        ClientMsg::Scroll { dx: 0.0, dy: -120.0 },
        ClientMsg::Text { s: "ñandú 😀".into() },
        ClientMsg::Key { k: "C".into(), mods: MOD_CTRL },
        ClientMsg::Media { k: Media::PlayPause },
        ClientMsg::Point { m: 1, x: 1.0, y: 0.0 },
        ClientMsg::Point { m: 9, x: 0.0, y: 0.0 },
        ClientMsg::Power { a: Power::Lock },
        ClientMsg::Button { b: Button::Right, a: Press::Down },
    ] {
        send(&mut session.socket, &message).await.unwrap();
    }
    fixture.input.wait(10).await;
    // Al cortar, el boton pulsado se suelta solo.
    drop(session);
    assert_eq!(
        fixture.input.wait(11).await,
        [
            "move 1 3",
            "button Left true",
            "button Left false",
            "scroll 0 -120",
            "text ñandú 😀",
            "key c 1",
            "media PlayPause",
            "to 3199 6",
            "power Lock",
            "button Right true",
            "button Right false",
        ]
    );
}

#[tokio::test]
async fn wrong_code_token_and_certificate_are_rejected() {
    let fixture = start().await;
    fixture.server.pairing.open();
    let bad = Login::Pair { code: "AAAAAAAA".into(), device: "x".into() };
    assert_eq!(connect(&fixture.address, bad).await.err(), Some(Failure::BadCode));
    assert!(fixture.server.devices.list().is_empty());

    let good = pair(&fixture).await.credentials;
    let wrong_token = Credentials { token: "0".repeat(64), ..good.clone() };
    assert_eq!(connect(&fixture.address, Login::Saved(wrong_token)).await.err(), Some(Failure::Revoked));
    let wrong_cert = Credentials { fingerprint: "0".repeat(64), ..good };
    assert_eq!(
        connect(&fixture.address, Login::Saved(wrong_cert)).await.err(),
        Some(Failure::OtherCertificate)
    );
    assert!(fixture.input.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn screen_waits_for_ack() {
    let fixture = start().await;
    let mut session = pair(&fixture).await;
    let view = View { monitor: 0, width: 1280, quality: 60, fps: 60 };
    send(&mut session.socket, &ClientMsg::Screen { view: Some(view) }).await.unwrap();
    let (mut frames, mut cursors) = (0, 0);
    while let Ok(Some(Ok(message))) = timeout(Duration::from_millis(600), session.socket.next()).await {
        match message {
            Message::Binary(_) => frames += 1,
            Message::Text(text) if text.contains("cursor") => cursors += 1,
            _ => {}
        }
    }
    assert_eq!((frames, cursors), (2, 1));
    send(&mut session.socket, &ClientMsg::Ack).await.unwrap();
    assert!(matches!(next(&mut session.socket).await, Some(Message::Binary(_))));
}

#[tokio::test]
async fn revoked_device_is_disconnected() {
    let fixture = start().await;
    let mut session = pair(&fixture).await;
    // Se espera a que el servidor registre la sesion.
    for _ in 0..100 {
        if !fixture.server.connected().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    fixture.server.revoke(&session.credentials.id).unwrap();
    assert!(matches!(next(&mut session.socket).await, None | Some(Message::Close(_))));
    let again = connect(&fixture.address, Login::Saved(session.credentials.clone())).await;
    assert_eq!(again.err(), Some(Failure::Revoked));
}

/// Pantalla simulada que usa el compresor real.
struct Painted(std::sync::Arc<std::sync::atomic::AtomicU8>);
struct PaintedCapture(mandopc::capture::Encoding, std::sync::Arc<std::sync::atomic::AtomicU8>);

impl Capture for PaintedCapture {
    fn frame(&mut self, _: Monitor, view: View) -> Result<Option<Vec<u8>>> {
        let shade = self.1.load(std::sync::atomic::Ordering::SeqCst);
        self.0.encode(&vec![shade; 800 * 450 * 4], 800, 450, view)
    }
}

impl Screens for Painted {
    fn monitors(&self) -> Vec<Monitor> {
        vec![Monitor { left: 0, top: 0, width: 800, height: 450 }]
    }
    fn capture(&self) -> Box<dyn Capture> {
        Box::new(PaintedCapture(Default::default(), self.0.clone()))
    }
}

#[tokio::test]
async fn phone_session_rebuilds_the_picture_and_stays_alive() {
    use mandopc_core::canvas::Canvas;
    use mandopc_core::session::{run, End, Event};
    use std::sync::atomic::{AtomicU8, Ordering};

    let unique = mandopc_core::crypto::hex(&mandopc_core::crypto::random::<8>());
    let folder = std::env::temp_dir().join(format!("mandopc-test-{unique}"));
    std::fs::create_dir_all(&folder).unwrap();
    let shade = Arc::new(AtomicU8::new(40));
    let server = Server::new(
        &folder,
        "PRUEBA".into(),
        Arc::new(FakeInput::default()),
        Arc::new(Painted(shade.clone())),
    )
    .unwrap();
    let port = server.start(Ipv4Addr::LOCALHOST, 0, 0).await.unwrap();
    let code = server.pairing.open();
    let session =
        connect(&format!("127.0.0.1:{port}"), Login::Pair { code, device: "x".into() }).await.unwrap();

    let (commands, mut queue) = tokio::sync::mpsc::unbounded_channel();
    let view = View { monitor: 0, width: 640, quality: 80, fps: 30 };
    commands.send(ClientMsg::Screen { view: Some(view) }).unwrap();
    let mut canvas = Canvas::default();
    let mut seen = Vec::new();
    let mut commands = Some(commands);
    let started = std::time::Instant::now();
    // Dura mas que varios latidos: comprueba que la conexion no se da por perdida.
    let end = run(session.socket, &mut queue, |event| {
        if let Event::Frame(data) = event {
            canvas.apply(&data).unwrap();
            assert_eq!((canvas.width, canvas.height), (640, 360));
            seen.push(canvas.pixels[0]);
            commands.as_ref().unwrap().send(ClientMsg::Ack).unwrap();
            shade.store(200, Ordering::SeqCst);
            if seen.len() == 2 {
                assert!(started.elapsed() < Duration::from_secs(5));
                commands = None;
            }
        }
    })
    .await;
    assert_eq!(end, End::Closed);
    assert!(seen[0].abs_diff(40) <= 2 && seen[1].abs_diff(200) <= 2, "{seen:?}");
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test]
async fn silent_connections_do_not_lock_out_the_phone() {
    let fixture = start().await;
    let saved = pair(&fixture).await.credentials;
    let mut silent = Vec::new();
    for _ in 0..40 {
        silent.push(tokio::net::TcpStream::connect(&fixture.address).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let entered = timeout(Duration::from_secs(3), connect(&fixture.address, Login::Saved(saved))).await;
    assert!(entered.expect("tardo demasiado").is_ok());
}

#[tokio::test]
async fn a_new_connection_replaces_the_old_one() {
    let fixture = start().await;
    let mut old = pair(&fixture).await;
    let new = connect(&fixture.address, Login::Saved(old.credentials.clone())).await.unwrap();
    assert!(matches!(next(&mut old.socket).await, None | Some(Message::Close(_))));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fixture.server.connected(), std::slice::from_ref(&new.credentials.id));
}

#[tokio::test]
async fn follows_monitor_changes() {
    let fixture = start().await;
    let mut session = pair(&fixture).await;
    fixture.screens.0.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    // El segundo monitor ya no existe y el primero es mas pequeño.
    send(&mut session.socket, &ClientMsg::Point { m: 1, x: 1.0, y: 1.0 }).await.unwrap();
    send(&mut session.socket, &ClientMsg::Point { m: 0, x: 1.0, y: 1.0 }).await.unwrap();
    let Some(Message::Text(text)) = next(&mut session.socket).await else { panic!("sin aviso") };
    assert!(text.contains("monitors") && text.contains("800"), "{text}");
    assert_eq!(fixture.input.wait(1).await, ["to 799 599"]);
}
