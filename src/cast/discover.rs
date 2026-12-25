// Finds the televisions of the network: they answer a question sent to everybody.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::http::{self, header, Url};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EVERYBODY: (Ipv4Addr, u16) = (Ipv4Addr::new(239, 255, 255, 250), 1900);
/// Some networks lose these messages, so they are repeated.
const ROUNDS: u32 = 4;
const ROUND: Duration = Duration::from_secs(3);
const TARGETS: [&str; 2] = [
    "urn:schemas-upnp-org:device:MediaRenderer:1",
    "urn:schemas-upnp-org:service:AVTransport:1",
];

/// A device of the network that plays what it is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tv {
    pub name: String,
    pub model: String,
    pub(super) transport: Url,
    pub(super) volume: Option<Url>,
}

/// The addresses of this computer, one for each network it is in.
fn addresses() -> Vec<Ipv4Addr> {
    let mut found = HashSet::new();
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        let own = (name.as_str(), 0).to_socket_addrs().into_iter().flatten();
        found.extend(own.filter_map(|address| match address.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        }));
    }
    if let Some(IpAddr::V4(ip)) = towards(EVERYBODY.into()) {
        found.insert(ip);
    }
    found.retain(|ip| !ip.is_unspecified());
    if found.len() > 1 {
        found.retain(|ip| !ip.is_loopback());
    }
    found.into_iter().collect()
}

/// The address of this computer in the network where `other` is. Sends nothing.
pub(super) fn towards(other: SocketAddr) -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(other).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// Calls `found` with each television, as they answer. Takes a while.
pub fn find(cancel: &AtomicBool, mut found: impl FnMut(Tv)) {
    let sockets: Vec<UdpSocket> = addresses()
        .into_iter()
        .filter_map(|address| {
            let socket = UdpSocket::bind((address, 0)).ok()?;
            crate::platform::multicast_from(&socket, address);
            socket.set_multicast_ttl_v4(2).ok()?;
            socket.set_read_timeout(Some(Duration::from_millis(100))).ok()?;
            Some(socket)
        })
        .collect();
    let mut known = HashSet::new();
    // A device that takes long to describe itself must not hold the others.
    let (sender, described) = mpsc::channel();
    let mut buffer = [0; 4096];
    let mut names = HashSet::new();
    if sockets.is_empty() {
        return;
    }
    for _ in 0..ROUNDS {
        let until = Instant::now() + ROUND;
        for socket in &sockets {
            for target in TARGETS {
                let question = format!(
                    "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\n\
                     MAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n"
                );
                let _ = socket.send_to(question.as_bytes(), EVERYBODY);
            }
        }
        while Instant::now() < until {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            for socket in &sockets {
                let Ok((size, from)) = socket.recv_from(&mut buffer) else { continue };
                let answer = String::from_utf8_lossy(&buffer[..size]).into_owned();
                let url = header(&answer, "location").and_then(Url::parse);
                // One that speaks for another device is not trusted.
                let Some(url) = url.filter(|url| url.host.ip() == from.ip()) else { continue };
                if known.insert(url.path.clone() + &url.host.to_string()) {
                    let sender = sender.clone();
                    std::thread::spawn(move || {
                        if let Ok((200, xml)) = http::request(&url, "GET", "", "") {
                            let _ = sender.send(describe(&url, &xml));
                        }
                    });
                }
            }
            for tv in described.try_iter().flatten() {
                if names.insert((tv.transport.host, tv.transport.path.clone())) {
                    found(tv);
                }
            }
        }
    }
}

/// Reads the description that a device gives of itself.
fn describe(url: &Url, xml: &str) -> Option<Tv> {
    let base = http::text(xml, "URLBase").and_then(|base| url.join(&base));
    let base = base.as_ref().unwrap_or(url);
    let control = |kind: &str| {
        let service = http::elements(xml, "service").into_iter().find(|service| {
            http::text(service, "serviceType").is_some_and(|found| found.contains(kind))
        })?;
        base.join(&http::text(service, "controlURL")?)
    };
    let transport = control(":service:AVTransport:")?;
    let words = |name: &str| http::text(xml, name).filter(|text| !text.is_empty());
    let model = words("modelName").unwrap_or_default();
    Some(Tv {
        name: words("friendlyName").unwrap_or_else(|| url.host.ip().to_string()),
        model,
        transport,
        volume: control(":service:RenderingControl:"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_television_describes_itself() {
        let url = Url::parse("http://192.168.1.5:9197/dmr").unwrap();
        let service = |kind: &str, link: &str| {
            format!("<service><serviceType>urn:schemas-upnp-org:service:{kind}:1</serviceType><controlURL>{link}</controlURL></service>")
        };
        let xml = format!(
            "<root><device><friendlyName>Tele &amp; living</friendlyName><modelName>QN55</modelName><serviceList>{}{}</serviceList></device></root>",
            service("RenderingControl", "/upnp/control/RenderingControl1"),
            service("AVTransport", "upnp/control/AVTransport1"),
        );
        let tv = describe(&url, &xml).unwrap();
        assert_eq!((tv.name.as_str(), tv.model.as_str()), ("Tele & living", "QN55"));
        assert_eq!(tv.transport.path, "/upnp/control/AVTransport1");
        assert_eq!(tv.volume.unwrap().path, "/upnp/control/RenderingControl1");
        // A router also describes itself, but does not play.
        assert_eq!(describe(&url, &service("WANIPConnection", "/x")), None);
        let elsewhere = service("AVTransport", "http://10.0.0.1/x");
        assert_eq!(describe(&url, &elsewhere), None);
    }
}
