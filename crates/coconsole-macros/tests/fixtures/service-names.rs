mod api {
    pub use ::renamed_facade::service;
}

mod services {
    use crate::api::service;

    mod renamed_facade {
        mod __internal {}
    }

    pub struct S;

    #[service]
    pub fn straße() -> S {
        S
    }

    #[service]
    pub fn strasse() -> S {
        S
    }
}

fn main() {
    let _ = services::straße();
    let _ = services::straße::SERVICE;
    let _ = services::strasse();
    let _ = services::strasse::SERVICE;
}
