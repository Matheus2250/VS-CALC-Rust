//! Images loaded from the web: avatars, banners and pictures inside posts.
//!
//! One cache is shared by the whole app (kept in the egui context). Downloads run on at most three
//! threads, every file is size capped, and textures are evicted least recently used first once
//! the memory budget is reached.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use image::{ImageReader, Limits};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_IMAGE_DOWNLOADS: usize = 3;
const IMAGE_TIMEOUT_CONNECT_SECS: u64 = 10;
const IMAGE_TIMEOUT_READ_SECS: u64 = 20;
const TEXTURE_BUDGET_BYTES: usize = 128 * 1024 * 1024;
const MAX_SLOTS: usize = 400;
const RETRY_FAILED_AFTER: Duration = Duration::from_secs(60);

/// Longest side kept for pictures and banners.
pub const LARGE: u32 = 1400;
/// Longest side kept for avatars.
pub const AVATAR: u32 = 160;

pub enum RemoteImage {
    Loading,
    Ready(TextureHandle),
    Failed(String),
    /// The memory budget is taken by other images that are on screen right now.
    Skipped,
}

type Key = (String, u32);

struct DecodedImage {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

type ImageFetchResult = Result<DecodedImage, String>;

enum State {
    Queued,
    Loading,
    Ready(TextureHandle),
    Failed(String, Instant),
}

struct Slot {
    state: State,
    last_used: u64,
}

impl Slot {
    fn bytes(&self) -> usize {
        match &self.state {
            State::Ready(texture) => texture.byte_size(),
            _ => 0,
        }
    }
}

struct ImageCache {
    slots: HashMap<Key, Slot>,
    queue: VecDeque<Key>,
    tx: Sender<(Key, ImageFetchResult)>,
    rx: Receiver<(Key, ImageFetchResult)>,
    in_flight: usize,
}

impl Default for ImageCache {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            slots: HashMap::new(),
            queue: VecDeque::new(),
            tx,
            rx,
            in_flight: 0,
        }
    }
}

/// Returns the image at `url`, scaled down to `max_side`, starting the download when needed.
/// The URL must already have been checked to be http(s).
pub fn get(ctx: &egui::Context, url: &str, max_side: u32) -> RemoteImage {
    let cache = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Arc<Mutex<ImageCache>>>(egui::Id::new("remote-image-cache"))
            .clone()
    });
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    cache.get(ctx, (url.to_string(), max_side))
}

impl ImageCache {
    fn get(&mut self, ctx: &egui::Context, key: Key) -> RemoteImage {
        let now = ctx.cumulative_pass_nr();
        self.receive(ctx);
        let result = self.lookup(key, now);
        self.start_downloads(ctx);
        result
    }

    fn lookup(&mut self, key: Key, now: u64) -> RemoteImage {
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.last_used = now;
            match &slot.state {
                State::Queued | State::Loading => return RemoteImage::Loading,
                State::Ready(texture) => return RemoteImage::Ready(texture.clone()),
                State::Failed(error, at) if at.elapsed() < RETRY_FAILED_AFTER => {
                    return RemoteImage::Failed(error.clone())
                }
                State::Failed(..) => slot.state = State::Queued,
            }
        } else {
            if !self.make_room(now) {
                return RemoteImage::Skipped;
            }
            self.slots.insert(
                key.clone(),
                Slot {
                    state: State::Queued,
                    last_used: now,
                },
            );
        }
        self.queue.push_back(key);
        RemoteImage::Loading
    }

    /// Evicts images that are not on screen until a new one fits.
    fn make_room(&mut self, now: u64) -> bool {
        loop {
            let used: usize = self.slots.values().map(Slot::bytes).sum();
            if used < TEXTURE_BUDGET_BYTES && self.slots.len() < MAX_SLOTS {
                return true;
            }
            let victim = self
                .slots
                .iter()
                .filter(|(_, slot)| {
                    slot.last_used + 1 < now && !matches!(slot.state, State::Loading)
                })
                .min_by_key(|(_, slot)| slot.last_used)
                .map(|(key, _)| key.clone());
            let Some(victim) = victim else { return false };
            self.slots.remove(&victim);
            self.queue.retain(|queued| queued != &victim);
        }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok((key, result)) = self.rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            let Some(slot) = self.slots.get_mut(&key) else { continue };
            slot.state = match result {
                Ok(decoded) => {
                    let pixels = ColorImage::from_rgba_unmultiplied(
                        [decoded.width, decoded.height],
                        &decoded.rgba,
                    );
                    State::Ready(ctx.load_texture("remote-image", pixels, TextureOptions::LINEAR))
                }
                Err(error) => State::Failed(error, Instant::now()),
            };
        }
    }

    fn start_downloads(&mut self, ctx: &egui::Context) {
        while self.in_flight < MAX_IMAGE_DOWNLOADS {
            let Some(key) = self.queue.pop_front() else { break };
            let Some(slot) = self.slots.get_mut(&key) else { continue };
            if !matches!(slot.state, State::Queued) {
                continue;
            }
            slot.state = State::Loading;
            let tx = self.tx.clone();
            let worker_ctx = ctx.clone();
            let worker_key = key.clone();
            let spawned = std::thread::Builder::new()
                .name("remote-image".to_string())
                .spawn(move || {
                    let result = fetch_and_decode_image(&worker_key.0, worker_key.1);
                    let _ = tx.send((worker_key, result));
                    worker_ctx.request_repaint();
                });
            match spawned {
                Ok(_) => self.in_flight += 1,
                Err(_) => {
                    slot.state = State::Failed(
                        "Failed to start image download".to_string(),
                        Instant::now(),
                    )
                }
            }
        }
    }
}

fn fetch_and_decode_image(url: &str, max_side: u32) -> ImageFetchResult {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(IMAGE_TIMEOUT_CONNECT_SECS))
        .timeout_read(Duration::from_secs(IMAGE_TIMEOUT_READ_SECS))
        .build();
    let response = agent.get(url).call().map_err(|e| e.to_string())?;
    if let Some(length) = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok())
    {
        if length > MAX_IMAGE_BYTES {
            return Err("Image is too large".to_string());
        }
    }
    let mut bytes = Vec::new();
    let mut reader = response.into_reader().take(MAX_IMAGE_BYTES + 1);
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to download image: {e}"))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("Image is too large".to_string());
    }

    let mut image_reader = ImageReader::new(std::io::Cursor::new(bytes.as_slice()))
        .with_guessed_format()
        .map_err(|e| format!("Unsupported image: {e}"))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    image_reader.limits(limits);
    let decoded = image_reader
        .decode()
        .map_err(|e| format!("Failed to decode image: {e}"))?;

    let (width, height) = (decoded.width(), decoded.height());
    if width == 0 || height == 0 {
        return Err("Image is empty".to_string());
    }
    let image = if width > max_side || height > max_side {
        let scale = (max_side as f32 / width.max(height) as f32).min(1.0);
        let new_width = ((width as f32 * scale).round() as u32).max(1);
        let new_height = ((height as f32 * scale).round() as u32).max(1);
        decoded.resize_exact(new_width, new_height, image::imageops::FilterType::Triangle)
    } else {
        decoded
    };
    let rgba = image.to_rgba8();
    let width = rgba.width() as usize;
    let height = rgba.height() as usize;
    let pixels = rgba.into_raw();
    if width == 0 || height == 0 {
        return Err("Image is empty".to_string());
    }
    Ok(DecodedImage { width, height, rgba: pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(ctx: &egui::Context, side: usize, last_used: u64) -> Slot {
        let image = ColorImage::filled([side, side], egui::Color32::WHITE);
        Slot {
            state: State::Ready(ctx.load_texture("t", image, TextureOptions::LINEAR)),
            last_used,
        }
    }

    #[test]
    fn evicts_the_oldest_images_once_over_budget() {
        let ctx = egui::Context::default();
        let mut cache = ImageCache::default();
        // 1024 x 1024 RGBA = 4 MiB each.
        for i in 0..40u64 {
            cache.slots.insert((format!("u{i}"), LARGE), ready(&ctx, 1024, i));
        }
        assert!(cache.make_room(1000));
        let used: usize = cache.slots.values().map(Slot::bytes).sum();
        assert!(used < TEXTURE_BUDGET_BYTES);
        assert!(!cache.slots.contains_key(&("u0".to_string(), LARGE)));
        assert!(cache.slots.contains_key(&("u39".to_string(), LARGE)));
    }

    #[test]
    fn never_evicts_what_is_on_screen() {
        let ctx = egui::Context::default();
        let mut cache = ImageCache::default();
        for i in 0..40u64 {
            cache.slots.insert((format!("u{i}"), LARGE), ready(&ctx, 1024, 500));
        }
        assert!(matches!(
            cache.lookup(("new".to_string(), LARGE), 500),
            RemoteImage::Skipped
        ));
        assert_eq!(cache.slots.len(), 40);
    }

    #[test]
    fn same_url_is_queued_once() {
        let mut cache = ImageCache::default();
        for _ in 0..3 {
            assert!(matches!(
                cache.lookup(("u".to_string(), AVATAR), 1),
                RemoteImage::Loading
            ));
        }
        assert_eq!(cache.queue.len(), 1);
    }
}
