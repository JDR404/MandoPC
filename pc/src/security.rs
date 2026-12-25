//! Certificado propio, codigos de vinculacion y moviles autorizados.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use mandopc_core::crypto;
use serde::{Deserialize, Serialize};

pub const CODE_TTL: Duration = Duration::from_secs(180);
pub const MAX_FAILURES: u32 = 5;
const MAX_DEVICES: usize = 20;

pub fn data_dir() -> Result<PathBuf> {
    let path = match std::env::var_os("MANDOPC_DATA") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(std::env::var_os("APPDATA").context("falta APPDATA")?).join("MandoPC"),
    };
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

pub struct Identity {
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
    pub fingerprint: [u8; 32],
}

impl Identity {
    /// Se crea la primera vez y se conserva: los moviles recuerdan su huella.
    pub fn load_or_create(folder: &Path) -> Result<Self> {
        let cert_path = folder.join("cert.der");
        let key_path = folder.join("key.der");
        if !(cert_path.exists() && key_path.exists()) {
            let generated = rcgen::generate_simple_self_signed(vec!["mandopc".to_string()])?;
            std::fs::write(&key_path, generated.key_pair.serialize_der())?;
            std::fs::write(&cert_path, generated.cert.der())?;
        }
        let cert_der = std::fs::read(cert_path)?;
        let key_der = std::fs::read(key_path)?;
        let fingerprint = crypto::sha256(&cert_der);
        Ok(Identity { cert_der, key_der, fingerprint })
    }
}

pub fn is_local_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            // 100.64/10 lo usan VPN como Tailscale.
            ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => is_local_address(IpAddr::V4(v4)),
            None => {
                let first = ip.segments()[0];
                ip.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
            }
        },
    }
}

struct Window {
    code: String,
    key: [u8; 32],
    expires: Instant,
    failures: u32,
}

/// Ventana temporal en la que se acepta un movil nuevo.
pub struct Pairing {
    fingerprint: [u8; 32],
    window: Mutex<Option<Window>>,
}

impl Pairing {
    pub fn new(fingerprint: [u8; 32]) -> Self {
        Pairing { fingerprint, window: Mutex::new(None) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Window>> {
        self.window.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn open(&self) -> String {
        let code = crypto::random_code();
        let key = crypto::pairing_key(&code, &self.fingerprint);
        *self.lock() =
            Some(Window { code: code.clone(), key, expires: Instant::now() + CODE_TTL, failures: 0 });
        code
    }

    pub fn close(&self) {
        *self.lock() = None;
    }

    pub fn current(&self) -> Option<(String, Duration)> {
        let mut guard = self.lock();
        let window = guard.as_ref()?;
        let left = window.expires.saturating_duration_since(Instant::now());
        if left.is_zero() {
            *guard = None;
            return None;
        }
        Some((window.code.clone(), left))
    }

    /// Devuelve la prueba del PC si el movil conoce el codigo. Cada codigo sirve una vez.
    pub fn verify(&self, server_nonce: &str, client_nonce: &str, proof: &str) -> Option<String> {
        self.current()?;
        let mut guard = self.lock();
        let window = guard.as_mut()?;
        if !crypto::verify(&window.key, "client", server_nonce, client_nonce, proof) {
            window.failures += 1;
            if window.failures >= MAX_FAILURES {
                *guard = None;
            }
            return None;
        }
        let answer = crypto::proof(&window.key, "server", server_nonce, client_nonce);
        *guard = None;
        Some(answer)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// SHA-256 del token: en disco no queda nada que sirva para entrar.
    hash: String,
    /// Segundos desde 1970.
    pub added: u64,
}

pub struct Devices {
    path: PathBuf,
    list: Mutex<Vec<Device>>,
}

impl Devices {
    pub fn load(folder: &Path) -> Self {
        let path = folder.join("devices.json");
        let list = std::fs::read(&path).map_or_else(
            |_| Vec::new(),
            |data| {
                serde_json::from_slice(&data).unwrap_or_else(|_| {
                    // Archivo dañado: se aparta en vez de sobrescribirlo.
                    let _ = std::fs::rename(&path, path.with_extension("dañado.json"));
                    Vec::new()
                })
            },
        );
        Devices { path, list: Mutex::new(list) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Device>> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, list: &[Device]) -> Result<()> {
        let temp = self.path.with_extension("tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(list)?)?;
        std::fs::rename(temp, &self.path)?;
        Ok(())
    }

    /// Devuelve (id, token).
    pub fn add(&self, name: &str) -> Result<(String, String)> {
        let id = crypto::hex(&crypto::random::<8>());
        let token = crypto::hex(&crypto::random::<32>());
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
        let mut list = self.lock();
        if list.len() >= MAX_DEVICES {
            list.remove(0);
        }
        list.push(Device {
            id: id.clone(),
            name: if name.trim().is_empty() { "Móvil".into() } else { name },
            hash: crypto::hex(&crypto::sha256(token.as_bytes())),
            added: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        });
        self.save(&list)?;
        Ok((id, token))
    }

    pub fn check(&self, id: &str, token: &str) -> bool {
        // Se compara el hash, que no revela nada sobre el token aunque haya diferencias de tiempo.
        let hash = crypto::hex(&crypto::sha256(token.as_bytes()));
        self.lock().iter().any(|d| d.id == id && d.hash == hash)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut list = self.lock();
        list.retain(|d| d.id != id);
        self.save(&list)
    }

    pub fn list(&self) -> Vec<Device> {
        self.lock().clone()
    }

    pub fn exists(&self, id: &str) -> bool {
        self.lock().iter().any(|d| d.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_addresses() {
        for ok in
            ["192.168.1.50", "10.0.0.2", "127.0.0.1", "100.100.1.1", "::1", "::ffff:192.168.0.4", "fe80::1"]
        {
            assert!(is_local_address(ok.parse().unwrap()), "{ok}");
        }
        for bad in ["8.8.8.8", "181.50.1.1", "100.128.0.1", "2001:4860::1", "::ffff:8.8.8.8"] {
            assert!(!is_local_address(bad.parse().unwrap()), "{bad}");
        }
    }

    #[test]
    fn a_damaged_list_is_kept_aside() {
        let unique = crypto::hex(&crypto::random::<8>());
        let folder = std::env::temp_dir().join(format!("mandopc-lista-{unique}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("devices.json"), b"{roto").unwrap();
        let devices = Devices::load(&folder);
        assert!(devices.list().is_empty());
        devices.add("Pixel").unwrap();
        assert_eq!(std::fs::read(folder.join("devices.dañado.json")).unwrap(), b"{roto");
        assert_eq!(Devices::load(&folder).list().len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn code_closes_after_failures_and_after_use() {
        let pairing = Pairing::new([7; 32]);
        let code = pairing.open();
        let key = crypto::pairing_key(&code, &[7; 32]);
        let good = crypto::proof(&key, "client", "s", "c");
        for _ in 0..MAX_FAILURES {
            assert!(pairing.verify("s", "c", "00").is_none());
        }
        assert!(pairing.verify("s", "c", &good).is_none());

        let code = pairing.open();
        let key = crypto::pairing_key(&code, &[7; 32]);
        let good = crypto::proof(&key, "client", "s", "c");
        assert!(pairing.verify("s", "c", &good).is_some());
        assert!(pairing.verify("s", "c", &good).is_none());

        // Un codigo cancelado deja de valer.
        let code = pairing.open();
        let key = crypto::pairing_key(&code, &[7; 32]);
        pairing.close();
        assert!(pairing.current().is_none());
        assert!(pairing.verify("s", "c", &crypto::proof(&key, "client", "s", "c")).is_none());
    }
}
