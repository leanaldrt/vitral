// Keeps the media panel of Windows up to date with what plays.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::media::{MediaItem, MediaKind, PlaylistState};
use crate::mpv::Player;
use crate::platform::media_controls::{Button, Info, MediaControls, Status};
use gtk::prelude::*;
use libadwaita as adw;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use tokio::sync::mpsc::UnboundedSender;

/// Longest side in pixels of the picture in the panel.
const PICTURE_SIZE: i32 = 320;

pub struct NowPlaying {
    window: adw::ApplicationWindow,
    buttons: UnboundedSender<Button>,
    /// Joined when something plays first; `None` if Windows refused.
    controls: OnceCell<Option<MediaControls>>,
    status: Cell<Status>,
    neighbours: Cell<Option<(bool, bool)>>,
    /// The file and texts on the panel.
    shown: RefCell<Option<(String, Info)>>,
}

impl NowPlaying {
    pub fn new(window: adw::ApplicationWindow, buttons: UnboundedSender<Button>) -> Rc<Self> {
        Rc::new(Self {
            window,
            buttons,
            controls: OnceCell::new(),
            status: Cell::new(Status::Closed),
            neighbours: Cell::default(),
            shown: RefCell::default(),
        })
    }

    /// Cheap when nothing changed, so it may run on every refresh.
    pub fn update(self: &Rc<Self>, player: &Player, state: &PlaylistState, playing: bool) {
        let item = state
            .current
            .and_then(|index| state.items.get(index))
            .filter(|item| item.kind != MediaKind::Image);
        let Some(item) = item else {
            if self.status.replace(Status::Closed) != Status::Closed {
                self.shown.take();
                self.report(|controls| controls.set_status(Status::Closed));
            }
            return;
        };
        // The tags are those of the previous file until this one opens.
        if player.get_string("path").as_ref() != Some(&item.path) {
            return;
        }
        let info = info_of(item, &super::window::tag(player, "title"), &super::window::tag(player, "artist"));
        let changed = {
            let shown = self.shown.borrow();
            shown.as_ref().is_none_or(|(path, known)| *path != item.path || *known != info)
        };
        if changed {
            self.shown.replace(Some((item.path.clone(), info.clone())));
            self.report(|controls| controls.show(&info));
            self.load_picture(item);
        }
        let neighbours = (state.step(-1).is_some(), state.step(1).is_some());
        if self.neighbours.replace(Some(neighbours)) != Some(neighbours) {
            self.report(|controls| controls.set_neighbours(neighbours.0, neighbours.1));
        }
        let status = if playing { Status::Playing } else { Status::Paused };
        if self.status.replace(status) != status {
            self.report(|controls| controls.set_status(status));
        }
    }

    fn load_picture(self: &Rc<Self>, item: &MediaItem) {
        let this = self.clone();
        let path = item.path.clone();
        super::thumbs::load(&item.path, item.kind, PICTURE_SIZE, move |texture| {
            let current = this.shown.borrow().as_ref().is_some_and(|(shown, _)| *shown == path);
            if let Some(texture) = texture.filter(|_| current) {
                let file = texture.save_to_png_bytes();
                this.report(|controls| controls.set_picture(&file));
            }
        });
    }

    /// Playback never depends on the panel, so a failure is only printed.
    fn report(&self, change: impl FnOnce(&MediaControls) -> Result<(), i32>) {
        let controls = self.controls.get_or_init(|| {
            let window = crate::platform::window_handle(&self.window)?;
            let buttons = self.buttons.clone();
            MediaControls::new(window, move |button| {
                let _ = buttons.send(button);
            })
            .inspect_err(|err| eprintln!("Vitral: no Windows media controls: {err:#x}"))
            .ok()
        });
        if let Some(Err(err)) = controls.as_ref().map(change) {
            eprintln!("Vitral: the Windows media controls failed: {err:#x}");
        }
    }
}

/// Songs use their tags. Videos use the file name, as the playlist does: the
/// title inside a video is often that of whoever made the file.
fn info_of(item: &MediaItem, title: &str, artist: &str) -> Info {
    let music = item.kind == MediaKind::Audio;
    if music && !title.is_empty() {
        Info { music, title: title.into(), artist: artist.into() }
    } else {
        Info {
            music,
            title: item.title.clone(),
            artist: if music { artist.into() } else { String::new() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_show_their_tags_and_videos_their_name() {
        let item = |kind| MediaItem {
            path: "x".into(),
            kind,
            title: "Ep 1".into(),
        };
        let song = info_of(&item(MediaKind::Audio), "Song", "Band");
        assert_eq!((song.title.as_str(), song.artist.as_str()), ("Song", "Band"));
        assert_eq!(info_of(&item(MediaKind::Audio), "", "Band").title, "Ep 1");
        let video = info_of(&item(MediaKind::Video), "ripped by x", "x");
        assert_eq!((video.title.as_str(), video.artist.as_str()), ("Ep 1", ""));
    }
}
