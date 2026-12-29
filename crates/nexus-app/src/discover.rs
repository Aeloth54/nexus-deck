//! The phone app asks the network "who has Nexus?" and this PC answers: who it is, where it is, and
//! the address of its network card, needed to turn it on. For an approved phone it signs the answer
//! with the key they share: whoever pretends to be this PC can't.

use nexus_server::{Phones, valid_phone};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::w;

/// The same in the app: `android/app/src/main/kotlin/deck/nexus/Net.kt`. A never-used number and
/// the phone's id follow.
const QUESTION: &str = "nexus?2";

/// Listens on the same port as the server, but UDP. If it can't, everything else still works.
pub async fn answer(place: SocketAddrV4, phones: Arc<Phones>) {
    let port = place.port();
    let socket = match UdpSocket::bind(place).await {
        Ok(socket) => socket,
        Err(e) => {
            tracing::warn!("the phone app won't find this PC by itself: {e}");
            return;
        }
    };
    let (id, name) = (machine(), name());
    let mut heard = [0u8; 128];
    loop {
        // Windows also reports an error when whoever asked has already left: carry on.
        let (size, from) = match socket.recv_from(&mut heard).await {
            Ok(got) => got,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let asked = std::str::from_utf8(&heard[..size]).ok().and_then(question);
        let Some((nonce, phone)) = asked.filter(|_| at_home(from)) else {
            continue;
        };
        // The address from which this PC reaches that very phone, even with a VPN on.
        let Some(ip) = towards(from) else { continue };
        let app = nexus_server::phone_app_version();
        let mut reply = serde_json::json!({
            "nexus": 2, "id": id, "name": name, "ip": ip, "port": port, "app": app,
        });
        // The network card is only for those already approved.
        let mac = mac_of(ip).unwrap_or_default();
        let text = format!("here:{nonce}:{id}:{ip}:{port}:{mac}:{app}");
        if let Some(proof) = phones.sign(phone, &text) {
            reply["mac"] = mac.into();
            reply["proof"] = proof.into();
        }
        let _ = socket.send_to(reply.to_string().as_bytes(), from).await;
    }
}

/// The number and the phone written in the question.
fn question(text: &str) -> Option<(&str, &str)> {
    let mut words = text.split(' ');
    let (hello, nonce, phone) = (words.next()?, words.next()?, words.next()?);
    let good = hello == QUESTION && valid_phone(nonce) && valid_phone(phone);
    (good && words.next().is_none()).then_some((nonce, phone))
}

/// `connect` on UDP picks the network card, it sends nothing.
fn towards(place: SocketAddr) -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(place).ok()?;
    socket.local_addr().ok().map(|a| a.ip())
}

/// The PC's address on the home network: that of a real card connected to a router. VPNs and
/// virtual machine networks are not.
pub fn home_address() -> Option<IpAddr> {
    let mut best = None::<(u32, Ipv4Addr)>;
    adapters(|adapter, ip| {
        let real = matches!(adapter.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211)
            && adapter.OperStatus == IfOperStatusUp
            && !adapter.FirstGatewayAddress.is_null()
            && ip.is_private();
        if real && best.is_none_or(|(metric, _)| adapter.Ipv4Metric < metric) {
            best = Some((adapter.Ipv4Metric, ip));
        }
    });
    best.map(|(_, ip)| ip.into())
        .or_else(|| towards((Ipv4Addr::new(192, 0, 2, 1), 9).into()))
}

/// Only to those on the home network.
fn at_home(from: SocketAddr) -> bool {
    match from.ip() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(_) => false,
    }
}

fn name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

/// It stays the same even if the PC changes address or name. It's a hash: Windows' own code doesn't
/// leave.
fn machine() -> String {
    use sha2::{Digest, Sha256};
    let guid = guid().unwrap_or_else(name);
    let print = Sha256::digest(format!("nexus:{guid}"));
    print[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn guid() -> Option<String> {
    let mut text = [0u16; 64];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: `size` is the real size of `text`, in bytes.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Cryptography"),
            w!("MachineGuid"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let end = text.iter().position(|c| *c == 0)?;
    (read.is_ok() && end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}

/// The physical address of the card that has this IP.
fn mac_of(ip: IpAddr) -> Option<String> {
    let mut found = None;
    adapters(|adapter, own| {
        if ip == own && adapter.PhysicalAddressLength == 6 {
            let mac = adapter.PhysicalAddress[..6].iter();
            let parts: Vec<_> = mac.map(|b| format!("{b:02x}")).collect();
            found = Some(parts.join(":"));
        }
    });
    found
}

/// Every network card, with each of its addresses.
fn adapters(mut look: impl FnMut(&IP_ADAPTER_ADDRESSES_LH, Ipv4Addr)) {
    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size = 16 * 1024u32;
    // Between one call and the next another card may appear.
    for _ in 0..3 {
        let mut room = vec![0u64; (size as usize).div_ceil(8)];
        let first = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `room` is aligned and at least `size` bytes long.
        let code = unsafe {
            GetAdaptersAddresses(u32::from(AF_INET.0), flags, None, Some(first), &mut size)
        };
        if code == ERROR_BUFFER_OVERFLOW.0 {
            continue;
        }
        if code != NO_ERROR.0 {
            return;
        }
        let mut next = first.cast_const();
        // SAFETY: Windows wrote the lists inside `room`, which lives until the end of the loop.
        while let Some(adapter) = unsafe { next.as_ref() } {
            let mut address = adapter.FirstUnicastAddress.cast_const();
            while let Some(one) = unsafe { address.as_ref() } {
                let place = one.Address.lpSockaddr.cast::<SOCKADDR_IN>();
                // SAFETY: with AF_INET every address is a SOCKADDR_IN.
                if let Some(place) = unsafe { place.as_ref() } {
                    let ip = u32::from_be(unsafe { place.sin_addr.S_un.S_addr });
                    look(adapter, Ipv4Addr::from_bits(ip));
                }
                address = one.Next.cast_const();
            }
            next = adapter.Next.cast_const();
        }
        return;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answers_only_the_right_question() {
        let spare = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = spare.local_addr().unwrap().port();
        drop(spare);
        let phones = Arc::new(Phones::open(None).unwrap());
        let (nonce, known, other) = ("1".repeat(32), "a".repeat(32), "b".repeat(32));
        phones.approve(&known, "prova").unwrap();
        // Only this PC: on every address the firewall of Windows would ask, at each new build.
        let here = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        tokio::spawn(answer(here, phones.clone()));
        tokio::time::sleep(Duration::from_millis(200)).await;
        let phone = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut reply = [0u8; 512];
        let mut ask = async |text: String| {
            phone
                .send_to(text.as_bytes(), ("127.0.0.1", port))
                .await
                .unwrap();
            let wait = Duration::from_secs(1);
            let got = tokio::time::timeout(wait, phone.recv_from(&mut reply)).await;
            let (size, _) = got.ok()?.unwrap();
            serde_json::from_slice::<serde_json::Value>(&reply[..size]).ok()
        };
        for bad in [
            "altro".into(),
            "nexus?1".into(),
            format!("nexus?2 {nonce} ../x"),
        ] {
            assert_eq!(ask(bad).await, None);
        }
        let stranger = ask(format!("nexus?2 {nonce} {other}")).await.unwrap();
        assert_eq!(
            (&stranger["port"], &stranger["ip"]),
            (&port.into(), &"127.0.0.1".into())
        );
        assert_eq!(stranger["id"].as_str().unwrap().len(), 16);
        assert!(stranger["app"].as_u64().unwrap() > 0);
        assert!(stranger["mac"].is_null() && stranger["proof"].is_null());
        let friend = ask(format!("nexus?2 {nonce} {known}")).await.unwrap();
        let text = |k: &str| friend[k].as_str().unwrap().to_owned();
        let signed = format!(
            "here:{nonce}:{}:127.0.0.1:{port}:{}:{}",
            text("id"),
            text("mac"),
            friend["app"]
        );
        assert!(phones.right(&known, &signed, &text("proof")));
    }

    #[test]
    fn it_does_not_answer_outside_the_home() {
        assert!(at_home("192.168.1.9:5000".parse().unwrap()));
        assert!(!at_home("8.8.8.8:5000".parse().unwrap()));
    }
}
