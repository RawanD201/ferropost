//! How many connections one client may hold open at a time.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};

/// Far more than a browser or a mail provider's image proxy opens. An idle
/// HTTP/2 connection may stay for ever, so without a limit one address
/// could use up every file descriptor.
const MAX_CONNECTIONS: usize = 512;

/// Who a connection counts against; `None` for one that is not limited.
type KeyOf = dyn Fn(IpAddr) -> Option<String> + Send + Sync;

#[derive(Clone)]
pub struct Clients {
    open: Arc<Mutex<HashMap<String, usize>>>,
    key_of: Arc<KeyOf>,
}

impl Clients {
    pub fn new(key_of: impl Fn(IpAddr) -> Option<String> + Send + Sync + 'static) -> Self {
        Self {
            open: Arc::default(),
            key_of: Arc::new(key_of),
        }
    }

    /// Counts a connection until the returned place is dropped; `None` when
    /// the client has too many open.
    pub fn enter(&self, peer: IpAddr) -> Option<Place> {
        let key = (self.key_of)(peer);
        if let Some(key) = &key {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            let count = open.entry(key.clone()).or_default();
            if *count >= MAX_CONNECTIONS {
                return None;
            }
            *count += 1;
        }
        Some(Place {
            open: self.open.clone(),
            key,
        })
    }
}

/// An open connection's place in the count.
pub struct Place {
    open: Arc<Mutex<HashMap<String, usize>>>,
    key: Option<String>,
}

impl Drop for Place {
    fn drop(&mut self) {
        let Some(key) = &self.key else { return };
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = open.get_mut(key) {
            *count -= 1;
            if *count == 0 {
                open.remove(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_are_limited_per_client() {
        let clients = Clients::new(|ip| (!ip.is_loopback()).then(|| ip.to_string()));
        let one = IpAddr::from([203, 0, 113, 9]);
        let mut held: Vec<Place> = (0..MAX_CONNECTIONS)
            .map(|_| clients.enter(one).expect("place"))
            .collect();
        assert!(clients.enter(one).is_none());
        assert!(
            clients.enter(IpAddr::from([203, 0, 113, 10])).is_some(),
            "another client"
        );
        held.pop();
        held.push(
            clients
                .enter(one)
                .expect("a closed connection frees its place"),
        );
        held.clear();
        assert!(clients.open.lock().expect("lock").is_empty());

        let proxy = IpAddr::from([127, 0, 0, 1]);
        let _proxied: Vec<Place> = (0..=MAX_CONNECTIONS)
            .map(|_| clients.enter(proxy).expect("not limited"))
            .collect();
    }
}
