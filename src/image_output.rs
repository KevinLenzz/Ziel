use std::io;

#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::OpenOptions,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use eframe::egui::ColorImage;
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

#[cfg(not(target_arch = "wasm32"))]
pub(super) type Artifact = PathBuf;

#[cfg(target_arch = "wasm32")]
pub(super) struct Artifact {
    pub filename: &'static str,
    pub bytes: Vec<u8>,
}

#[cfg(not(target_arch = "wasm32"))]
fn output_png(
    prefix: &str,
    pixels: &[u8],
    width: u32,
    height: u32,
    color: ExtendedColorType,
) -> io::Result<PathBuf> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "ziel-{prefix}-{}-{timestamp}.png",
        std::process::id()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&path)?;
    let result = {
        let mut writer = BufWriter::new(file);
        PngEncoder::new(&mut writer)
            .write_image(pixels, width, height, color)
            .map_err(io::Error::other)
            .and_then(|()| writer.flush())
    };
    if let Err(error) = result {
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

#[cfg(target_arch = "wasm32")]
fn output_png(
    prefix: &str,
    pixels: &[u8],
    width: u32,
    height: u32,
    color: ExtendedColorType,
) -> io::Result<Artifact> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(pixels, width, height, color)
        .map_err(io::Error::other)?;
    let filename = match prefix {
        "conversation" => "ziel-conversation.png",
        _ => "ziel-screenshot.png",
    };
    Ok(Artifact { filename, bytes })
}

pub(super) fn save_pair(image: &image::RgbImage) -> io::Result<Artifact> {
    output_png(
        "conversation",
        image.as_raw(),
        image.width(),
        image.height(),
        ExtendedColorType::Rgb8,
    )
}

pub(super) fn save_screenshot(shot: &ColorImage) -> io::Result<Artifact> {
    let pixels: Vec<u8> = shot
        .pixels
        .iter()
        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
        .collect();
    output_png(
        "preview",
        &pixels,
        shot.width() as u32,
        shot.height() as u32,
        ExtendedColorType::Rgba8,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn show_in_file_manager(path: &Path) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("图片没有所在目录"))?;
    let (program, target) = match std::env::consts::OS {
        "linux" | "freebsd" | "openbsd" | "netbsd" => ("xdg-open", folder),
        "macos" => ("open", folder),
        "windows" => ("explorer.exe", folder),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "当前系统不支持打开文件管理器",
            ));
        }
    };
    let mut child = Command::new(program).arg(target).spawn()?;
    std::thread::Builder::new().spawn(move || {
        let _ = child.wait();
    })?;
    Ok(())
}
