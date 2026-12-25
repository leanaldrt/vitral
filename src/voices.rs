// Clear voices: the dialogue louder and the explosions lower, with the filters of
// FFmpeg that libmpv brings.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::mpv::Player;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voices {
    #[default]
    Off,
    Clear,
    /// Almost everything at the same low level.
    Night,
}

impl Voices {
    pub const ALL: [Self; 3] = [Self::Off, Self::Clear, Self::Night];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Clear => "clear",
            Self::Night => "night",
        }
    }

    pub fn from_str(name: &str) -> Self {
        Self::ALL.into_iter().find(|voices| voices.as_str() == name).unwrap_or_default()
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Clear,
            Self::Clear => Self::Night,
            Self::Night => Self::Off,
        }
    }

    /// The `af` of libmpv for a sound with so many channels.
    fn filters(self, channels: usize) -> String {
        let levels = match self {
            Self::Off => return String::new(),
            Self::Clear => "acompressor=threshold=0.04:ratio=3:attack=5:release=300:makeup=2.5,\
                            alimiter=limit=0.9:level=0",
            Self::Night => "acompressor=threshold=0.02:ratio=8:attack=3:release=400:makeup=5,\
                            alimiter=limit=0.6:level=0",
        };
        // Films keep the voices in a channel of their own. With only two, a filter
        // finds what both have in common, which is where the voices are.
        let voices = if matches!(channels, 3 | 5..) {
            "aformat=channel_layouts=5.1,\
             pan=stereo|FL=FC+0.4*FL+0.3*BL+0.2*LFE|FR=FC+0.4*FR+0.3*BR+0.2*LFE"
        } else {
            "aformat=channel_layouts=stereo,dialoguenhance=original=1:enhance=1.5:voice=2,\
             pan=stereo|FL=0.7*FL+FC|FR=0.7*FR+FC"
        };
        format!("lavfi=[{voices},{levels}]")
    }
}

/// Keeps the filters right for the file that plays.
#[derive(Default)]
pub struct VoiceFilter {
    applied: RefCell<String>,
}

impl VoiceFilter {
    /// Music stays as it was made.
    pub fn sync(&self, player: &Player, voices: Voices, video: bool) {
        let filters = if video && voices != Voices::Off {
            // Not known until the sound starts.
            let Some(channels) = player.get_f64("audio-params/channel-count") else { return };
            voices.filters(channels as usize)
        } else {
            String::new()
        };
        if *self.applied.borrow() != filters {
            if let Err(err) = player.set_property_string("af", &filters) {
                eprintln!("Vitral: cannot change the sound filters: {err}");
            }
            self.applied.replace(filters);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48000;

    /// How much louder the noise of a film is than its voice, in dB, once filtered.
    fn difference(voices: Voices, channels: u16) -> f64 {
        let dir = std::env::temp_dir()
            .join(format!("vitral-voices-{}-{}-{channels}", std::process::id(), voices.as_str()));
        std::fs::create_dir_all(&dir).unwrap();
        let (film, out) = (dir.join("film.wav"), dir.join("out.wav"));
        let spec = hound::WavSpec {
            channels,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&film, spec).unwrap();
        let mut noise = 1u32;
        for n in 0..RATE * 6 {
            let time = f64::from(n) / f64::from(RATE);
            let voice = if time < 3.0 { (time * 440.0 * std::f64::consts::TAU).sin() * 0.02 } else { 0.0 };
            for channel in 0..channels {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let loud = if time >= 3.0 { f64::from(noise) / f64::from(u32::MAX) - 0.5 } else { 0.0 };
                // The third one of six is the center.
                let sample = match (channels, channel) {
                    (6, 2) => voice,
                    (6, _) => loud,
                    _ => voice + loud,
                };
                wav.write_sample((sample * 32767.0) as i16).unwrap();
            }
        }
        wav.finalize().unwrap();
        let player = Player::new_listener(&out.to_string_lossy(), "0", 60.0).unwrap();
        player.set_property_string("af", &voices.filters(channels.into())).unwrap();
        player.load_file(&film.to_string_lossy(), "replace").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !player.get_flag("eof-reached").unwrap_or(false) && player.file_ended().is_none() {
            assert!(std::time::Instant::now() < deadline, "the film did not end");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // The number that decides the filters, before they change it.
        assert_eq!(player.get_f64("audio-params/channel-count"), Some(channels.into()));
        drop(player);
        let samples: Vec<f64> = hound::WavReader::open(&out)
            .unwrap()
            .samples::<i16>()
            .map(|sample| f64::from(sample.unwrap()))
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        let level = |from: f64, to: f64| {
            let part = &samples[(from * 8000.0) as usize..(to * 8000.0) as usize];
            10.0 * (part.iter().map(|sample| sample * sample).sum::<f64>() / part.len() as f64).log10()
        };
        level(4.0, 5.5) - level(1.0, 2.5)
    }

    #[test]
    fn explosions_come_closer_to_the_voices() {
        for channels in [2, 6] {
            let [off, clear, night] = Voices::ALL.map(|voices| difference(voices, channels));
            assert!(clear < off - 6.0, "{channels} channels: {off} {clear} {night}");
            assert!(night < clear - 2.0, "{channels} channels: {off} {clear} {night}");
        }
    }

    #[test]
    fn the_choice_is_kept_by_name() {
        for voices in Voices::ALL {
            assert_eq!(Voices::from_str(voices.as_str()), voices);
        }
        assert_eq!(Voices::from_str("?"), Voices::Off);
        assert!(Voices::Off.filters(2).is_empty());
    }
}
