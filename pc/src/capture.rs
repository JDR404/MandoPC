//! Captura de pantalla. Usa la duplicacion de escritorio de la GPU (DXGI), que avisa solo
//! cuando algo cambia; si no esta disponible recurre a GDI. Solo se comprimen las zonas nuevas.

use anyhow::{anyhow, bail, Context, Result};
use fast_image_resize as fir;
use jpeg_encoder::{ColorType, Encoder};
use mandopc_core::frame::FrameWriter;
use mandopc_core::proto::View;
use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::{HMODULE, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;

const TILE: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// Fuente de fotogramas de un hilo de transmision.
pub trait Capture {
    /// Fotograma con lo que cambio, o `None` si la pantalla sigue igual.
    fn frame(&mut self, monitor: Monitor, view: View) -> Result<Option<Vec<u8>>>;
}

pub trait Screens: Send + Sync + 'static {
    fn monitors(&self) -> Vec<Monitor>;
    fn capture(&self) -> Box<dyn Capture>;
}

pub struct WindowsScreens;

impl Screens for WindowsScreens {
    fn monitors(&self) -> Vec<Monitor> {
        unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            let list = unsafe { &mut *(data.0 as *mut Vec<Monitor>) };
            let mut info =
                MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(handle, &mut info) }.as_bool() {
                let r = info.rcMonitor;
                list.push(Monitor {
                    left: r.left,
                    top: r.top,
                    width: (r.right - r.left).max(1) as u32,
                    height: (r.bottom - r.top).max(1) as u32,
                });
            }
            true.into()
        }
        let mut list: Vec<Monitor> = Vec::new();
        let data = LPARAM(&mut list as *mut _ as isize);
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), data) };
        // El principal (esquina 0,0) primero y los demas de izquierda a derecha.
        list.sort_by_key(|m| ((m.left, m.top) != (0, 0), m.left, m.top));
        list
    }

    fn capture(&self) -> Box<dyn Capture> {
        Box::new(Pipeline::default())
    }
}

/// Convierte imagenes BGRA en fotogramas: reduce, compara por bloques y comprime.
#[derive(Default)]
pub struct Encoding {
    previous: Vec<u8>,
    size: (usize, usize),
    quality: u8,
    resizer: fir::Resizer,
    scaled: Vec<u8>,
    tile: Vec<u8>,
}

impl Encoding {
    pub fn encode(
        &mut self,
        source: &[u8],
        width: usize,
        height: usize,
        view: View,
    ) -> Result<Option<Vec<u8>>> {
        let out_w = (view.width as usize).min(width).max(1);
        let out_h = ((height * out_w + width / 2) / width).max(1);
        self.scaled.resize(out_w * out_h * 4, 0);
        if (out_w, out_h) == (width, height) {
            self.scaled.copy_from_slice(source);
        } else {
            let from = fir::images::ImageRef::new(width as u32, height as u32, source, fir::PixelType::U8x4)?;
            let mut to = fir::images::Image::from_slice_u8(
                out_w as u32,
                out_h as u32,
                &mut self.scaled,
                fir::PixelType::U8x4,
            )?;
            let options = fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
                .use_alpha(false);
            self.resizer.resize(&from, &mut to, &options)?;
        }

        let full = self.size != (out_w, out_h)
            || self.quality != view.quality
            || self.previous.len() != self.scaled.len();
        let mut writer = FrameWriter::new(out_w as u16, out_h as u16, full);
        if full {
            let jpeg = compress(&self.scaled, out_w, out_h, view.quality)?;
            writer.push(0, 0, out_w as u16, out_h as u16, &jpeg);
        } else {
            let stride = out_w * 4;
            for y in (0..out_h).step_by(TILE) {
                let h = TILE.min(out_h - y);
                let mut start: Option<usize> = None;
                // Los bloques cambiados contiguos de una fila se envian juntos.
                for x in (0..out_w + TILE).step_by(TILE) {
                    let dirty = x < out_w && {
                        let bytes = TILE.min(out_w - x) * 4;
                        (y..y + h).any(|row| {
                            let at = row * stride + x * 4;
                            self.scaled[at..at + bytes] != self.previous[at..at + bytes]
                        })
                    };
                    match (dirty, start) {
                        (true, None) => start = Some(x),
                        (false, Some(from)) => {
                            let w = x.min(out_w) - from;
                            self.tile.clear();
                            for row in y..y + h {
                                let at = row * stride + from * 4;
                                self.tile.extend_from_slice(&self.scaled[at..at + w * 4]);
                            }
                            let jpeg = compress(&self.tile, w, h, view.quality)?;
                            writer.push(from as u16, y as u16, w as u16, h as u16, &jpeg);
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        std::mem::swap(&mut self.previous, &mut self.scaled);
        self.size = (out_w, out_h);
        self.quality = view.quality;
        Ok(writer.finish())
    }

    pub fn reset(&mut self) {
        self.size = (0, 0);
    }
}

fn compress(bgra: &[u8], width: usize, height: usize, quality: u8) -> Result<Vec<u8>> {
    let mut jpeg = Vec::with_capacity(width * height / 6);
    Encoder::new(&mut jpeg, quality).encode(bgra, width as u16, height as u16, ColorType::Bgra)?;
    Ok(jpeg)
}

struct Duplication {
    context: ID3D11DeviceContext,
    output: IDXGIOutputDuplication,
    staging: ID3D11Texture2D,
    /// La primera imagen se entrega aunque Windows no informe cambios.
    first: bool,
}

impl Duplication {
    fn new(monitor: Monitor) -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            for a in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(a) else { break };
                for o in 0.. {
                    let Ok(output) = adapter.EnumOutputs(o) else { break };
                    let desc = output.GetDesc()?;
                    let r = desc.DesktopCoordinates;
                    if (r.left, r.top) != (monitor.left, monitor.top) {
                        continue;
                    }
                    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY
                        && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED
                    {
                        bail!("monitor girado");
                    }
                    let (mut device, mut context) = (None, None);
                    D3D11CreateDevice(
                        &adapter,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        None,
                        Some(&mut context),
                    )?;
                    let device: ID3D11Device = device.context("sin dispositivo grafico")?;
                    let context = context.context("sin contexto grafico")?;
                    let duplication = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                    let info = duplication.GetDesc();
                    let texture = D3D11_TEXTURE2D_DESC {
                        Width: info.ModeDesc.Width,
                        Height: info.ModeDesc.Height,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: info.ModeDesc.Format,
                        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        MiscFlags: 0,
                    };
                    // Con HDR el formato no es BGRA de 8 bits: mejor GDI.
                    if info.ModeDesc.Format
                        != windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM
                    {
                        bail!("formato de pantalla no admitido");
                    }
                    let mut staging = None;
                    device.CreateTexture2D(&texture, None, Some(&mut staging))?;
                    return Ok(Duplication {
                        context,
                        output: duplication,
                        staging: staging.context("sin textura")?,
                        first: true,
                    });
                }
            }
        }
        Err(anyhow!("monitor no encontrado"))
    }

    /// Copia la imagen nueva en `buffer` y devuelve su tamano, o `None` si no hubo cambios.
    fn next(&mut self, buffer: &mut Vec<u8>, wait_ms: u32) -> windows::core::Result<Option<(usize, usize)>> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;
            match self.output.AcquireNextFrame(wait_ms, &mut info, &mut resource) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                Err(e) => return Err(e),
            }
            // `LastPresentTime` en cero: solo se movio el puntero.
            let changed = self.first || info.LastPresentTime != 0;
            let copied = match (&resource, changed) {
                (Some(resource), true) => resource.cast::<ID3D11Texture2D>().map(|texture| {
                    self.context.CopyResource(&self.staging, &texture);
                    true
                }),
                _ => Ok(false),
            };
            self.output.ReleaseFrame()?;
            if !copied? {
                return Ok(None);
            }
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            self.staging.GetDesc(&mut desc);
            let (width, height) = (desc.Width as usize, desc.Height as usize);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            buffer.resize(width * height * 4, 0);
            for (row, target) in buffer.chunks_exact_mut(width * 4).enumerate() {
                let source = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
                std::ptr::copy_nonoverlapping(source, target.as_mut_ptr(), width * 4);
            }
            self.context.Unmap(&self.staging, 0);
            self.first = false;
            Ok(Some((width, height)))
        }
    }
}

/// Captura clasica, mas lenta: sirve cuando DXGI no esta disponible.
fn gdi_capture(monitor: Monitor, buffer: &mut Vec<u8>) -> Result<(usize, usize)> {
    let (width, height) = (monitor.width as i32, monitor.height as i32);
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            bail!("sin acceso a la pantalla");
        }
        let memory = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let result = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(anyhow::Error::from)
            .and_then(|bitmap| {
                let old = SelectObject(memory, bitmap.into());
                let copied = BitBlt(
                    memory,
                    0,
                    0,
                    width,
                    height,
                    Some(screen),
                    monitor.left,
                    monitor.top,
                    SRCCOPY | CAPTUREBLT,
                );
                if copied.is_ok() {
                    let length = width as usize * height as usize * 4;
                    buffer.clear();
                    buffer.extend_from_slice(std::slice::from_raw_parts(bits as *const u8, length));
                }
                SelectObject(memory, old);
                let _ = DeleteObject(bitmap.into());
                copied.map_err(anyhow::Error::from)
            });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        result?;
    }
    Ok((width as usize, height as usize))
}

#[derive(Default)]
struct Pipeline {
    encoding: Encoding,
    duplication: Option<Duplication>,
    /// Monitor y vista para los que esta preparada la captura.
    current: Option<(Monitor, View)>,
    buffer: Vec<u8>,
    size: Option<(usize, usize)>,
}

impl Capture for Pipeline {
    fn frame(&mut self, monitor: Monitor, view: View) -> Result<Option<Vec<u8>>> {
        let moved = self.current.is_none_or(|(m, _)| m != monitor);
        let reconfigured = self.current.is_none_or(|(_, v)| v != view);
        if moved {
            self.duplication = Duplication::new(monitor).ok();
            self.size = None;
        }
        if moved || reconfigured {
            self.encoding.reset();
        }
        self.current = Some((monitor, view));

        let fresh = match &mut self.duplication {
            Some(duplication) => match duplication.next(&mut self.buffer, 1000 / view.fps.max(1) as u32) {
                Ok(fresh) => fresh,
                // Cambio de resolucion, UAC o bloqueo: se vuelve a crear en la siguiente vuelta.
                Err(error) => {
                    self.current = None;
                    return Err(error.into());
                }
            },
            None => Some(gdi_capture(monitor, &mut self.buffer)?),
        };
        if let Some(size) = fresh {
            self.size = Some(size);
        } else if !reconfigured {
            return Ok(None);
        }
        // Al cambiar la calidad en una pantalla quieta se reutiliza la ultima imagen.
        let Some((width, height)) = self.size else { return Ok(None) };
        self.encoding.encode(&self.buffer, width, height, view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandopc_core::frame::Frame;

    const VIEW: View = View { monitor: 0, width: 640, quality: 60, fps: 30 };

    #[test]
    fn sends_only_what_changed() {
        let mut encoding = Encoding::default();
        let mut image = vec![40u8; 640 * 360 * 4];
        let first = encoding.encode(&image, 640, 360, VIEW).unwrap().unwrap();
        assert!(Frame::parse(&first).unwrap().full);
        assert!(encoding.encode(&image, 640, 360, VIEW).unwrap().is_none());
        // Un pixel en el bloque (2, 1).
        image[(200 * 640 + 300) * 4] = 255;
        let second = encoding.encode(&image, 640, 360, VIEW).unwrap().unwrap();
        let frame = Frame::parse(&second).unwrap();
        assert!(!frame.full);
        assert_eq!(frame.tiles.len(), 1);
        let tile = &frame.tiles[0];
        assert_eq!((tile.x, tile.y, tile.w, tile.h), (256, 128, 128, 128));
    }

    #[test]
    fn scales_down_and_covers_borders() {
        let mut encoding = Encoding::default();
        let mut image = vec![0u8; 1920 * 1080 * 4];
        let data = encoding.encode(&image, 1920, 1080, VIEW).unwrap().unwrap();
        let frame = Frame::parse(&data).unwrap();
        assert_eq!((frame.width, frame.height), (640, 360));
        image.iter_mut().for_each(|b| *b = 200);
        let data = encoding.encode(&image, 1920, 1080, VIEW).unwrap().unwrap();
        let frame = Frame::parse(&data).unwrap();
        let area: u32 = frame.tiles.iter().map(|t| t.w as u32 * t.h as u32).sum();
        assert_eq!(area, 640 * 360);
    }
}
