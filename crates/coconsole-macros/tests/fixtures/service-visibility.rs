mod api {
    pub use ::renamed_facade::service;
}

mod services {
    use crate::api::service;

    mod renamed_facade {
        mod __internal {}
    }

    pub struct Db;

    #[service]
    fn private_service() -> Db {
        Db
    }

    #[service]
    pub(crate) fn crate_service() -> Db {
        Db
    }

    #[service]
    pub fn public_service() -> Db {
        Db
    }

    pub fn touch_private() {
        let _ = private_service();
        let _ = private_service::SERVICE;
        let _ = crate_service();
        let _ = crate_service::SERVICE;
    }
}

fn main() {
    let _ = services::public_service();
    let _ = services::public_service::SERVICE;
    services::touch_private();
}
