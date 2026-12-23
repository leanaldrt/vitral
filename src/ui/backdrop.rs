// Background of the music page in the colours of the cover.
// SPDX-License-Identifier: GPL-3.0-or-later

use gtk::prelude::*;

type Color = [u8; 3];

/// Every cover is read at about this many points, whatever its size.
const SAMPLES: usize = 10_000;
const HUES: usize = 12;
/// The most light a background may give off so that white text, dimmed text
/// included, stays readable over it.
const MAX_LUMINANCE: f64 = 0.05;

pub struct Backdrop {
    pub widget: gtk::Box,
    css: gtk::CssProvider,
}

impl Backdrop {
    /// Fills the page around `child`.
    pub fn new(child: &impl IsA<gtk::Widget>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("music-backdrop");
        child.set_vexpand(true);
        widget.append(child);
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &widget.display(),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        Self { widget, css }
    }

    /// Without a cover the window's own background shows.
    pub fn set_cover(&self, cover: Option<&gdk::MemoryTexture>) {
        let css = cover.map_or_else(String::new, |cover| {
            let mut downloader = gdk::TextureDownloader::new(cover);
            downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
            let (pixels, stride) = downloader.download_bytes();
            let row = cover.width() as usize * 4;
            let pixels = pixels.chunks(stride).flat_map(|line| line[..row].chunks_exact(4));
            let step = (cover.width() as usize * cover.height() as usize / SAMPLES).max(1);
            gradient(main_colors(pixels.step_by(step).map(|pixel| [pixel[0], pixel[1], pixel[2]])))
        });
        self.css.load_from_string(&css);
    }
}

fn gradient([first, second]: [Color; 2]) -> String {
    let css = |[red, green, blue]: Color| format!("rgb({red}, {green}, {blue})");
    format!(
        ".music-backdrop {{ background-image: linear-gradient(155deg, {}, {} 65%, #131218); }}",
        css(readable(first)),
        css(readable(second)),
    )
}

/// The two colours that stand out most. Vivid points count more than dull ones,
/// because most covers have more shadow than colour.
fn main_colors(pixels: impl Iterator<Item = Color>) -> [Color; 2] {
    #[derive(Clone, Copy, Default)]
    struct Group {
        sum: [f64; 3],
        weight: f64,
    }
    impl Group {
        fn add(&mut self, color: Color, weight: f64) {
            for (sum, channel) in self.sum.iter_mut().zip(color) {
                *sum += f64::from(channel) * weight;
            }
            self.weight += weight;
        }
        fn color(&self) -> Color {
            self.sum.map(|sum| (sum / self.weight.max(f64::EPSILON)).round() as u8)
        }
    }

    let mut hues = [Group::default(); HUES];
    let mut all = Group::default();
    for color in pixels {
        all.add(color, 1.0);
        let [red, green, blue] = color.map(f64::from);
        let high = red.max(green).max(blue);
        let chroma = high - red.min(green).min(blue);
        // Grays have no hue worth telling.
        if chroma < 24.0 {
            continue;
        }
        let sector = if high == red {
            ((green - blue) / chroma).rem_euclid(6.0)
        } else if high == green {
            (blue - red) / chroma + 2.0
        } else {
            (red - green) / chroma + 4.0
        };
        let hue = (sector / 6.0 * HUES as f64) as usize % HUES;
        hues[hue].add(color, chroma / 255.0);
    }
    // A few stray points do not make a colour of the cover.
    let enough = all.weight * 0.01;
    let mut vivid: Vec<Group> = hues.into_iter().filter(|hue| hue.weight > enough).collect();
    vivid.sort_by(|left, right| right.weight.total_cmp(&left.weight));
    let first = vivid.first().unwrap_or(&all).color();
    let second = vivid.get(1).map_or_else(|| first.map(|channel| channel / 2), Group::color);
    [first, second]
}

/// The same colour, as dark as text over it needs.
fn readable(color: Color) -> Color {
    let light = luminance(color);
    if light <= MAX_LUMINANCE {
        return color;
    }
    let scale = MAX_LUMINANCE / light;
    color.map(|channel| (encode(decode(channel) * scale) * 255.0).floor() as u8)
}

fn luminance(color: Color) -> f64 {
    let [red, green, blue] = color.map(decode);
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn decode(channel: u8) -> f64 {
    let value = f64::from(channel) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(parts: &[(Color, usize)]) -> [Color; 2] {
        main_colors(parts.iter().flat_map(|(color, count)| std::iter::repeat_n(*color, *count)))
    }

    #[test]
    fn vivid_colors_win_over_shadows() {
        let colors = cover(&[([10, 10, 12], 800), ([220, 30, 40], 150), ([30, 60, 210], 50)]);
        assert_eq!(colors, [[220, 30, 40], [30, 60, 210]]);
    }

    #[test]
    fn a_few_stray_points_do_not_count() {
        let colors = cover(&[([220, 30, 40], 999), ([30, 60, 210], 1)]);
        assert_eq!(colors, [[220, 30, 40], [110, 15, 20]]);
    }

    #[test]
    fn a_gray_cover_stays_gray() {
        assert_eq!(cover(&[([200, 200, 200], 10)]), [[200, 200, 200], [100, 100, 100]]);
        assert_eq!(cover(&[]), [[0, 0, 0], [0, 0, 0]]);
    }

    #[test]
    fn text_stays_readable_over_any_cover() {
        for color in [[255, 255, 255], [255, 240, 0], [0, 255, 255], [255, 0, 0]] {
            let dark = readable(color);
            assert!(luminance(dark) <= MAX_LUMINANCE, "{color:?} became {dark:?}");
        }
        assert_eq!(readable([20, 10, 40]), [20, 10, 40]);
    }
}
