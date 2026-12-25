//! [`Shared`]: ein Wert, den mehrere Kopien teilen, bis eine davon ihn ändert (Kopieren beim
//! Schreiben über [`Arc::make_mut`]).
//!
//! Wozu: Die nativen Apps lesen den Zustand aus einem Schnappschuss, statt auf die Kern-Sperre zu
//! warten. Ein Schnappschuss ist ein `clone()` des Zustands – mit `Shared` in den großen Teilen
//! (Seiten-, Karten-, Heft-Tabellen) kostet das nur Zählerstände. Ändert der Kern danach etwas,
//! kopiert er genau den berührten Teil; der Schnappschuss behält den alten Stand.
//!
//! Ohne Schnappschuss (PWA, Tests) gibt es nie eine zweite Kopie: `make_mut` ändert dann an Ort
//! und Stelle, das Verhalten bleibt gleich.
//!
//! [`json_object`]: JSON aus einer KI-Antwort lesen.

mod ki_json;
pub use ki_json::json_object;

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Geteilter Wert mit Kopieren beim Schreiben. Lesen über `Deref`, Ändern über `DerefMut`
/// (kopiert, falls ein Schnappschuss denselben Wert hält).
#[derive(Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Shared(Arc::new(value))
    }

    /// Teilen zwei Kopien denselben Wert (noch keine Änderung seit dem Kopieren)?
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}

impl<T: Clone> Shared<T> {
    /// Der Wert selbst (ohne Kopie, wenn ihn niemand sonst hält).
    pub fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.0)
    }
}

// Von Hand statt `derive`: `Clone` darf `T: Clone` nicht verlangen.
impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(Arc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> std::borrow::Borrow<T> for Shared<T> {
    fn borrow(&self) -> &T {
        &self.0
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Shared::new(value)
    }
}

impl<T: fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: Serialize> Serialize for Shared<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Shared<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::deserialize(d).map(Shared::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kopie_teilt_bis_zur_aenderung() {
        let mut a = Shared::new(vec![1, 2, 3]);
        let snap = a.clone();
        assert!(Shared::ptr_eq(&a, &snap));
        a.push(4);
        assert!(!Shared::ptr_eq(&a, &snap));
        assert_eq!(*snap, [1, 2, 3], "Schnappschuss behält den alten Stand");
        assert_eq!(*a, [1, 2, 3, 4]);
    }

    #[test]
    fn ohne_kopie_aendert_an_ort_und_stelle() {
        let mut a = Shared::new(vec![1]);
        let before = Arc::as_ptr(&a.0);
        a.push(2);
        assert_eq!(before, Arc::as_ptr(&a.0), "keine Kopie ohne zweiten Halter");
    }

    #[test]
    fn serde_durchsichtig() {
        let a: Shared<Vec<u8>> = serde_json::from_str("[1,2]").unwrap();
        assert_eq!(serde_json::to_string(&a).unwrap(), "[1,2]");
    }
}
