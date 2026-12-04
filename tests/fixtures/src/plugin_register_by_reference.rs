//! `register` takes the plugin by value, so that its fields move into the closures it
//! registers. Control: `self`. Rejected: `&self`.

use di::{Builder, Plugin};

pub struct Window;

pub struct Label(pub String);

pub struct LabelPlugin {
    pub text: String,
}

#[cfg(not(feature = "plugin_register_by_reference"))]
impl Plugin for LabelPlugin {
    fn register(self, builder: &mut Builder) {
        let LabelPlugin { text } = self;
        builder.attach(move |_, _: &mut Window| Label(text.clone()));
    }
}

#[cfg(feature = "plugin_register_by_reference")]
impl Plugin for LabelPlugin {
    fn register(&self, builder: &mut Builder) {
        let text = self.text.clone();
        builder.attach(move |_, _: &mut Window| Label(text.clone()));
    }
}
