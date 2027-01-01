//! Guest playback shares one client across loads, including concurrent preloads.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

pub(super) struct Session<T> {
    current: Mutex<Arc<T>>,
    guest_cache: Option<PathBuf>,
}

pub(super) struct Request<'a, T> {
    session: &'a Session<T>,
    pub client: Arc<T>,
    retried: bool,
}

impl<T> Session<T> {
    pub fn new(client: Arc<T>, guest_cache: Option<PathBuf>) -> Self {
        Self {
            current: Mutex::new(client),
            guest_cache,
        }
    }

    pub fn request(&self) -> Request<'_, T> {
        Request {
            session: self,
            client: self
                .current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            retried: false,
        }
    }
}

impl<T> Request<'_, T> {
    /// Reuse a concurrent refresh and never retry a second refusal on this load.
    pub fn refresh(&mut self, create: impl FnOnce(PathBuf) -> Arc<T>) -> bool {
        let Some(path) = &self.session.guest_cache else {
            return false;
        };
        if self.retried {
            return false;
        }
        self.retried = true;
        let mut current = self
            .session
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if Arc::ptr_eq(&current, &self.client) {
            *current = create(path.clone());
        }
        self.client = current.clone();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_in_client_is_never_replaced() {
        let session = Session::new(Arc::new(1), None);
        assert!(!session.request().refresh(|_| panic!()));
    }

    #[test]
    fn guest_retries_once_and_shares_the_new_client() {
        let session = Session::new(Arc::new(1), Some(PathBuf::from("cache")));
        let mut song = session.request();
        let mut preload = session.request();
        assert!(song.refresh(|_| Arc::new(2)));
        assert!(!song.refresh(|_| panic!()));
        assert!(preload.refresh(|_| panic!()));
        assert_eq!(*preload.client, 2);
        assert_eq!(*session.request().client, 2);
    }
}
