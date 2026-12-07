use renamed_facade::service;

pub struct Db;
pub struct Dep;

#[service]
fn generic<T>() -> Db {
    Db
}

#[service]
fn borrowed(dep: &Dep) -> Db {
    Db
}

#[service]
unsafe fn dangerous() -> Db {
    Db
}

#[service]
fn destructured((a, b): (Dep, Dep)) -> Db {
    let _ = (a, b);
    Db
}

#[service]
fn marked(#[arg] dep: Dep) -> Db {
    Db
}

#[service]
fn opaque() -> impl Sized {
    Db
}

#[service(name = "x")]
fn named() -> Db {
    Db
}

#[service]
struct NotAFunction;

#[service]
extern "C" fn abi_service() -> Db {
    Db
}

#[service]
fn conditional(#[cfg(any())] dep: Dep) -> Db {
    Db
}

#[service]
fn nested_opaque() -> Option<impl Sized> {
    Some(Db)
}

fn main() {}
