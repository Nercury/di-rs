"""Applies the suggested change to a scratch copy of research/attach/di/src/lib.rs.

The duplicate report of `Builder::attach` tells its two cases apart by comparing the two call
sites. With `#[track_caller]` on registration functions, which the crate docs recommend, the
call site is the place that ran the registration function, and the comparison answers the wrong
question in two cases:

- one registration function that ran twice from two lines is told to attach a type of its own;
- two `attach` calls of one child type inside one registration function are told that one call
  ran twice.

What tells the cases apart is the constructor: every closure and every function has a type of
its own, so two registrations with the same constructor type are one registration that ran
twice, whatever their places. The patch keeps the `TypeId` of the constructor next to the place
(one more word pair per attached child, in the builder only) and words four cases.

usage: python patch.py <path to the copy of lib.rs>
"""

import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text(encoding="utf-8")


def replace(old: str, new: str) -> None:
    global text
    assert text.count(old) == 1, f"expected exactly one occurrence of: {old[:60]!r} (found {text.count(old)})"
    text = text.replace(old, new)


replace(
    "    attached: HashMap<(TypeId, TypeId), &'static Location<'static>>,",
    "    attached: HashMap<(TypeId, TypeId), (&'static Location<'static>, TypeId)>,",
)
replace(
    "let child = if is_unit::<C>() { None } else { Some((TypeId::of::<C>(), type_name::<C>())) };",
    "let child = if is_unit::<C>() { None } else { Some((TypeId::of::<C>(), type_name::<C>(), TypeId::of::<F>())) };",
)
replace(
    "fn push_mod<P: 'static>(&mut self, child: Option<(TypeId, &'static str)>, run: Mod<P>) -> Option<u32> {",
    "fn push_mod<P: 'static>(&mut self, child: Option<(TypeId, &'static str, TypeId)>, run: Mod<P>) -> Option<u32> {",
)
replace(
    """        if let Some((id, name)) = child {
            let here = Location::caller();
            // The first registration stays the one on record, also for a caller that catches
            // the panic and goes on.
            match self.attached.entry((TypeId::of::<P>(), id)) {
                Entry::Occupied(first) => already_attached(name, type_name::<P>(), first.get(), here),
                Entry::Vacant(free) => free.insert(here),
            };
        }""",
    """        if let Some((id, name, constructor)) = child {
            let here = Location::caller();
            // The first registration stays the one on record, also for a caller that catches
            // the panic and goes on.
            match self.attached.entry((TypeId::of::<P>(), id)) {
                Entry::Occupied(first) => {
                    let (place, registered) = *first.get();
                    already_attached(name, type_name::<P>(), place, here, registered == constructor)
                }
                Entry::Vacant(free) => free.insert((here, constructor)),
            };
        }""",
)
replace(
    """fn already_attached(child: &str, parent: &str, first: &Location<'_>, again: &Location<'_>) -> ! {
    if first == again {
        panic!(
            "di: `{child}` is already attached to `{parent}` by this same call, at {first}: the call ran twice, \\
             in a loop or because the registration function around it was run twice (`#[track_caller]` on that \\
             function makes this message name the two places that ran it)"
        )
    }
    panic!(
        "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \\
         a parent type has one child of a type, so every mod attaches a type of its own"
    )
}""",
    """fn already_attached(child: &str, parent: &str, first: &Location<'_>, again: &Location<'_>, same: bool) -> ! {
    // `same`: both registrations have the same constructor, so one registration ran twice.
    match (same, first == again) {
        (true, true) => panic!(
            "di: `{child}` is already attached to `{parent}` by this same call, at {first}: the call ran twice, \\
             in a loop or because the registration function around it was run twice (`#[track_caller]` on that \\
             function makes this message name the two places that ran it)"
        ),
        (true, false) => panic!(
            "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \\
             both by the same registration, which ran twice: run it once"
        ),
        (false, true) => panic!(
            "di: `{child}` is already attached to `{parent}` by another `attach` that reports the same place, \\
             {first}: two constructors in one `#[track_caller]` registration function return this type; \\
             a parent type has one child of a type, so every mod attaches a type of its own"
        ),
        (false, false) => panic!(
            "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \\
             a parent type has one child of a type, so every mod attaches a type of its own"
        ),
    }
}""",
)
path.write_text(text, encoding="utf-8")
print(f"patched {path.name}: 5 replacements")
