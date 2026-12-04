//! A method of the parent that takes the parent by value cannot be called through a scope,
//! which only lends its parent: what `Deref` gives is `&P` and `&mut P`. Control: the parent is
//! taken out first. This is the one name of the scope API a parent cannot keep to itself as a
//! method call: `scope.into_parent()` is not `Scope::into_parent(scope)`, it is an error.

use di::Scope;

pub struct Token(pub String);

impl Token {
    pub fn into_parent(self) -> String {
        self.0
    }
}

#[cfg(not(feature = "parent_method_by_value"))]
pub fn unwrap(token: Scope<Token>) -> String {
    Scope::into_parent(token).into_parent()
}

#[cfg(feature = "parent_method_by_value")]
pub fn unwrap(token: Scope<Token>) -> String {
    token.into_parent()
}
