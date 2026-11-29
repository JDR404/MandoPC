//! Mide la captura real. Solo lee la pantalla: `cargo test --release --test real_screen -- --ignored --nocapture`

use std::time::{Duration, Instant};

use mandopc::capture::{Screens, WindowsScreens};
use mandopc_core::frame::Frame;
use mandopc_core::proto::View;

#[test]
#[ignore = "necesita un escritorio desbloqueado"]
fn captures_every_monitor() {
    let screens = WindowsScreens;
    let monitors = screens.monitors();
    assert!(!monitors.is_empty());
    for (index, &monitor) in monitors.iter().enumerate() {
        let mut capture = screens.capture();
        let view = View { monitor: index as u8, width: 1280, quality: 60, fps: 60 };
        let (mut frames, mut bytes, mut full) = (0, 0, 0);
        let (start, mut spent) = (Instant::now(), Duration::ZERO);
        while start.elapsed() < Duration::from_secs(3) {
            let before = Instant::now();
            if let Some(data) = capture.frame(monitor, view).expect("captura") {
                spent += before.elapsed();
                let frame = Frame::parse(&data).expect("fotograma valido");
                if frame.full {
                    full = data.len();
                }
                frames += 1;
                bytes += data.len();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        println!(
            "monitor {index} {monitor:?}: {frames} fotogramas, completo {} KB, total {} KB, {:?} por fotograma",
            full / 1024, bytes / 1024, spent / frames.max(1)
        );
        assert!(full > 0, "falto el primer fotograma completo");
    }
}
