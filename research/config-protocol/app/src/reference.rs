//! Check 4: a reference of every registered feature's options, generated from
//! the registry at runtime (schemars schemas rendered as TOML by the kernel).

use config_kernel::{Registry, Sources};
use feature_blog::Blog;
use feature_mailer::Mailer;
use feature_newsletter::Newsletter;

use crate::outcome::Outcome;

const C: u8 = 4;

pub fn run(out: &mut Outcome) {
    let two = Registry::new().add::<Mailer>().add::<Blog>();
    let reference = two.reference();
    println!("----- reference for [mailer, blog] -----");
    print!("{reference}");
    println!("----- end -----");

    for needle in ["[mailer]", "[blog]", "[blog.comments]", "[blog.feeds.default]"] {
        out.check(C, reference.contains(needle), format!("reference has table {needle}"));
    }
    out.check(C, !reference.contains("[newsletter]"), "reference omits the unregistered newsletter");
    for needle in [
        "# Seconds to wait for the transport.",
        "# integer (uint32), 1..=300",
        "# string, length 1..=80",
        "# merge: entries from every source are appended",
        "# merge: the topmost source that sets it replaces it whole",
        "transports = [\"sendmail\"]",
    ] {
        out.check(C, reference.contains(needle), format!("reference has line {needle:?}"));
    }
    // `from` has a garde custom email rule and `path` a garde prefix("/") rule;
    // schemars reads neither, so their type lines carry no constraint.
    for (doc, key) in [
        ("# Sender address for messages that set none.", "from"),
        ("# URL path the feed is served at.", "path"),
    ] {
        let bare = format!("{doc}\n# string\n{key} = ");
        out.check(C, reference.contains(&bare),
            format!("`{key}` is listed as a plain string: its custom/prefix garde rule is not in the schema"));
    }

    let three = Registry::new().add::<Mailer>().add::<Blog>().add::<Newsletter>();
    out.check(C, three.reference().contains("[newsletter]"), "registering newsletter adds its section to the reference");

    // The reference is a loadable config: loading it as the app file finds no
    // unknown keys; the only error is the required dsn, whose default is empty.
    match two.load(&Sources::inline("reference.toml", &reference)) {
        Ok(_) => out.check(C, false, "the reference loaded without errors, but dsn is required"),
        Err(report) => {
            let paths: Vec<&str> = report.errors.iter().map(|e| e.path.as_str()).collect();
            out.equal(C, "errors when loading the reference as config", &paths, &vec!["mailer.dsn"],
                "the reference round-trips: every key it lists is accepted");
        }
    }
}
