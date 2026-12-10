//! One composition pipeline for every registry surface: it starts empty,
//! runs the explicit registration closure, validates, then seals. Each
//! registry (`Commands`, `Hooks`) keeps its discoverable associated
//! `compose` entry point; the implementation lives here once.

pub(crate) trait Composable: Sized {
    type Output;
    type Error;

    fn empty() -> Self;
    fn validate(&self) -> Result<(), Self::Error>;
    fn into_output(self) -> Self::Output;
}

pub(crate) fn compose_registry<T>(register: impl FnOnce(&mut T)) -> Result<T::Output, T::Error>
where
    T: Composable,
{
    let mut registry = T::empty();
    register(&mut registry);
    registry.validate()?;
    Ok(registry.into_output())
}
