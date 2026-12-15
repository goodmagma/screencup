//! Automatic updates from GitHub Releases (tauri-plugin-updater). The release workflow
//! publishes a signed installer and `latest.json`; the app checks it shortly after start and
//! then every few hours, and tells the gallery (`update-available`) when a newer version
//! exists. Installing is the user's choice: it downloads, runs the installer and restarts.

use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

/// Delay before the first check, so it never slows down the start.
const FIRST_CHECK: Duration = Duration::from_secs(15);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone, Serialize)]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

/// Starts the periodic check, when enabled in the settings.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio_sleep(FIRST_CHECK).await;
        loop {
            if crate::settings::load(&app).check_updates {
                match check(&app).await {
                    Ok(Some(info)) => mark_available(&app, &info),
                    Ok(None) => {}
                    Err(e) => eprintln!("update check: {e}"),
                }
            }
            tokio_sleep(CHECK_EVERY).await;
        }
    });
}

async fn tokio_sleep(d: Duration) {
    // The async runtime is Tokio; a blocking thread keeps this module free of a direct
    // Tokio dependency.
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    Ok(update.map(|u| UpdateInfo { version: u.version, notes: u.body }))
}

/// Tells the gallery (`update-available`) and puts a blue badge with an exclamation mark on the tray icon, with the new
/// version in its tooltip. Nothing resets it: installing restarts the app.
fn mark_available(app: &AppHandle, info: &UpdateInfo) {
    let _ = app.emit("update-available", info);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_icon(Some(badged_icon()));
        let tip = crate::i18n::text(app, "update-tooltip").replace("{version}", &info.version);
        let _ = tray.set_tooltip(Some(format!("Screencup - {tip}")));
    }
}

/// The tray icon with a blue badge holding a white exclamation mark in the bottom-right corner,
/// ringed in white so it stands out on dark and light taskbars alike.
fn badged_icon() -> tauri::image::Image<'static> {
    let icon = crate::small_icon();
    let (w, h) = (icon.width(), icon.height());
    let mut rgba = icon.rgba().to_vec();
    let size = w.min(h) as f32;
    let r = size * 0.20;
    let ring = size * 0.05;
    let (cx, cy) = (w as f32 - r - ring, h as f32 - r - ring);
    // The exclamation mark: a bar with round ends, and a dot under it.
    let bar = r * 0.34;
    let (bar_top, bar_bottom) = (cy - r * 0.62 + bar / 2.0, cy + r * 0.18 - bar / 2.0);
    let dot_r = bar * 0.6;
    let dot_y = cy + r * 0.34 + dot_r;
    const WHITE: [f32; 3] = [255.0, 255.0, 255.0];
    const BLUE: [f32; 3] = [30.0, 136.0, 229.0];
    // Color of the badge at a point, or `None` outside it.
    let sample = |x: f32, y: f32| -> Option<[f32; 3]> {
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        if d > r + ring {
            return None;
        }
        if d > r {
            return Some(WHITE);
        }
        let to_bar = ((x - cx).powi(2) + (y - y.clamp(bar_top, bar_bottom)).powi(2)).sqrt();
        let to_dot = ((x - cx).powi(2) + (y - dot_y).powi(2)).sqrt();
        Some(if to_bar <= bar / 2.0 || to_dot <= dot_r { WHITE } else { BLUE })
    };
    // Antialiased: each pixel averages a grid of samples.
    const SS: u32 = 4;
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut hits) = ([0.0f32; 3], 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    if let Some(c) = sample(px, py) {
                        (0..3).for_each(|i| sum[i] += c[i]);
                        hits += 1;
                    }
                }
            }
            if hits == 0 {
                continue;
            }
            let a = hits as f32 / (SS * SS) as f32;
            let i = ((y * w + x) * 4) as usize;
            let px = &mut rgba[i..i + 4];
            // Badge blended over the icon.
            let base = px[3] as f32 / 255.0;
            let out_a = a + base * (1.0 - a);
            for c in 0..3 {
                let v = (sum[c] / hits as f32 * a + px[c] as f32 * base * (1.0 - a)) / out_a;
                px[c] = v.round() as u8;
            }
            px[3] = (out_a * 255.0).round() as u8;
        }
    }
    tauri::image::Image::new_owned(rgba, w, h)
}

/// "Check for updates" in the About window: `None` when up to date.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let found = check(&app).await?;
    if let Some(info) = &found {
        mark_available(&app, info);
    }
    Ok(found)
}

/// Downloads and runs the new installer, then restarts the app.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("no update available")?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    app.restart()
}
