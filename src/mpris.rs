// MPRIS D-Bus integration (org.mpris.MediaPlayer2).
// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(unix)]
use mpris_server::{Metadata, PlaybackStatus, Player, Time};
use std::sync::mpsc::Sender;

#[derive(Clone, Debug)]
pub enum Command {
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
    Stop,
    SeekRelative(i64),
    SetPosition(i64),
    SetVolume(f64),
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub length_us: i64,
    pub position_us: i64,
    pub playing: bool,
    pub volume: f64,
}

/// Without D-Bus there is no media-key or desktop integration. The returned
/// sender is accepted and dropped, so the rest of the app is unchanged.
#[cfg(not(unix))]
pub fn start(commands: Sender<Command>) -> tokio::sync::mpsc::UnboundedSender<Snapshot> {
    let _ = commands;
    let (snapshots, _updates) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
    snapshots
}

#[cfg(unix)]
pub fn start(commands: Sender<Command>) -> tokio::sync::mpsc::UnboundedSender<Snapshot> {
    let (snapshots, mut updates) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(err) => {
                eprintln!("Vitral: cannot start the MPRIS runtime: {err}");
                return;
            }
        };
        runtime.block_on(async move {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async move {
                    let player = match Player::builder("vitral")
                        .identity("Vitral")
                        .can_play(true)
                        .can_pause(true)
                        .can_go_next(true)
                        .can_go_previous(true)
                        .can_seek(true)
                        .can_control(true)
                        .build()
                        .await
                    {
                        Ok(player) => player,
                        Err(err) => {
                            eprintln!("Vitral: MPRIS unavailable: {err}");
                            return;
                        }
                    };

                    {
                        let tx = commands.clone();
                        player.connect_play_pause(move |_| {
                            let _ = tx.send(Command::PlayPause);
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_play(move |_| {
                            let _ = tx.send(Command::Play);
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_pause(move |_| {
                            let _ = tx.send(Command::Pause);
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_next(move |_| {
                            let _ = tx.send(Command::Next);
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_previous(move |_| {
                            let _ = tx.send(Command::Previous);
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_stop(move |_| {
                            let _ = tx.send(Command::Stop);
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_seek(move |_, offset| {
                            let _ = tx.send(Command::SeekRelative(offset.as_micros()));
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_set_position(move |_, _track, position| {
                            let _ = tx.send(Command::SetPosition(position.as_micros()));
                        });
                    }
                    {
                        let tx = commands.clone();
                        player.connect_set_volume(move |_, volume| {
                            let _ = tx.send(Command::SetVolume(volume));
                        });
                    }

                    tokio::task::spawn_local(player.run());

                    while let Some(snapshot) = updates.recv().await {
                        let metadata = Metadata::builder()
                            .title(snapshot.title)
                            .artist([snapshot.artist])
                            .album(snapshot.album)
                            .length(Time::from_micros(snapshot.length_us))
                            .build();
                        player.set_position(Time::from_micros(snapshot.position_us));
                        let _ = player.set_metadata(metadata).await;
                        let status = if snapshot.playing {
                            PlaybackStatus::Playing
                        } else {
                            PlaybackStatus::Paused
                        };
                        let _ = player.set_playback_status(status).await;
                        let _ = player
                            .set_volume(snapshot.volume.clamp(0.0, 1.0))
                            .await;
                    }
                })
                .await;
        });
    });
    snapshots
}
