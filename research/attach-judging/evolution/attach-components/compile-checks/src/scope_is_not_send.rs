//! A scope does not cross threads: it holds an `Rc` and `Box<dyn Any>` components, and `di`
//! implements no auto trait by hand. Control: the bare parent type is `Send`.

struct Parent(u32);

fn assert_send<T: Send>() {}

fn probe() {
    #[cfg(not(feature = "scope_is_not_send"))]
    assert_send::<Parent>();
    #[cfg(feature = "scope_is_not_send")]
    assert_send::<di::Scope<Parent>>();
}
