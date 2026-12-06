//! Ownership fixture, not a production DI API.
//!
//! A thread-shareable trait object cannot be made from an Rc-backed object:
//! ```compile_fail,E0277
//! use std::{fmt::Debug, rc::Rc, sync::Arc};
//! let _: Arc<dyn Debug + Send + Sync> = Arc::new((Rc::new(7),));
//! ```
//! Any does not erase a value with a non-static reference:
//! ```compile_fail,E0597
//! use std::any::Any;
//! let value = String::from("temporary");
//! let _: Box<dyn Any> = Box::new(value.as_str());
//! ```
//! The frozen API has no registration method:
//! ```compile_fail,E0599
//! use poc_01_05_di_ownership::{Builder, Key};
//! let mut registry = Builder::default().freeze();
//! registry.register(&Key::<u8>::new("x"), || Ok(7)).unwrap();
//! ```

use std::{any::Any, collections::HashMap, marker::PhantomData};

pub struct Key<T>(&'static str, PhantomData<fn() -> T>);

impl<T> Key<T> {
    pub const fn new(name: &'static str) -> Self {
        Self(name, PhantomData)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Missing(&'static str),
    Duplicate(&'static str),
    Factory(&'static str),
    TypeMismatch(&'static str),
}

type Factory<T> = Box<dyn Fn() -> Result<T, Error>>;

#[derive(Default)]
pub struct Builder(HashMap<&'static str, Box<dyn Any>>);

impl Builder {
    pub fn register<T: 'static>(
        &mut self,
        key: &Key<T>,
        make: impl Fn() -> Result<T, Error> + 'static,
    ) -> Result<(), Error> {
        if self.0.contains_key(key.0) {
            return Err(Error::Duplicate(key.0));
        }
        let factory: Factory<T> = Box::new(make);
        self.0.insert(key.0, Box::new(factory));
        Ok(())
    }

    pub fn replace<T: 'static>(
        &mut self,
        key: &Key<T>,
        make: impl Fn() -> Result<T, Error> + 'static,
    ) -> Result<(), Error> {
        let slot = self.0.get_mut(key.0).ok_or(Error::Missing(key.0))?;
        if !slot.is::<Factory<T>>() {
            return Err(Error::TypeMismatch(key.0));
        }
        let factory: Factory<T> = Box::new(make);
        *slot = Box::new(factory);
        Ok(())
    }

    pub fn freeze(self) -> Frozen {
        Frozen(self.0)
    }
}

pub struct Frozen(HashMap<&'static str, Box<dyn Any>>);

impl Frozen {
    pub fn get<T: 'static>(&self, key: &Key<T>) -> Result<T, Error> {
        self.optional(key)?.ok_or(Error::Missing(key.0))
    }

    pub fn optional<T: 'static>(&self, key: &Key<T>) -> Result<Option<T>, Error> {
        let Some(entry) = self.0.get(key.0) else {
            return Ok(None);
        };
        entry
            .downcast_ref::<Factory<T>>()
            .ok_or(Error::TypeMismatch(key.0))?()
        .map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::{Cell, OnceCell},
        rc::Rc,
        sync::Arc,
    };

    trait Read {
        fn value(&self) -> u8;
    }

    #[derive(Debug)]
    struct NoClone(u8);

    impl Read for NoClone {
        fn value(&self) -> u8 {
            self.0
        }
    }

    #[test]
    fn transient_and_concrete_or_erased_singleton() {
        let owned = Key::<NoClone>::new("owned");
        let concrete = Key::<Arc<NoClone>>::new("concrete");
        let interface = Key::<Arc<dyn Read + Send + Sync>>::new("read");
        let serial = Cell::new(0);
        let mut builder = Builder::default();
        builder
            .register(&owned, move || {
                serial.set(serial.get() + 1);
                Ok(NoClone(serial.get()))
            })
            .unwrap();
        let lazy = Rc::new(OnceCell::new());
        let access = Rc::clone(&lazy);
        builder
            .register(&concrete, move || {
                Ok(Arc::clone(access.get_or_init(|| Arc::new(NoClone(7)))))
            })
            .unwrap();
        let access = Rc::clone(&lazy);
        builder
            .register(&interface, move || {
                let service = Arc::clone(access.get_or_init(|| Arc::new(NoClone(7))));
                let erased: Arc<dyn Read + Send + Sync> = service;
                Ok(erased)
            })
            .unwrap();
        let registry = builder.freeze();
        assert!(lazy.get().is_none());
        assert_eq!(
            (
                registry.get(&owned).unwrap().0,
                registry.get(&owned).unwrap().0
            ),
            (1, 2)
        );
        let left = registry.get(&concrete).unwrap();
        assert!(Arc::ptr_eq(&left, &registry.get(&concrete).unwrap()));
        let right = registry.get(&interface).unwrap();
        assert_eq!(right.value(), 7);
        let as_interface: Arc<dyn Read + Send + Sync> = left;
        assert!(Arc::ptr_eq(&as_interface, &right));
    }

    #[test]
    fn missing_optional_differs_from_registered_failure() {
        let missing = Key::<usize>::new("missing");
        let bad = Key::<usize>::new("bad");
        let mut builder = Builder::default();
        builder
            .register(&bad, || Err(Error::Factory("bad")))
            .unwrap();
        let registry = builder.freeze();
        assert_eq!(registry.optional(&missing), Ok(None));
        assert_eq!(registry.get(&missing), Err(Error::Missing("missing")));
        assert_eq!(registry.optional(&bad), Err(Error::Factory("bad")));
    }

    #[test]
    fn explicit_replacement_before_freeze_and_non_send_transient() {
        let key = Key::<Rc<u8>>::new("local");
        let mut builder = Builder::default();
        assert_eq!(
            builder.replace(&key, || Ok(Rc::new(2))),
            Err(Error::Missing("local"))
        );
        builder.register(&key, || Ok(Rc::new(1))).unwrap();
        assert_eq!(
            builder.register(&key, || Ok(Rc::new(2))),
            Err(Error::Duplicate("local"))
        );
        builder.replace(&key, || Ok(Rc::new(2))).unwrap();
        assert_eq!(*builder.freeze().get(&key).unwrap(), 2);
    }
}
