//! Listening, and this PC's addresses on the home network.
use std::io;
use std::mem::{ManuallyDrop, size_of_val};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::os::windows::io::{AsRawSocket, FromRawSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::*;

/// Closes its socket when dropped, which also wakes the thread that waits on it.
pub struct Closer {
    pub port: u16,
    socket: SOCKET,
    stopped: Arc<AtomicBool>,
}

impl Drop for Closer {
    fn drop(&mut self) {
        self.stopped.store(true, SeqCst);
        unsafe { closesocket(self.socket) };
    }
}

/// `exclusive` keeps other programs from sharing the port.
pub fn listen(ip: Ipv4Addr, port: u16, exclusive: bool, serve: impl Fn(TcpStream) + Send + Sync + 'static) -> io::Result<Closer> {
    let l = ManuallyDrop::new(if exclusive { bind_alone(ip, port)? } else { TcpListener::bind((ip, port))? });
    let closer = Closer { port: l.local_addr()?.port(), socket: SOCKET(l.as_raw_socket() as usize), stopped: Arc::default() };
    let (stopped, serve, open) = (closer.stopped.clone(), Arc::new(serve), Arc::new(AtomicUsize::new(0)));
    thread::spawn(move || {
        while !stopped.load(SeqCst) {
            let Ok((c, _)) = l.accept() else {
                thread::sleep(Duration::from_millis(50));
                continue;
            };
            own(&c);
            if open.load(SeqCst) > 60 {
                continue;
            }
            open.fetch_add(1, SeqCst);
            let (serve, count) = (serve.clone(), open.clone());
            let worker = thread::Builder::new().spawn(move || {
                let _ = c.set_nodelay(true);
                let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = c.set_write_timeout(Some(Duration::from_secs(5)));
                serve(c);
                count.fetch_sub(1, SeqCst);
            });
            if worker.is_err() {
                open.fetch_sub(1, SeqCst);
            }
        }
    });
    Ok(closer)
}

/// Edge is started by us and would inherit our connections. The port then stays taken until Edge closes, also after we have quit.
fn own(s: &impl AsRawSocket) {
    let _ = unsafe { SetHandleInformation(HANDLE(s.as_raw_socket() as _), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) };
}

fn bind_alone(ip: Ipv4Addr, port: u16) -> io::Result<TcpListener> {
    let check = |r: i32| if r == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }.0)) };
    unsafe {
        check(WSAStartup(0x202, &mut WSADATA::default()))?;
        let l = TcpListener::from_raw_socket(socket(AF_INET.0 as i32, SOCK_STREAM, 0)?.0 as u64); // closes the socket on the way out
        own(&l);
        let s = SOCKET(l.as_raw_socket() as usize);
        check(setsockopt(s, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, Some(&1i32.to_ne_bytes())))?;
        let at = SOCKADDR_IN::from(SocketAddrV4::new(ip, port));
        check(bind(s, (&raw const at).cast(), size_of_val(&at) as i32))?;
        check(windows::Win32::Networking::WinSock::listen(s, 128))?;
        Ok(l)
    }
}

/// Answers each packet from the home network with what `reply` makes of it.
pub fn answer(ip: Ipv4Addr, port: u16, reply: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + 'static) -> io::Result<Closer> {
    let u = ManuallyDrop::new(UdpSocket::bind((ip, port))?);
    let closer = Closer { port, socket: SOCKET(u.as_raw_socket() as usize), stopped: Arc::default() };
    let stopped = closer.stopped.clone();
    thread::spawn(move || {
        let mut b = [0; 512];
        while !stopped.load(SeqCst) {
            match u.recv_from(&mut b) {
                Ok((n, from)) if is_private(from.ip()) => _ = reply(&b[..n]).map(|r| u.send_to(&r, from)),
                Ok(_) => {}
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
    });
    Ok(closer)
}

/// Home-network ranges only: nothing from the internet is ever answered.
pub fn is_private(a: std::net::IpAddr) -> bool {
    let std::net::IpAddr::V4(a) = a else { return false };
    a.is_private() || a.is_loopback() || a.is_link_local() || a.octets()[0] == 100 && (64..128).contains(&a.octets()[1])
}

#[derive(Clone, Copy)]
pub struct Own {
    pub ip: Ipv4Addr,
    pub broadcast: Ipv4Addr,
}

unsafe fn ipv4(a: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    unsafe {
        let s = a.lpSockaddr;
        if s.is_null() || (*s).sa_family != AF_INET { None } else { Some((*s.cast::<SOCKADDR_IN>()).sin_addr.into()) }
    }
}

/// This PC's own addresses, the one with a route to the router first.
pub fn addresses() -> Vec<Own> {
    let (mut with, mut without) = (Vec::new(), Vec::new());
    unsafe {
        let (mut size, mut buffer) = (16 << 10, Vec::<u64>::new());
        for _ in 0..4 {
            buffer.resize(size as usize / 8 + 1, 0);
            let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
            match GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(buffer.as_mut_ptr().cast()), &mut size) {
                0 => break,
                111 => {} // too small; size now says how much it takes
                _ => return Vec::new(),
            }
            buffer.clear();
        }
        let mut next = if buffer.is_empty() { std::ptr::null() } else { buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>() };
        while let Some(n) = next.as_ref() {
            next = n.Next;
            if n.OperStatus != IfOperStatusUp || n.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let (mut gateway, mut g) = (false, n.FirstGatewayAddress);
            while let Some(a) = g.as_ref() {
                gateway |= ipv4(&a.Address).is_some_and(|a| !a.is_unspecified());
                g = a.Next;
            }
            let mut u = n.FirstUnicastAddress;
            while let Some(a) = u.as_ref() {
                if let Some(ip) = ipv4(&a.Address).filter(|ip| is_private((*ip).into())) {
                    let host = u32::MAX.checked_shr(a.OnLinkPrefixLength as u32).unwrap_or(0);
                    if gateway { &mut with } else { &mut without }.push(Own { ip, broadcast: (ip.to_bits() | host).into() });
                }
                u = a.Next;
            }
        }
    }
    with.append(&mut without);
    with
}

/// Calls back shortly after this PC joins or leaves a network. Costs nothing in between.
pub fn on_change(act: impl Fn() + Send + 'static) {
    thread::spawn(move || {
        while unsafe { NotifyAddrChange(std::ptr::null_mut(), std::ptr::null()) } == 0 {
            thread::sleep(Duration::from_millis(1500));
            act();
        }
    });
}
