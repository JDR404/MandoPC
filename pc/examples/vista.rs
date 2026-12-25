//! Dibuja la ventana del PC en memoria, con datos de ejemplo, y guarda cada estado en PNG.
//! `cargo run -p mandopc --example vista -- docs`

use std::path::PathBuf;
use std::rc::Rc;

use anyhow::{Context, Result};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, SharedString, VecModel};

slint::include_modules!();

const WIDTH: u32 = 760;
const HEIGHT: u32 = 540;

struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn save(window: &MinimalSoftwareWindow, path: PathBuf) -> Result<()> {
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    let mut pixels = vec![Rgb8Pixel::default(); (WIDTH * HEIGHT) as usize];
    window.draw_if_needed(|renderer| {
        renderer.render(&mut pixels, WIDTH as usize);
    });
    let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let mut encoder = png::Encoder::new(std::fs::File::create(&path)?, WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header()?.write_image_data(&bytes)?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).context("falta la carpeta de salida")?);
    std::fs::create_dir_all(&folder)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).map_err(|e| anyhow::anyhow!("{e}"))?;
    let app = AppWindow::new()?;
    app.set_pc_name("MI-PC".into());
    app.set_address("192.168.1.10".into());
    app.set_port(47820);
    app.set_autostart(true);
    app.set_devices(ModelRc::new(VecModel::from(vec![DeviceRow {
        id: "a".into(),
        name: "Pixel 9 Pro".into(),
        detail: "● Conectado ahora".into(),
        online: true,
    }])));
    app.show()?;
    window.set_size(PhysicalSize::new(WIDTH, HEIGHT));
    save(&window, folder.join("pc-uso.png"))?;

    let code: Vec<SharedString> = "ABCD2345".chars().map(|c| c.to_string().into()).collect();
    app.set_code_chars(ModelRc::new(VecModel::from(code)));
    app.set_progress(0.85);
    app.set_time_left("2:34".into());
    app.set_has_code(true);
    save(&window, folder.join("pc-codigo.png"))?;

    app.set_has_code(false);
    app.set_asking("a".into());
    save(&window, folder.join("pc-quitar.png"))?;

    app.set_version(env!("CARGO_PKG_VERSION").into());
    app.set_about(true);
    save(&window, folder.join("pc-acerca.png"))?;
    app.set_about(false);

    app.set_devices(ModelRc::new(VecModel::from(Vec::<DeviceRow>::new())));
    save(&window, folder.join("pc-vacio.png"))?;

    app.set_failed(true);
    app.set_error_detail("No se pudo abrir el puerto 47820: ya está en uso.".into());
    app.set_error_advice("Revisa la red y vuelve a abrir MandoPC.".into());
    save(&window, folder.join("pc-error.png"))?;
    Ok(())
}
