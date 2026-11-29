//! Servidor de ensayo: no toca el raton ni el teclado, solo anota las ordenes, y muestra una
//! imagen de prueba en vez del escritorio. Escucha solo en este equipo y sirve para probar la
//! app Android desde las pruebas de PC. `cargo run -p mandopc --example ensayo -- <carpeta> [puerto]`

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use mandopc::capture::{Capture, Encoding, Monitor, Screens};
use mandopc::input::Input;
use mandopc::server::Server;
use mandopc_core::proto::*;

struct Log;

impl Input for Log {
    fn move_by(&self, dx: i32, dy: i32) {
        println!("mover {dx} {dy}");
    }
    fn move_to(&self, x: i32, y: i32) {
        println!("posicion {x} {y}");
    }
    fn cursor(&self) -> (i32, i32) {
        (400, 225)
    }
    fn button(&self, button: Button, down: bool) {
        println!("boton {button:?} {}", if down { "abajo" } else { "arriba" });
    }
    fn scroll(&self, dx: i32, dy: i32) {
        println!("rueda {dx} {dy}");
    }
    fn text(&self, text: &str) {
        println!("texto [{text}]");
    }
    fn key(&self, name: &str, mods: u8) {
        println!("tecla {name} mods={mods}");
    }
    fn media(&self, key: Media) {
        println!("multimedia {key:?}");
    }
    fn power(&self, action: Power) {
        println!("energia {action:?}");
    }
}

const WIDTH: usize = 1600;
const HEIGHT: usize = 900;

struct Pattern {
    encoding: Encoding,
    started: Instant,
}

impl Capture for Pattern {
    /// Cuadricula de colores con un cuadro blanco que avanza.
    fn frame(&mut self, _: Monitor, view: View) -> Result<Option<Vec<u8>>> {
        let step = (self.started.elapsed().as_millis() / 100) as usize % 14;
        let mut image = vec![255u8; WIDTH * HEIGHT * 4];
        for (index, pixel) in image.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index % WIDTH, index / WIDTH);
            let moving = (700..800).contains(&y) && (100 + step * 100..180 + step * 100).contains(&x);
            if !moving {
                let color = [
                    (x * 255 / WIDTH) as u8,
                    (y * 255 / HEIGHT) as u8,
                    ((x / 200 + y / 150) % 2 * 180) as u8,
                ];
                pixel[..3].copy_from_slice(&color);
            }
        }
        self.encoding.encode(&image, WIDTH, HEIGHT, view)
    }
}

struct Fake;

impl Screens for Fake {
    fn monitors(&self) -> Vec<Monitor> {
        vec![Monitor { left: 0, top: 0, width: WIDTH as u32, height: HEIGHT as u32 }]
    }
    fn capture(&self) -> Box<dyn Capture> {
        Box::new(Pattern { encoding: Encoding::default(), started: Instant::now() })
    }
}

fn main() -> Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).context("falta la carpeta de datos")?);
    std::fs::create_dir_all(&folder)?;
    // Otro puerto permite ensayar con MandoPC abierto.
    let port = std::env::args().nth(2).map(|p| p.parse()).transpose()?.unwrap_or(PORT);
    let runtime = tokio::runtime::Runtime::new()?;
    let server = Server::new(&folder, "ENSAYO".into(), Arc::new(Log), Arc::new(Fake))?;
    runtime.block_on(server.start(Ipv4Addr::LOCALHOST, port, 0))?;
    println!("listo en 127.0.0.1:{port}");
    loop {
        if server.devices.list().is_empty() && server.pairing.current().is_none() {
            println!("CODIGO {}", server.pairing.open());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
