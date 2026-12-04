//! What a failed create returns, and how registrations are named in it and in panics.

use std::any::type_name;
use std::error::Error as StdError;
use std::fmt;
use std::panic::Location;

/// Where something was registered: the call, and the plugin that was registering, if the call
/// ran inside one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub(crate) site: &'static Location<'static>,
    pub(crate) by: Option<&'static str>,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.by {
            Some(by) => write!(f, "{} by `{by}`", self.site),
            None => write!(f, "{}", self.site),
        }
    }
}

/// A mod as it is reported: the child type it attaches and where it was registered.
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    pub(crate) child: &'static str,
    pub(crate) site: Place,
}

impl Origin {
    /// `the patch` or `the mod that attaches `C``.
    pub(crate) fn describe(self) -> String {
        if self.child == type_name::<()>() {
            "the patch".to_string()
        } else {
            format!("the mod that attaches `{}`", self.child)
        }
    }
}

/// Why a create failed: the error of the constructor that failed, together with the parent type
/// it was creating, the child type of the mod, the place where the mod was registered and the
/// plugin that registered it.
///
/// One allocation, made when the constructor fails; nothing is allocated for a create that
/// succeeds. The constructor's own error is reached with [`Error::downcast_ref`], or as the
/// [`source`](StdError::source) of this one. It is two pointers. `Result<Scope<P>, Error>` is
/// the size of the scope where the parent has a bit pattern it never uses, as a `bool` or a
/// `String` in it has, and 8 bytes larger on a 64-bit target where it has none.
///
/// ```
/// use std::fmt;
///
/// use di::{Builder, Plugin};
///
/// struct Window;
/// struct Connection;
///
/// #[derive(Debug)]
/// struct Offline;
///
/// impl fmt::Display for Offline {
///     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
///         f.write_str("offline")
///     }
/// }
///
/// impl std::error::Error for Offline {}
///
/// struct DbPlugin;
///
/// impl Plugin for DbPlugin {
///     fn register(self, builder: &mut Builder) {
///         builder.try_attach(|_, _: &mut Window| Err::<Connection, _>(Offline));
///     }
/// }
///
/// let mut builder = Builder::new();
/// builder.add(DbPlugin);
/// let registry = builder.build();
/// let Err(error) = registry.cx().try_create(Window) else {
///     panic!("the connection fails")
/// };
/// assert!(error.is::<Offline>());
/// assert!(error.registered_by().is_some_and(|plugin| plugin.ends_with("DbPlugin")));
/// assert!(error.to_string().ends_with("failed: offline"));
/// ```
pub struct Error(Box<Failure<dyn StdError + Send + Sync>>);

/// What an [`Error`] holds. The constructor's error is the last field, so that a
/// `Box<Failure<E>>` turns into a `Box<Failure<dyn Error>>` without a second allocation.
struct Failure<E: ?Sized> {
    parent: &'static str,
    child: &'static str,
    site: Place,
    source: E,
}

impl Error {
    /// The failure of the constructor of a mod of `P` that attaches `C`, registered at `site`.
    #[cold]
    #[inline(never)]
    pub(crate) fn new<P, C, E: StdError + Send + Sync + 'static>(error: E, site: Place) -> Error {
        Error(Box::new(Failure {
            parent: type_name::<P>(),
            child: type_name::<C>(),
            site,
            source: error,
        }))
    }

    /// The parent type whose create failed.
    pub fn parent(&self) -> &'static str {
        self.0.parent
    }

    /// The child type of the mod whose constructor failed; `()` for a patch.
    pub fn child(&self) -> &'static str {
        self.0.child
    }

    /// Where the mod whose constructor failed was registered.
    pub fn site(&self) -> &'static Location<'static> {
        self.0.site.site
    }

    /// The type name of the plugin that registered the mod whose constructor failed; `None` if
    /// the mod was registered outside of any plugin.
    pub fn registered_by(&self) -> Option<&'static str> {
        self.0.site.by
    }

    /// The constructor's own error, if it is a `T`. Looks through the errors of nested creates:
    /// a mod whose constructor failed with the `Error` of a create it ran passes on the error
    /// of the innermost constructor.
    pub fn downcast_ref<T: StdError + 'static>(&self) -> Option<&T> {
        let mut error: &(dyn StdError + 'static) = &self.0.source;
        loop {
            if let Some(found) = error.downcast_ref::<T>() {
                return Some(found);
            }
            error = &error.downcast_ref::<Error>()?.0.source;
        }
    }

    /// Whether the constructor's own error, or that of a nested create, is a `T`.
    pub fn is<T: StdError + 'static>(&self) -> bool {
        self.downcast_ref::<T>().is_some()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let origin = Origin {
            child: self.0.child,
            site: self.0.site,
        };
        write!(
            f,
            "creating `{}`: {} registered at {} failed: {}",
            self.0.parent,
            origin.describe(),
            self.0.site,
            &self.0.source
        )
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Error")
            .field("parent", &self.0.parent)
            .field("child", &self.0.child)
            .field("site", &self.0.site.site)
            .field("registered_by", &self.0.site.by)
            .field("source", &&self.0.source)
            .finish()
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0.source)
    }
}
