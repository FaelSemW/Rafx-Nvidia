//! The Kuromi animation embedded in the launcher.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use eframe::egui;

use crate::assets;

const FRAME_MS: u128 = 140;

pub struct Kuromi {
    frames: Vec<egui::TextureHandle>,
    pending: Option<Receiver<Vec<egui::ColorImage>>>,
    start: Instant,
}

impl Kuromi {
    pub fn new(ctx: &egui::Context) -> Self {
        let first = ctx.load_texture(
            "kuromi-0",
            color_image(assets::KUROMI_FRAMES[0]),
            egui::TextureOptions::LINEAR,
        );
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new()
            .name("rafx-kuromi".into())
            .spawn(move || {
                let rest: Vec<_> = assets::KUROMI_FRAMES[1..]
                    .iter()
                    .map(|bytes| color_image(bytes))
                    .collect();
                let _ = tx.send(rest);
            });
        Kuromi {
            frames: vec![first],
            pending: Some(rx),
            start: Instant::now(),
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(images) => {
                self.pending = None;
                for (i, img) in images.into_iter().enumerate() {
                    let handle = ctx.load_texture(
                        format!("kuromi-{}", i + 1),
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.frames.push(handle);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.pending = None,
        }
    }

    /// Frame 0 when still; the animation cycles while `animate` is on and extra frames are loaded.
    pub fn texture(&self, animate: bool) -> &egui::TextureHandle {
        if !animate || self.frames.len() <= 1 {
            return &self.frames[0];
        }
        let i = (self.start.elapsed().as_millis() / FRAME_MS) as usize % self.frames.len();
        &self.frames[i]
    }
}

pub fn color_image(bytes: &[u8]) -> egui::ColorImage {
    let img = image::load_from_memory(bytes)
        .expect("the embedded art decodes")
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

pub fn icon() -> egui::IconData {
    let img = image::load_from_memory(assets::ICON)
        .expect("the embedded icon decodes")
        .to_rgba8();
    egui::IconData {
        rgba: img.as_raw().clone(),
        width: img.width(),
        height: img.height(),
    }
}
