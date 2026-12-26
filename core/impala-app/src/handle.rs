//! Geteilter Zugriff auf eine [`Session`]: Sync und Drive laufen auf eigenen Threads und greifen
//! über einen Griff zu, den die Hülle stellt (ihre Lese-/Schreibsperre samt Änderungsmeldung).

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::Session;

/// Lesend parallel, schreibend exklusiv. Die Hülle meldet beim Freigeben der Schreibsperre die
/// gesammelten Änderungen ([`crate::Changes`]) an die App.
pub trait SessionHandle: Clone + Send + Sync + 'static {
    type Read<'a>: Deref<Target = Session>
    where
        Self: 'a;
    type Write<'a>: DerefMut<Target = Session>
    where
        Self: 'a;
    fn read(&self) -> Self::Read<'_>;
    fn write(&self) -> Self::Write<'_>;
    fn with_storage<T>(&self, f: impl FnOnce(&impala_storage::SqliteStorage) -> T) -> T {
        f(&self.read().storage)
    }
    fn with_state<T>(&self, f: impl FnOnce(&impala_model::State) -> T) -> T {
        f(self.read().model.state())
    }
}

/// Einfachster Griff (Tests): Sperre ohne Änderungsmeldung.
impl SessionHandle for Arc<RwLock<Session>> {
    type Read<'a> = RwLockReadGuard<'a, Session>;
    type Write<'a> = RwLockWriteGuard<'a, Session>;

    fn read(&self) -> Self::Read<'_> {
        RwLock::read(self).unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> Self::Write<'_> {
        RwLock::write(self).unwrap_or_else(|e| e.into_inner())
    }
}
