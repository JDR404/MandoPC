//! Mensajes de texto (JSON) que viajan por el WebSocket cifrado.

use serde::{Deserialize, Serialize};

pub const PORT: u16 = 47820;
pub const DISCOVERY_PORT: u16 = 47821;
pub const DISCOVERY_QUERY: &[u8] = b"MANDOPC?1";
pub const MAX_TEXT: usize = 4000;
/// Fotogramas enviados sin confirmar antes de que el PC espere.
pub const MAX_PENDING_FRAMES: u32 = 2;

pub const MOD_CTRL: u8 = 1;
pub const MOD_ALT: u8 = 2;
pub const MOD_SHIFT: u8 = 4;
pub const MOD_WIN: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Press {
    Down,
    Up,
    Click,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Media {
    PlayPause,
    Next,
    Prev,
    Stop,
    Mute,
    VolUp,
    VolDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Power {
    Lock,
    Sleep,
    Shutdown,
    Restart,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub monitor: u8,
    /// Ancho maximo de la imagen en pixeles.
    pub width: u16,
    pub quality: u8,
    pub fps: u8,
}

impl View {
    pub fn clamped(self, monitors: usize) -> Self {
        View {
            monitor: self.monitor.min(monitors.saturating_sub(1) as u8),
            width: self.width.clamp(320, 2560),
            quality: self.quality.clamp(20, 92),
            fps: self.fps.clamp(1, 60),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum ClientMsg {
    Pair {
        device: String,
        nonce: String,
        proof: String,
    },
    Auth {
        id: String,
        token: String,
    },
    Move {
        dx: f32,
        dy: f32,
    },
    /// Unidades de rueda de Windows (120 = una muesca).
    Scroll {
        dx: f32,
        dy: f32,
    },
    /// Posicion absoluta dentro de un monitor, de 0 a 1.
    Point {
        m: u8,
        x: f32,
        y: f32,
    },
    Button {
        b: Button,
        a: Press,
    },
    Text {
        s: String,
    },
    Key {
        k: String,
        mods: u8,
    },
    Media {
        k: Media,
    },
    Power {
        a: Power,
    },
    /// `None` detiene la transmision de pantalla.
    Screen {
        view: Option<View>,
    },
    Ack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum ServerMsg {
    Hello {
        name: String,
        nonce: String,
        version: String,
    },
    Paired {
        id: String,
        token: String,
        proof: String,
    },
    Error {
        code: String,
    },
    Ready {
        name: String,
        monitors: Vec<MonitorInfo>,
    },
    /// Puntero del raton dentro del monitor visto, de 0 a 1.
    Cursor {
        x: f32,
        y: f32,
        visible: bool,
    },
    Notice {
        msg: String,
    },
    /// Los monitores cambiaron con la sesion abierta.
    Monitors {
        monitors: Vec<MonitorInfo>,
    },
}

/// Respuesta al descubrimiento por UDP.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Announcement {
    pub app: String,
    pub name: String,
    pub port: u16,
    /// Huella SHA-256 del certificado, en hexadecimal.
    pub fp: String,
}
