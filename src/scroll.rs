//! Scroll-Aufnahme: nimmt einen Fensterbereich laufend auf, während gescrollt wird,
//! und setzt die Einzelbilder zu einem langen Bild zusammen.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Pos2, Rect, Vec2};
use image::{imageops, RgbaImage};

/// Spalten je Zeilen-Signatur (mittlere Helligkeit).
const BINS: usize = 64;
/// Obergrenze des Gesamtbilds (80 Mio. Pixel ≈ 320 MB).
const MAX_PIXELS: usize = 80_000_000;
/// Höchster Restfehler relativ zum Bildinhalt, bei dem zwei Bilder als passend gelten.
const MAX_RATIO: f32 = 0.35;

type Row = [u8; BINS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nichts gescrollt (oder nur eine kleine Animation).
    Same,
    Moved,
    /// Kein gemeinsamer Inhalt mit dem letzten passenden Bild.
    Lost,
    /// Maximale Bildgröße erreicht.
    Full,
}

/// Setzt gleich große Einzelbilder anhand ihres vertikalen Versatzes zusammen.
pub struct Stitcher {
    w: usize,
    h: usize,
    /// Signatur des letzten passenden Bildes.
    prev: Vec<Row>,
    /// Oberkante des letzten passenden Bildes im Gesamtbild.
    pos: i64,
    canvas: Vec<u8>,
}

impl Stitcher {
    pub fn new(first: &RgbaImage) -> Self {
        Self {
            w: first.width() as usize,
            h: first.height() as usize,
            prev: signature(first),
            pos: 0,
            canvas: first.as_raw().clone(),
        }
    }

    pub fn height(&self) -> usize {
        self.canvas.len() / (self.w * 4)
    }

    pub fn fits(&self, img: &RgbaImage) -> bool {
        (img.width() as usize, img.height() as usize) == (self.w, self.h)
    }

    pub fn push(&mut self, img: &RgbaImage) -> Step {
        let cur = signature(img);
        // Feste Kopf-/Fußzeilen ändern sich nicht: nur den Bereich dazwischen vergleichen.
        let changed = |y: &usize| self.prev[*y].iter().zip(&cur[*y]).any(|(a, b)| a.abs_diff(*b) > 2);
        let Some(top) = (0..self.h).find(changed) else { return Step::Same };
        let bottom = (0..self.h).rev().find(changed).unwrap_or(top) + 1;
        if bottom - top < 40 {
            return Step::Same;
        }
        let shift = match find_shift(&self.prev, &cur, top, bottom) {
            Some(0) => return Step::Same,
            Some(d) => d,
            None if mostly_equal(&self.prev, &cur) => return Step::Same,
            None => return Step::Lost,
        };
        let pos = self.pos + shift;
        let grow = pos + self.h as i64 - self.height() as i64;
        if grow > 0 {
            if (self.height() + grow as usize) * self.w > MAX_PIXELS {
                return Step::Full;
            }
            // Naht mitten in der Überlappung: überschreibt die alte Fußzeile, behält die Kopfzeile nur oben.
            let seam = (top as i64 + (bottom as i64 - grow - top as i64).max(0) / 2) as usize;
            let stride = self.w * 4;
            self.canvas.truncate((pos as usize + seam) * stride);
            self.canvas.extend_from_slice(&img.as_raw()[seam * stride..]);
        }
        self.pos = pos;
        self.prev = cur;
        Step::Moved
    }

    pub fn finish(self) -> Option<RgbaImage> {
        let h = self.height() as u32;
        RgbaImage::from_raw(self.w as u32, h, self.canvas)
    }
}

/// Mittlere Helligkeit je Spaltenblock für jede Zeile; der rechte Rand (Scrollbalken) bleibt außen vor.
fn signature(img: &RgbaImage) -> Vec<Row> {
    let w = img.width() as usize;
    let used = (w - w / 50).max(1);
    img.as_raw()
        .chunks_exact(w * 4)
        .map(|row| {
            std::array::from_fn(|b| {
                let x0 = b * used / BINS;
                let x1 = ((b + 1) * used / BINS).max(x0 + 1);
                let sum: u32 = row[x0 * 4..x1 * 4]
                    .chunks_exact(4)
                    .map(|p| (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8)
                    .sum();
                (sum / (x1 - x0) as u32) as u8
            })
        })
        .collect()
}

fn distance(a: &Row, b: &Row) -> u32 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u32).sum()
}

/// Unterscheiden sich die Bilder nur stellenweise (z. B. laufendes Video)?
fn mostly_equal(prev: &[Row], cur: &[Row]) -> bool {
    let cost: u32 = prev.iter().zip(cur).map(|(a, b)| distance(a, b)).sum();
    let energy: u32 = cur.windows(2).map(|p| distance(&p[0], &p[1])).sum();
    (cost as f32) < energy as f32 * 0.3
}

/// Versatz `d` mit `cur[y] == prev[y + d]` (positiv = nach unten gescrollt).
/// Verglichen werden nur Zeilen mit Inhalt – leere Flächen passen überall.
fn find_shift(prev: &[Row], cur: &[Row], top: usize, bottom: usize) -> Option<i64> {
    // Unveränderte Spalten (feste Seitenleisten) ausblenden.
    let mut active = [false; BINS];
    for y in top..bottom {
        for (b, on) in active.iter_mut().enumerate() {
            *on |= prev[y][b].abs_diff(cur[y][b]) > 2;
        }
    }
    let mask = |r: &Row| -> Row { std::array::from_fn(|b| if active[b] { r[b] } else { 0 }) };
    let prev: Vec<Row> = prev[top..bottom].iter().map(mask).collect();
    let cur: Vec<Row> = cur[top..bottom].iter().map(mask).collect();
    let n = cur.len();
    let rows: Vec<(usize, u32)> =
        (1..n).map(|y| (y, distance(&cur[y], &cur[y - 1]))).filter(|(_, e)| *e >= 12).collect();

    let ratio = |d: i64| -> Option<f32> {
        let lo = (-d).max(0) as usize;
        let hi = (n as i64 - d.max(0)) as usize;
        let part = &rows[rows.partition_point(|r| r.0 <= lo)..rows.partition_point(|r| r.0 < hi)];
        if part.len() < 6 {
            return None;
        }
        let energy: u32 = part.iter().map(|r| r.1).sum();
        let limit = (energy as f32 * MAX_RATIO) as u32;
        let mut cost = 0;
        for (y, _) in part {
            // Beide Seiten der Kante, sonst passt bei gleichförmigen Zeilen auch ein Versatz daneben.
            let p = (*y as i64 + d) as usize;
            cost += distance(&cur[*y], &prev[p]) + distance(&cur[*y - 1], &prev[p - 1]);
            if cost > limit {
                return None;
            }
        }
        Some(cost as f32 / energy as f32)
    };
    let max = n as i64 - (n as i64 / 10).max(20);
    let hits: Vec<(i64, f32)> = (-max..=max).filter_map(|d| Some((d, ratio(d)?))).collect();
    let best = hits.iter().map(|h| h.1).fold(f32::MAX, f32::min);
    // Bei sich wiederholendem Inhalt den kleinsten Versatz nehmen.
    hits.into_iter().filter(|h| h.1 <= best + 0.03).map(|h| h.0).min_by_key(|d| d.abs())
}

/// Aufzunehmender Ausschnitt eines Fensters (logische Koordinaten).
#[derive(Clone, Debug)]
pub struct Target {
    pub window: u32,
    pub window_size: Vec2,
    /// Ausschnitt relativ zum Fenster.
    pub rect: Rect,
    /// Oberkante links des Ausschnitts auf dem Bildschirm (global).
    pub screen_pos: Pos2,
}

impl Target {
    /// Nimmt das Fenster selbst auf: Kadras Bedienfeld kann so nie im Bild landen.
    fn grab(&self) -> Option<RgbaImage> {
        let img = crate::platform::capture_window(self.window)?;
        let s = img.width() as f32 / self.window_size.x.max(1.0);
        let x = ((self.rect.min.x * s).round().max(0.0) as u32).min(img.width());
        let y = ((self.rect.min.y * s).round().max(0.0) as u32).min(img.height());
        let w = ((self.rect.width() * s).round() as u32).min(img.width() - x);
        let h = ((self.rect.height() * s).round() as u32).min(img.height() - y);
        (w > 0 && h > 0).then(|| imageops::crop_imm(&img, x, y, w, h).to_image())
    }
}

#[derive(Clone, Copy, Default)]
pub struct Status {
    pub height: usize,
    pub warning: Option<&'static str>,
}

/// Laufende Scroll-Aufnahme in einem eigenen Thread.
pub struct Session {
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    pub result: Receiver<Option<RgbaImage>>,
}

impl Session {
    pub fn start(target: Target, ctx: egui::Context) -> Self {
        let (tx, result) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(Status::default()));
        let (stop2, status2) = (stop.clone(), status.clone());
        std::thread::spawn(move || {
            let mut stitcher: Option<Stitcher> = None;
            loop {
                // Vor dem Prüfen merken, damit nach „Fertig“ noch ein letztes Bild dazukommt.
                let last = stop2.load(Ordering::Relaxed);
                let warning = match (target.grab(), &mut stitcher) {
                    (None, _) => Some("Fenster ist nicht sichtbar"),
                    (Some(img), None) => {
                        stitcher = Some(Stitcher::new(&img));
                        None
                    }
                    (Some(img), Some(s)) if !s.fits(&img) => Some("Fenstergröße wurde geändert"),
                    (Some(img), Some(s)) => match s.push(&img) {
                        Step::Same | Step::Moved => None,
                        Step::Lost => Some("Zu schnell – etwas zurückscrollen"),
                        Step::Full => Some("Maximale Länge erreicht"),
                    },
                };
                let height = stitcher.as_ref().map_or(0, |s| s.height());
                *status2.lock().unwrap() = Status { height, warning };
                ctx.request_repaint();
                if last {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            let _ = tx.send(stitcher.and_then(Stitcher::finish));
            ctx.request_repaint();
        });
        Self { stop, status, result }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| *s).unwrap_or_default()
    }

    /// Aufnahme beenden; das Bild kommt danach über `result`.
    pub fn finish(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn finishing(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Auch beim Abbrechen darf der Thread nicht weiterlaufen.
impl Drop for Session {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const W: u32 = 320;
    const VIEW: u32 = 300;

    /// Seite aus „Textzeilen“ mit Leerräumen, jede Zeile anders.
    fn page(h: u32) -> RgbaImage {
        RgbaImage::from_fn(W, h, |x, y| {
            let line = y / 24;
            let ink = y % 24 < 12 && line % 7 != 0 && {
                let mut v = (x / 6).wrapping_mul(2_654_435_761) ^ line.wrapping_mul(1_597_334_677) ^ (y % 24 / 3).wrapping_mul(805_459_861);
                v ^= v >> 15;
                v = v.wrapping_mul(2_246_822_519);
                (v >> 13) % 2 == 0
            };
            if ink { Rgba([30, 30, 30, 255]) } else { Rgba([255, 255, 255, 255]) }
        })
    }

    fn view(page: &RgbaImage, y: u32) -> RgbaImage {
        imageops::crop_imm(page, 0, y, W, VIEW).to_image()
    }

    #[test]
    fn stitches_scrolled_page_exactly() {
        let p = page(1500);
        let mut s = Stitcher::new(&view(&p, 0));
        // Kleine und große Schritte, Stillstand und Zurückscrollen
        for y in [0, 3, 50, 210, 210, 120, 330, 500, 700, 860, 1000, 1190, 1200] {
            assert_ne!(s.push(&view(&p, y)), Step::Lost, "bei {y}");
            assert_eq!(s.pos, y as i64);
        }
        assert!(s.finish().unwrap() == p);
    }

    #[test]
    fn fixed_header_and_footer_appear_once() {
        let p = page(1000);
        let framed = |y: u32| {
            let mut v = view(&p, y);
            for (x, row, px) in v.enumerate_pixels_mut() {
                if row < 40 {
                    *px = Rgba([200, (x % 90) as u8, 0, 255]);
                } else if row >= VIEW - 30 {
                    *px = Rgba([0, (x % 70) as u8, 200, 255]);
                }
            }
            v
        };
        let mut s = Stitcher::new(&framed(0));
        for y in [60, 200, 333, 450, 600, 700] {
            assert_eq!(s.push(&framed(y)), Step::Moved, "bei {y}");
        }
        let out = s.finish().unwrap();
        assert_eq!(out.height(), 1000);
        for y in 0..1000 {
            let got = out.get_pixel(5, y);
            if y < 40 {
                assert_eq!(got.0[0], 200, "Kopfzeile {y}");
            } else if y >= 970 {
                assert_eq!(got.0[2], 200, "Fußzeile {y}");
            } else {
                assert_eq!(got, p.get_pixel(5, y), "Inhalt {y}");
            }
        }
    }

    #[test]
    fn too_fast_scrolling_recovers_after_scrolling_back() {
        let p = page(1500);
        let mut s = Stitcher::new(&view(&p, 0));
        assert_eq!(s.push(&view(&p, 900)), Step::Lost);
        assert_eq!(s.height(), VIEW as usize);
        assert_eq!(s.push(&view(&p, 150)), Step::Moved);
        assert_eq!(s.height(), VIEW as usize + 150);
    }
}
