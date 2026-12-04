//! What a hook can do about failure on the UNCHANGED di of research/attach. A hook returns
//! nothing and an emit returns nothing, but every hook gets the event's arguments as `&mut`:
//! failure is part of the event, declared by the crate that owns the event.

use di::{Builder, Event, EventMut, Scope};

struct Document {
    text: String,
    saved: bool,
}

#[derive(Debug, PartialEq)]
enum SaveError {
    ReadOnly,
    TooLong(usize),
}

/// The base crate's event: saving may be refused. The arguments carry the verdict.
enum Saving {}
impl EventMut for Saving {
    type Parent = Document;
    type Args<'a> = SavingArgs;
}
struct SavingArgs {
    refused: Option<SaveError>,
    asked: Vec<&'static str>,
}

/// What the base crate writes: emit, then read the verdict. The behaviour is fallible although
/// nothing in di is.
fn save(document: &mut Scope<Document>, cx: di::Cx<'_>) -> Result<Vec<&'static str>, SaveError> {
    let mut saving = SavingArgs { refused: None, asked: Vec::new() };
    document.emit_mut::<Saving>(cx, &mut saving);
    match saving.refused {
        Some(error) => Err(error),
        None => {
            document.saved = true;
            Ok(saving.asked)
        }
    }
}

struct Limit(usize);
struct Lock {
    read_only: bool,
}

fn registry() -> di::Registry {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Document| Limit(8)).on_mut::<Saving>(|_, document, limit, saving| {
        saving.asked.push("limit");
        if document.text.len() > limit.0 {
            saving.refused = Some(SaveError::TooLong(document.text.len()));
        }
    });
    builder.attach(|_, _: &mut Document| Lock { read_only: false }).on_mut::<Saving>(|_, _, lock, saving| {
        // Stopping at the first failure is each hook's own choice: di runs every hook.
        if saving.refused.is_some() {
            return;
        }
        saving.asked.push("lock");
        if lock.read_only {
            saving.refused = Some(SaveError::ReadOnly);
        }
    });
    builder.on_mut::<Saving>(|_, _, saving| saving.asked.push("always runs"));
    builder.build()
}

#[test]
fn e1_a_hook_fails_through_the_arguments_of_its_event() {
    let registry = registry();
    let cx = registry.cx();
    let mut document = cx.create(Document { text: "short".to_string(), saved: false });
    assert_eq!(save(&mut document, cx), Ok(vec!["limit", "lock", "always runs"]));
    assert!(document.saved);

    document.child_mut::<Lock>().unwrap().read_only = true;
    assert_eq!(save(&mut document, cx), Err(SaveError::ReadOnly));

    // The first hook fails; the second sees it and stays out; the third did not look.
    let mut long = cx.create(Document { text: "much too long".to_string(), saved: false });
    let mut saving = SavingArgs { refused: None, asked: Vec::new() };
    long.emit_mut::<Saving>(cx, &mut saving);
    assert_eq!(saving.refused, Some(SaveError::TooLong(13)));
    assert_eq!(saving.asked, ["limit", "always runs"], "di has no short circuit: every hook is called");
}

/// E2. The arguments can borrow, so the verdict can be a `Result` owned by the emitter and the
/// hooks can lend each other what they produced.
#[test]
fn e2_arguments_collect_results_and_borrow_from_the_emitter() {
    enum Spell {}
    impl Event for Spell {
        type Parent = Document;
        type Args<'a> = (&'a [&'a str], &'a mut Result<usize, String>);
    }

    let mut builder = Builder::new();
    builder.on::<Spell>(|_, document, (allowed, verdict)| {
        let unknown = document.text.split_whitespace().filter(|word| !allowed.contains(word)).count();
        if let Ok(count) = verdict {
            *count += unknown;
        }
    });
    builder.on::<Spell>(|_, document, (_, verdict)| {
        if document.text.is_empty() {
            **verdict = Err("nothing to check".to_string());
        }
    });
    let registry = builder.build();
    let cx = registry.cx();
    let allowed = ["a", "word"];
    let document = cx.create(Document { text: "a strange word".to_string(), saved: false });
    let mut verdict = Ok(0);
    document.emit::<Spell>(cx, &mut (&allowed, &mut verdict));
    assert_eq!(verdict, Ok(1));
    let empty = cx.create(Document { text: String::new(), saved: false });
    let mut verdict = Ok(0);
    empty.emit::<Spell>(cx, &mut (&allowed, &mut verdict));
    assert_eq!(verdict, Err("nothing to check".to_string()));
}
