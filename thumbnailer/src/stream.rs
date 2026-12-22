// Hands the reads that libmpv makes on its own threads to the thread that owns
// the stream, because a COM object may only be used where it was received.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::io::{self, Error, ErrorKind, Read, Seek, SeekFrom};
use std::sync::mpsc::{channel, Receiver, Sender};

enum Request {
    /// From this position, at most this many bytes.
    Read(u64, usize, Sender<io::Result<Vec<u8>>>),
    Size(Sender<io::Result<u64>>),
}

/// The side that libmpv reads. Each copy has its own position.
#[derive(Clone)]
pub struct Relay {
    requests: Sender<Request>,
    position: u64,
}

pub struct Requests(Receiver<Request>);

impl Relay {
    pub fn new() -> (Self, Requests) {
        let (requests, received) = channel();
        let relay = Self {
            requests,
            position: 0,
        };
        (relay, Requests(received))
    }

    fn ask<T>(&self, request: impl FnOnce(Sender<io::Result<T>>) -> Request) -> io::Result<T> {
        let closed = || Error::from(ErrorKind::BrokenPipe);
        let (answer, answered) = channel();
        self.requests.send(request(answer)).map_err(|_| closed())?;
        answered.recv().map_err(|_| closed())?
    }
}

impl Requests {
    /// Reads `video` for the relay until every copy of it is gone.
    pub fn answer(&mut self, video: &mut (impl Read + Seek)) {
        for request in &self.0 {
            match request {
                Request::Read(position, size, answer) => {
                    let data = video.seek(SeekFrom::Start(position)).and_then(|_| {
                        let mut data = vec![0; size];
                        let read = video.read(&mut data)?;
                        data.truncate(read);
                        Ok(data)
                    });
                    let _ = answer.send(data);
                }
                Request::Size(answer) => {
                    let _ = answer.send(video.seek(SeekFrom::End(0)));
                }
            }
        }
    }
}

impl Read for Relay {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let size = buffer.len();
        let position = self.position;
        let data = self.ask(|answer| Request::Read(position, size, answer))?;
        buffer[..data.len()].copy_from_slice(&data);
        self.position += data.len() as u64;
        Ok(data.len())
    }
}

impl Seek for Relay {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let (from, offset) = match to {
            SeekFrom::Start(position) => (position, 0),
            SeekFrom::Current(offset) => (self.position, offset),
            SeekFrom::End(offset) => (self.ask(Request::Size)?, offset),
        };
        self.position = from
            .checked_add_signed(offset)
            .ok_or_else(|| Error::from(ErrorKind::InvalidInput))?;
        Ok(self.position)
    }
}
