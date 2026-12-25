//! Instalacion desde el propio programa: se descarga `mandopc.exe`, se abre y se instala.
//!
//! La parte que necesita permisos de administrador corre en un segundo proceso que nunca
//! vuelve a pedirlos, asi que no puede encadenar ventanas.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use mandopc_core::proto::{DISCOVERY_PORT, PORT};
use windows::core::{w, Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_System, IShellLinkW, SHGetKnownFolderPath,
    ShellExecuteExW, ShellLink, KF_FLAG_DEFAULT, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

/// Argumentos del proceso con permisos de administrador.
pub const ADMIN_INSTALL: &str = "--instalar-admin";
pub const ADMIN_UNINSTALL: &str = "--desinstalar-admin";

const NO_WINDOW: u32 = 0x0800_0000;
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MandoPC";
const RULES: [&str; 3] = ["MandoPC (control)", "MandoPC (busqueda)", "MandoPC (redes publicas)"];

/// Carpeta del sistema preguntada a Windows: las variables de entorno las puede cambiar
/// cualquier programa del usuario y esto se usa con permisos de administrador.
fn folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: Windows reserva la cadena y se libera una sola vez, despues de copiarla.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = text.to_string();
        CoTaskMemFree(Some(text.0 as *const _));
        Ok(PathBuf::from(path?))
    }
}

/// Donde queda el programa instalado.
pub fn target() -> Result<PathBuf> {
    Ok(folder(&FOLDERID_ProgramFiles)?.join("MandoPC").join("mandopc.exe"))
}

fn shortcut_path() -> Result<PathBuf> {
    Ok(folder(&FOLDERID_ProgramData)?.join(r"Microsoft\Windows\Start Menu\Programs\MandoPC.lnk"))
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
}

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    /// Se esta ejecutando la copia instalada, o una identica a ella.
    Installed,
    NotInstalled,
    /// Hay otra version instalada.
    Outdated,
}

fn compare(running: &Path, installed: &Path) -> State {
    if same_path(running, installed) {
        return State::Installed;
    }
    let Ok(old) = std::fs::read(installed) else { return State::NotInstalled };
    match std::fs::read(running) {
        Ok(new) if new == old => State::Installed,
        _ => State::Outdated,
    }
}

pub fn state() -> Result<State> {
    Ok(compare(&std::env::current_exe()?, &target()?))
}

/// Ejecuta este mismo programa como administrador y espera a que termine.
pub fn elevate(argument: &str) -> Result<()> {
    let program = HSTRING::from(std::env::current_exe()?.as_os_str());
    // El proceso elevado cierra las demas copias: debe saber que esta le esta esperando.
    let argument = HSTRING::from(format!("{argument} {}", std::process::id()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(argument.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: las cadenas viven hasta que termina la llamada y la estructura esta completa.
    unsafe { ShellExecuteExW(&mut info) }.context("no se concedio el permiso de administrador")?;
    if info.hProcess.is_invalid() {
        bail!("no se pudo iniciar el instalador");
    }
    let mut code = 1u32;
    // SAFETY: el identificador es nuestro y se cierra una sola vez.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let result = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        result?;
    }
    if code != 0 {
        bail!("la instalación no terminó");
    }
    Ok(())
}

fn system_program(name: &str) -> Result<Command> {
    let mut command = Command::new(folder(&FOLDERID_System)?.join(name));
    command.creation_flags(NO_WINDOW).current_dir(folder(&FOLDERID_System)?);
    Ok(command)
}

/// Filtros de `taskkill` para cerrar un programa salvo los procesos indicados.
fn kill_arguments(image: &str, keep: &[u32]) -> Vec<String> {
    let mut args = vec!["/F".to_string(), "/FI".into(), format!("IMAGENAME eq {image}")];
    for pid in keep {
        args.extend(["/FI".into(), format!("PID ne {pid}")]);
    }
    args
}

/// Cierra otras copias abiertas para poder sustituir el archivo, menos esta y la que la lanzo.
fn close_others(parent: Option<u32>) -> Result<()> {
    let keep: Vec<u32> = [Some(std::process::id()), parent].into_iter().flatten().collect();
    // Falla si no habia ninguna, y eso esta bien.
    let _ = system_program("taskkill.exe")?.args(kill_arguments("mandopc.exe", &keep)).output()?;
    std::thread::sleep(std::time::Duration::from_millis(600));
    Ok(())
}

/// Reglas de entrada: se permite en redes privadas y solo desde la red local, y se bloquea en
/// las publicas (asi Windows tampoco pregunta si abrirlo alli).
fn firewall_rules(program: &Path) -> [Vec<String>; 3] {
    let base = |name: &str, action: &str, profile: &str| {
        let mut args: Vec<String> =
            ["advfirewall", "firewall", "add", "rule"].iter().map(|s| s.to_string()).collect();
        args.extend([
            format!("name={name}"),
            "dir=in".into(),
            format!("action={action}"),
            format!("program={}", program.display()),
            format!("profile={profile}"),
        ]);
        args
    };
    let allow = |name: &str, protocol: &str, port: u16| {
        let mut args = base(name, "allow", "private");
        args.extend([
            format!("protocol={protocol}"),
            format!("localport={port}"),
            "remoteip=localsubnet".into(),
        ]);
        args
    };
    [allow(RULES[0], "TCP", PORT), allow(RULES[1], "UDP", DISCOVERY_PORT), base(RULES[2], "block", "public")]
}

fn remove_rules(program: &Path) -> Result<()> {
    // Tambien las que Windows crea solo (por ejemplo un bloqueo al cancelar su aviso).
    let by_program = format!("program={}", program.display());
    let mut filters = vec![vec!["name=all".to_string(), by_program]];
    filters.extend(RULES.iter().map(|name| vec![format!("name={name}")]));
    for filter in filters {
        // Falla si no existe ninguna, y eso esta bien.
        let _ = system_program("netsh.exe")?
            .args(["advfirewall", "firewall", "delete", "rule"])
            .args(filter)
            .output()?;
    }
    Ok(())
}

fn create_shortcut(link: &Path, program: &Path) -> Result<()> {
    // SAFETY: COM se inicializa en este hilo antes de usarlo.
    unsafe {
        // Puede estar ya inicializado.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.SetPath(&HSTRING::from(program.as_os_str()))?;
        shortcut.cast::<IPersistFile>()?.Save(&HSTRING::from(link.as_os_str()), true)?;
    }
    Ok(())
}

/// Requiere administrador.
pub fn install_as_admin(parent: Option<u32>) -> Result<()> {
    let source = std::env::current_exe()?;
    let program = target()?;
    close_others(parent)?;
    let destination = program.parent().context("ruta de instalación no válida")?;
    std::fs::create_dir_all(destination)?;
    if !same_path(&source, &program) {
        std::fs::copy(&source, &program).context("no se pudo copiar el programa")?;
    }
    remove_rules(&program)?;
    for rule in firewall_rules(&program) {
        let output = system_program("netsh.exe")?.args(&rule).output()?;
        if !output.status.success() {
            bail!("el cortafuegos de Windows rechazó la regla");
        }
    }
    create_shortcut(&shortcut_path()?, &program)?;
    // Para que aparezca en "Aplicaciones instaladas" y se pueda quitar desde alli.
    let (key, _) = RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(UNINSTALL_KEY)?;
    key.set_value("DisplayName", &"MandoPC")?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
    key.set_value("DisplayIcon", &program.display().to_string())?;
    key.set_value("InstallLocation", &destination.display().to_string())?;
    key.set_value("UninstallString", &format!("\"{}\" --desinstalar", program.display()))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}

/// Requiere administrador. Los moviles vinculados se conservan.
pub fn uninstall_as_admin(parent: Option<u32>) -> Result<()> {
    let program = target()?;
    close_others(parent)?;
    remove_rules(&program)?;
    let _ = std::fs::remove_file(shortcut_path()?);
    let _ = RegKey::predef(HKEY_LOCAL_MACHINE).delete_subkey_all(UNINSTALL_KEY);
    let destination = program.parent().context("ruta de instalación no válida")?;
    // Un programa en marcha no puede borrarse: se reintenta hasta que se cierre el ultimo aviso.
    let folder = destination.display();
    system_program("cmd.exe")?
        .raw_arg(format!(
            "/d /c for /l %i in (1,1,300) do @(ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{folder}\" 2>nul \
             & if not exist \"{folder}\" exit)"
        ))
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_stay_on_the_private_network() {
        let [control, search, public] = firewall_rules(Path::new(r"C:\Program Files\MandoPC\mandopc.exe"));
        for rule in [&control, &search] {
            assert!(rule.contains(&"profile=private".to_string()));
            assert!(rule.contains(&r"program=C:\Program Files\MandoPC\mandopc.exe".to_string()));
        }
        for rule in [&control, &search] {
            assert!(rule.contains(&"remoteip=localsubnet".to_string()));
            assert!(rule.contains(&"action=allow".to_string()));
        }
        assert!(public.contains(&"action=block".to_string()));
        assert!(public.contains(&"profile=public".to_string()));
        assert!(control.contains(&"localport=47820".to_string()));
        assert!(search.contains(&"protocol=UDP".to_string()));
    }

    #[test]
    fn closes_other_copies_but_not_the_one_waiting() {
        let system = folder(&FOLDERID_System).unwrap();
        let unique = mandopc_core::crypto::hex(&mandopc_core::crypto::random::<4>());
        let temp = std::env::temp_dir().join(format!("mandopc-cerrar-{unique}"));
        std::fs::create_dir_all(&temp).unwrap();
        let image = format!("md{unique}.exe");
        std::fs::copy(system.join("PING.EXE"), temp.join(&image)).unwrap();
        let start = || {
            Command::new(temp.join(&image))
                .args(["-n", "20", "127.0.0.1"])
                .creation_flags(NO_WINDOW)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let (mut parent, mut elevated, mut other) = (start(), start(), start());
        std::thread::sleep(std::time::Duration::from_millis(500));
        system_program("taskkill.exe")
            .unwrap()
            .args(kill_arguments(&image, &[elevated.id(), parent.id()]))
            .output()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let alive = [&mut parent, &mut elevated, &mut other].map(|p| p.try_wait().unwrap().is_none());
        for process in [&mut parent, &mut elevated, &mut other] {
            let _ = process.kill();
            let _ = process.wait();
        }
        let _ = std::fs::remove_dir_all(temp);
        assert_eq!(alive, [true, true, false]);
    }

    #[test]
    fn detects_installation_and_updates() {
        let unique = mandopc_core::crypto::hex(&mandopc_core::crypto::random::<8>());
        let folder = std::env::temp_dir().join(format!("mandopc-instalar-{unique}"));
        std::fs::create_dir_all(&folder).unwrap();
        let (new, installed) = (folder.join("descarga.exe"), folder.join("mandopc.exe"));
        std::fs::write(&new, b"version 2").unwrap();
        assert_eq!(compare(&new, &installed), State::NotInstalled);
        std::fs::write(&installed, b"version 1").unwrap();
        assert_eq!(compare(&new, &installed), State::Outdated);
        assert_eq!(compare(&installed, &installed), State::Installed);
        std::fs::write(&installed, b"version 2").unwrap();
        assert_eq!(compare(&new, &installed), State::Installed);

        // El acceso directo se crea sin necesidad de permisos.
        let link = folder.join("MandoPC.lnk");
        create_shortcut(&link, &installed).unwrap();
        assert!(std::fs::metadata(&link).unwrap().len() > 0);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
