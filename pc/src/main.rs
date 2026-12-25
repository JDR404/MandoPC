//! Aplicacion de PC: ventana de estado e icono junto al reloj.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use mandopc::capture::WindowsScreens;
use mandopc::input::WindowsInput;
use mandopc::install::{self, State};
use mandopc::security::{data_dir, CODE_TTL};
use mandopc::server::{local_address, Server};
use mandopc_core::proto::{DISCOVERY_PORT, PORT};
use slint::winit_030::winit::platform::windows::{CornerPreference, WindowExtWindows};
use slint::winit_030::WinitWindowAccessor;
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_INFO, NIIF_INFO, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MessageBoxW, SetForegroundWindow, ShowWindow, IDYES, MB_ICONERROR, MB_ICONINFORMATION,
    MB_ICONQUESTION, MB_YESNO, MESSAGEBOX_STYLE, SW_RESTORE,
};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

slint::include_modules!();

/// Un movil que se reconecta (al encender la pantalla, por ejemplo) no vuelve a avisar enseguida.
const NOTIFY_AGAIN: Duration = Duration::from_secs(600);

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn message(text: &str, style: MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("MandoPC"), style) };
}

fn startup_enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|key| key.get_value::<String, _>("MandoPC"))
        .is_ok()
}

fn set_startup(enabled: bool) -> Result<()> {
    set_startup_for(enabled.then(std::env::current_exe).transpose()?.as_deref())
}

/// `None` quita el arranque con Windows.
fn set_startup_for(program: Option<&Path>) -> Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
    if let Some(program) = program {
        key.set_value("MandoPC", &format!("\"{}\" --background", program.display()))?;
    } else if startup_enabled() {
        key.delete_value("MandoPC")?;
    }
    Ok(())
}

/// Monitor verde con un triangulo, dibujado en memoria para no cargar archivos. Con un movil
/// conectado lleva un punto naranja.
fn tray_image(connected: bool) -> Result<Icon> {
    const SIZE: i32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let screen = (3..29).contains(&x) && (5..23).contains(&y);
            let inside = (5..27).contains(&x) && (7..21).contains(&y);
            let play = (13..21).contains(&x) && (y - 14).abs() <= (20 - x) / 2;
            let foot = (11..21).contains(&x) && (25..28).contains(&y);
            let dot = connected && (x - 25).pow(2) + (y - 25).pow(2) <= 36;
            let color: [u8; 4] = if dot {
                [255, 159, 67, 255]
            } else if play {
                [238, 241, 244, 255]
            } else if (screen && !inside) || foot {
                [61, 220, 151, 255]
            } else if inside {
                [17, 20, 24, 255]
            } else {
                [0, 0, 0, 0]
            };
            rgba.extend_from_slice(&color);
        }
    }
    Ok(Icon::from_rgba(rgba, SIZE as u32, SIZE as u32)?)
}

/// Aviso de Windows desde el icono de la bandeja.
fn notify(tray: &TrayIcon, title: &str, text: &str) {
    fn fill(target: &mut [u16], text: &str) {
        let limit = target.len() - 1;
        for (slot, unit) in target[..limit].iter_mut().zip(text.encode_utf16()) {
            *slot = unit;
        }
    }
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: HWND(tray.window_handle() as _),
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    let (mut info, mut heading) = ([0u16; 256], [0u16; 64]);
    fill(&mut info, text);
    fill(&mut heading, title);
    data.szInfo = info;
    data.szInfoTitle = heading;
    // La biblioteca no expone el numero del icono; esa ventana solo tiene uno y es muy bajo.
    for id in 0..16 {
        data.uID = id;
        // SAFETY: la estructura esta completa y Windows solo la lee durante la llamada.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            return;
        }
    }
}

/// Avisa de los moviles que se conectan y lo refleja en el icono.
struct Watcher {
    /// Movil -> ultima vez que se aviso.
    notified: HashMap<String, Instant>,
    online: Vec<String>,
}

impl Watcher {
    fn new(server: &Server) -> Self {
        // Los ya vinculados se conocen: el aviso de "nuevo" es solo para los demas.
        let known = server.devices.list();
        let past = Instant::now().checked_sub(NOTIFY_AGAIN).unwrap_or_else(Instant::now);
        Watcher { notified: known.into_iter().map(|d| (d.id, past)).collect(), online: Vec::new() }
    }

    fn check(&mut self, server: &Server, tray: &TrayIcon) {
        let mut online = server.connected();
        online.sort();
        online.dedup();
        if online == self.online {
            return;
        }
        let devices = server.devices.list();
        for id in online.iter().filter(|id| !self.online.contains(id)) {
            let Some(device) = devices.iter().find(|d| d.id == *id) else { continue };
            let last = self.notified.insert(id.clone(), Instant::now());
            let text = "Puede ver la pantalla y controlar este PC. Si no eres tú, quítalo en MandoPC.";
            match last {
                None => notify(tray, &format!("Móvil vinculado: {}", device.name), text),
                Some(last) if last.elapsed() >= NOTIFY_AGAIN => {
                    notify(tray, &format!("{} se conectó", device.name), text)
                }
                Some(_) => {}
            }
        }
        if let Ok(icon) = tray_image(!online.is_empty()) {
            let _ = tray.set_icon(Some(icon));
        }
        let _ = tray.set_tooltip(Some(match online.len() {
            0 => "MandoPC".to_string(),
            1 => "MandoPC: 1 móvil conectado".to_string(),
            n => format!("MandoPC: {n} móviles conectados"),
        }));
        self.online = online;
    }
}

fn show(app: &AppWindow) {
    if app.show().is_ok() {
        app.window().set_minimized(false);
        // La ventana nativa existe desde que se muestra: Windows 11 le redondea las esquinas.
        let weak = app.as_weak();
        Timer::single_shot(Duration::from_millis(1), move || {
            if let Some(app) = weak.upgrade() {
                app.window().with_winit_window(|window| {
                    window.set_corner_preference(CornerPreference::Round);
                });
            }
        });
    }
}

fn paired_when(added: u64, now: u64) -> String {
    match now.saturating_sub(added) / 86_400 {
        0 => "Vinculado hoy".to_string(),
        1 => "Vinculado ayer".to_string(),
        days => format!("Vinculado hace {days} días"),
    }
}

/// Lleva a la ventana el estado actual del servidor. `error` es el fallo al abrir el puerto.
fn refresh(app: &AppWindow, server: &Server, error: Option<&str>, shown: &RefCell<Vec<(String, bool)>>) {
    let address = local_address();
    let (detail, advice) = match (error, address) {
        (Some(error), _) => (error.to_string(), "Revisa la red y vuelve a abrir MandoPC."),
        (None, None) => (
            "Este PC no tiene conexión de red.".to_string(),
            "Revisa la red: MandoPC estará listo en cuanto vuelva.",
        ),
        (None, Some(_)) => (String::new(), ""),
    };
    app.set_failed(!detail.is_empty());
    app.set_error_detail(detail.into());
    app.set_error_advice(advice.into());
    app.set_address(address.map(|a| a.to_string()).unwrap_or_default().into());
    app.set_port(server.port().into());

    match server.pairing.current() {
        Some((code, left)) => {
            let chars: Vec<SharedString> = code.chars().map(|c| c.to_string().into()).collect();
            // Solo se sustituye si cambia, para no reconstruir las casillas cada vez.
            if !app.get_code_chars().iter().eq(chars.iter().cloned()) {
                app.set_code_chars(ModelRc::new(VecModel::from(chars)));
            }
            let seconds = left.as_secs_f32().ceil() as u64;
            app.set_progress(left.as_secs_f32() / CODE_TTL.as_secs_f32());
            app.set_time_left(format!("{}:{:02}", seconds / 60, seconds % 60).into());
            app.set_has_code(true);
        }
        None => app.set_has_code(false),
    }

    let connected = server.connected();
    let devices = server.devices.list();
    let state: Vec<(String, bool)> =
        devices.iter().map(|d| (d.id.clone(), connected.contains(&d.id))).collect();
    if *shown.borrow() != state {
        *shown.borrow_mut() = state;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let rows: Vec<DeviceRow> = devices
            .iter()
            .map(|d| {
                let online = connected.contains(&d.id);
                let detail =
                    if online { "● Conectado ahora".to_string() } else { paired_when(d.added, now) };
                DeviceRow {
                    id: d.id.as_str().into(),
                    name: d.name.as_str().into(),
                    detail: detail.into(),
                    online,
                }
            })
            .collect();
        app.set_devices(ModelRc::new(VecModel::from(rows)));
    }
}

fn ask(text: &str) -> bool {
    let style = MB_YESNO | MB_ICONQUESTION;
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("MandoPC"), style) == IDYES }
}

/// Al abrir una descarga ofrece instalarla o actualizar. Devuelve `true` si ya no hay que
/// continuar porque se abrio la copia instalada.
fn offer_install() -> Result<bool> {
    let state = install::state()?;
    let declined = data_dir()?.join("sin-instalar");
    let question = match state {
        State::Installed => return Ok(false),
        State::NotInstalled if declined.exists() => return Ok(false),
        State::NotInstalled => {
            "¿Instalar MandoPC en este PC?\n\nSe copiará a Archivos de programa, se permitirá en el \
             cortafuegos solo para tu red local y se abrirá con Windows. Windows pedirá permiso de \
             administrador.\n\nSi eliges No, funcionará desde esta carpeta."
        }
        State::Outdated => "Hay otra versión de MandoPC instalada. ¿Actualizarla con esta?",
    };
    if !ask(question) {
        if state == State::NotInstalled {
            // No volver a preguntar.
            let _ = std::fs::write(declined, b"");
        }
        return Ok(false);
    }
    // Al actualizar se respeta si el usuario habia quitado el arranque con Windows.
    let autostart = state == State::NotInstalled || startup_enabled();
    install::elevate(install::ADMIN_INSTALL)?;
    let program = install::target()?;
    // El arranque y la apertura se hacen aqui, sin permisos de administrador.
    set_startup_for(autostart.then_some(program.as_path()))?;
    std::process::Command::new(program).spawn()?;
    Ok(true)
}

/// Atiende las ordenes de instalacion. `None` si hay que abrir la aplicacion.
fn installer_command() -> Option<Result<()>> {
    let argument = std::env::args().nth(1)?;
    let parent = std::env::args().nth(2).and_then(|pid| pid.parse().ok());
    match argument.as_str() {
        install::ADMIN_INSTALL => Some(install::install_as_admin(parent)),
        install::ADMIN_UNINSTALL => Some(install::uninstall_as_admin(parent)),
        "--desinstalar" => Some((|| {
            if !ask("¿Desinstalar MandoPC? Los móviles vinculados se conservan.") {
                return Ok(());
            }
            set_startup_for(None)?;
            install::elevate(install::ADMIN_UNINSTALL)?;
            message("MandoPC se desinstaló.", MB_ICONINFORMATION);
            Ok(())
        })()),
        _ => None,
    }
}

/// MANDOPC_LOCAL=1 (pruebas): solo acepta conexiones desde este equipo.
fn local_only() -> bool {
    std::env::var_os("MANDOPC_LOCAL").is_some()
}

fn run() -> Result<()> {
    let background = std::env::args().any(|a| a == "--background");
    // Sin esto, con escalado de pantalla las coordenadas no cuadran.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
    let server = Server::new(&data_dir()?, name, Arc::new(WindowsInput), Arc::new(WindowsScreens))?;
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let host = if local_only() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
    let started = runtime.block_on(server.start(host, PORT, DISCOVERY_PORT));

    let app = AppWindow::new()?;
    let failure: Rc<Option<String>> = Rc::new(started.as_ref().err().map(|error| format!("{error:#}")));
    app.set_pc_name(server.name.as_str().into());
    app.set_version(env!("CARGO_PKG_VERSION").into());
    app.set_autostart(startup_enabled());
    app.window().on_close_requested(|| CloseRequestResponse::HideWindow);

    let shown = Rc::new(RefCell::new(vec![(String::new(), false)]));
    let first_run = server.devices.list().is_empty();
    if first_run {
        server.pairing.open();
    }

    // Repinta justo despues de una accion, sin esperar al temporizador.
    let update = {
        let (server, weak, shown, failure) = (server.clone(), app.as_weak(), shown.clone(), failure.clone());
        move || {
            if let Some(app) = weak.upgrade() {
                refresh(&app, &server, failure.as_deref(), &shown);
            }
        }
    };
    app.on_new_code({
        let (server, update) = (server.clone(), update.clone());
        move || {
            server.pairing.open();
            update();
        }
    });
    app.on_cancel_code({
        let (server, update) = (server.clone(), update.clone());
        move || {
            server.pairing.close();
            update();
        }
    });
    app.on_remove_device({
        let (server, update) = (server.clone(), update.clone());
        move |id| {
            if let Err(error) = server.revoke(&id) {
                message(&format!("No se pudo quitar el móvil: {error:#}"), MB_ICONERROR);
            }
            update();
        }
    });
    app.on_copy_address({
        let weak = app.as_weak();
        let clipboard = RefCell::new(None::<arboard::Clipboard>);
        move || {
            let Some(app) = weak.upgrade() else { return };
            let mut clipboard = clipboard.borrow_mut();
            if clipboard.is_none() {
                *clipboard = arboard::Clipboard::new().ok();
            }
            let address = app.get_address().to_string();
            app.set_copied(clipboard.as_mut().is_some_and(|c| c.set_text(address).is_ok()));
            let weak = app.as_weak();
            Timer::single_shot(Duration::from_secs(2), move || {
                if let Some(app) = weak.upgrade() {
                    app.set_copied(false);
                }
            });
        }
    });
    app.on_drag_window({
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                app.window().with_winit_window(|window| {
                    // Si Windows no permite arrastrar en este momento, no pasa nada.
                    let _ = window.drag_window();
                });
            }
        }
    });
    app.on_minimize({
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                app.window().set_minimized(true);
            }
        }
    });
    app.on_close_window({
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                // Sigue activo junto al reloj. Si no se puede ocultar, queda a la vista.
                let _ = app.hide();
            }
        }
    });
    app.on_autostart_changed({
        let weak = app.as_weak();
        move |enabled| {
            if let Err(error) = set_startup(enabled) {
                message(&format!("No se pudo cambiar el arranque: {error:#}"), MB_ICONERROR);
                if let Some(app) = weak.upgrade() {
                    app.set_autostart(startup_enabled());
                }
            }
        }
    });

    let menu = Menu::new();
    let open = MenuItem::new("Abrir MandoPC", true, None);
    let quit = MenuItem::new("Salir", true, None);
    menu.append_items(&[&open, &quit])?;
    let tray = TrayIconBuilder::new()
        .with_icon(tray_image(false)?)
        .with_tooltip("MandoPC")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;

    update();
    let timer = Timer::default();
    let mut ticks = 0u32;
    let mut watcher = Watcher::new(&server);
    timer.start(TimerMode::Repeated, Duration::from_millis(150), {
        let weak = app.as_weak();
        move || {
            let Some(app) = weak.upgrade() else { return };
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id == *quit.id() {
                    let _ = slint::quit_event_loop();
                } else if event.id == *open.id() {
                    show(&app);
                }
            }
            while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                    show(&app);
                }
            }
            ticks = ticks.wrapping_add(1);
            if ticks.is_multiple_of(4) {
                watcher.check(&server, &tray);
            }
            // La ventana oculta no necesita actualizarse.
            if ticks.is_multiple_of(2) && app.window().is_visible() {
                update();
            }
        }
    });

    if !background || first_run || started.is_err() {
        show(&app);
    }
    slint::run_event_loop_until_quit()?;
    Ok(())
}

fn main() {
    // Antes que nada: las DLL que se carguen despues, solo de System32.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if let Some(result) = installer_command() {
        if let Err(error) = result {
            message(&format!("No se pudo completar: {error:#}"), MB_ICONERROR);
            std::process::exit(1);
        }
        return;
    }
    let background = std::env::args().any(|a| a == "--background");
    if !background && !local_only() {
        match offer_install() {
            Ok(true) => return,
            Ok(false) => {}
            // Sin instalar tambien funciona: se avisa y se abre.
            Err(error) => message(&format!("No se pudo instalar: {error:#}"), MB_ICONERROR),
        }
    }
    // Una sola copia abierta: si ya existe, se muestra su ventana. La instancia de pruebas
    // (MANDOPC_LOCAL) va aparte para no interferir con la instalada.
    let name = if local_only() { w!("Local\\MandoPC-pruebas") } else { w!("Local\\MandoPC") };
    let _mutex = unsafe { CreateMutexW(None, false, name) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        match unsafe { FindWindowW(None, w!("MandoPC")) } {
            Ok(window) => unsafe {
                let _ = ShowWindow(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
            },
            Err(_) => message("MandoPC ya está abierto (icono junto al reloj).", MB_ICONINFORMATION),
        }
        return;
    }
    if let Err(error) = run() {
        message(&format!("MandoPC no pudo iniciar: {error:#}"), MB_ICONERROR);
        std::process::exit(1);
    }
}
