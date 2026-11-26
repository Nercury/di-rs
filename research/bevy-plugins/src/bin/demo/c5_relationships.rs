//! Check 5: relationships. `ChildOf` / `Children` and custom relationships declared with
//! `linked_spawn` tie an entity's lifetime to another entity, the analog of "a child lives
//! exactly as long as its parent". Without `linked_spawn` only the link is removed.

use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use bevy_plugins::support::{check, header, print_trace, result, take_trace, trace};

/// A named entity that records its `on_despawn` hook and the drop of its value.
#[derive(Component)]
#[component(on_despawn = node_despawned)]
struct Node(&'static str);

fn node_despawned(world: DeferredWorld, context: HookContext) {
    let name = world
        .entity(context.entity)
        .get::<Node>()
        .map_or("?", |node| node.0);
    trace(format!("on_despawn {name}"));
}

impl Drop for Node {
    fn drop(&mut self) {
        trace(format!("drop {}", self.0));
    }
}

/// An owning relationship: despawning the target despawns every attached entity.
#[derive(Component)]
#[relationship(relationship_target = Attachments)]
struct AttachedTo(Entity);

#[derive(Component)]
#[relationship_target(relationship = AttachedTo, linked_spawn)]
struct Attachments(Vec<Entity>);

/// A non-owning relationship: despawning the target only removes the link.
#[derive(Component)]
#[relationship(relationship_target = UsedBy)]
struct Uses(Entity);

#[derive(Component)]
#[relationship_target(relationship = Uses)]
struct UsedBy(Vec<Entity>);

/// Drops a finished world and clears the drop events it produced, so they do not show up
/// in the next sub-check's trace.
fn discard(world: World) {
    drop(world);
    take_trace();
}

fn alive_nodes(world: &mut World) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = world.query::<&Node>().iter(world).map(|n| n.0).collect();
    names.sort();
    names
}

fn hierarchy_despawn() {
    let mut world = World::new();
    let root = world
        .spawn((
            Node("root"),
            children![
                (
                    Node("child-1"),
                    children![Node("grandchild-1a"), Node("grandchild-1b")]
                ),
                Node("child-2"),
            ],
        ))
        .id();
    let before = alive_nodes(&mut world).len();
    trace("-- despawn(root)");
    world.entity_mut(root).despawn();
    let events = take_trace();
    print_trace("despawn(root) of root -> [child-1 -> [grandchild-1a, grandchild-1b], child-2]", &events);
    let after = alive_nodes(&mut world);
    let despawned: Vec<&str> = events
        .iter()
        .filter_map(|e| e.strip_prefix("on_despawn "))
        .collect();
    let pos = |needle: &str| events.iter().position(|e| e == needle);
    check(
        "5.1 hierarchy despawn",
        before == 5
            && after.is_empty()
            && despawned == ["root", "child-1", "grandchild-1a", "grandchild-1b", "child-2"]
            && pos("drop root") < pos("on_despawn child-1"),
        "despawning the parent despawns the whole subtree within the same call, in pre-order \
         depth-first order; each entity is fully despawned (hooks, then drop) before its \
         children, because Children's on_despawn hook queues their despawns as commands",
    );
    discard(world);
}

fn detach_before_despawn() {
    let mut world = World::new();
    let root = world.spawn(Node("root")).id();
    let detached = world.spawn((Node("detached-child"), ChildOf(root))).id();
    world.spawn((Node("attached-child"), ChildOf(root)));
    world.entity_mut(detached).remove::<ChildOf>();
    let children_after_detach = world.entity(root).get::<Children>().map_or(0, |c| c.len());
    world.entity_mut(root).despawn();
    take_trace();
    let alive = alive_nodes(&mut world);
    check(
        "5.2 detach",
        children_after_detach == 1 && alive == ["detached-child"],
        "removing ChildOf takes the child out of the parent's Children at once; the parent's \
         despawn then leaves it alive",
    );
    discard(world);
}

fn last_child_despawned() {
    let mut world = World::new();
    let root = world.spawn(Node("root")).id();
    let child = world.spawn((Node("only-child"), ChildOf(root))).id();
    world.entity_mut(child).despawn();
    take_trace();
    let root_alive = world.get_entity(root).is_ok();
    let has_children = world.entity(root).contains::<Children>();
    check(
        "5.3 child despawned alone",
        root_alive && !has_children,
        "the parent survives and its Children component is removed when it becomes empty",
    );
    discard(world);
}

fn custom_owning_relationship() {
    let mut world = World::new();
    let owner = world.spawn(Node("owner")).id();
    world
        .entity_mut(owner)
        .with_related::<AttachedTo>(Node("attachment-1"))
        .with_related::<AttachedTo>(Node("attachment-2"));
    let attached = world.entity(owner).get::<Attachments>().map_or(0, |a| a.0.len());
    trace("-- despawn(owner)");
    world.entity_mut(owner).despawn();
    let events = take_trace();
    print_trace("custom AttachedTo/Attachments with linked_spawn: despawn(owner)", &events);
    let alive = alive_nodes(&mut world);
    check(
        "5.4 custom relationship, linked_spawn",
        attached == 2 && alive.is_empty(),
        "#[relationship_target(relationship = AttachedTo, linked_spawn)] gives a user-defined \
         relationship the same owning despawn as ChildOf",
    );
    discard(world);
}

fn custom_non_owning_relationship() {
    let mut world = World::new();
    let library = world.spawn(Node("library")).id();
    let user = world.spawn((Node("user"), Uses(library))).id();
    let linked = world.entity(library).contains::<UsedBy>();
    world.entity_mut(library).despawn();
    take_trace();
    let user_alive = world.get_entity(user).is_ok();
    let still_uses = world.entity(user).contains::<Uses>();
    check(
        "5.5 custom relationship, no linked_spawn",
        linked && user_alive && !still_uses,
        "despawning the target leaves the source alive and removes its Uses component, so no \
         dangling link remains",
    );
    discard(world);
}

pub fn run() {
    header("Check 5: relationships and hierarchy");
    hierarchy_despawn();
    detach_before_despawn();
    last_child_despawned();
    custom_owning_relationship();
    custom_non_owning_relationship();
    result(
        "5 summary",
        "linked_spawn relationships give di-style lifetimes across entities (child despawned \
         with its parent, recursively, user-definable); the links are plain components, so \
         detaching is a remove and the relationship is checked at run time, not by the type \
         system",
    );
}
