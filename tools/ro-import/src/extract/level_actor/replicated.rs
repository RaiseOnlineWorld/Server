//! The `level_actor` part of group 14j (Dorion seed, K35, K106): the placed actors the server opens an
//! actor channel for when a player joins the level (`map_replicated_actor.md`). The classes are the
//! ones the official server opened in the reference capture: placed NPCs (`NPC_C`), the chat area of
//! the level (`ChatArea*_C`, when it replicates) and the level's `WorldSettings`. The way out of the
//! jail island (`BP_JailEscape_C`, K245 (2)) replicates by its class default; no capture shows it.

use super::{Actor, Export, Level, Part};
use crate::error::ImportError;
use crate::extract::ExtractContext;
use crate::value::Scalar;

/// Placed NPCs: `NPC_C` → `BP_NPC_Base_C` → `AICharacter_C`.
const NPC_CLASS: &str = "NPC_C";
/// The level's world settings (a native class; the export writes its class name).
const WORLD_SETTINGS_CLASS: &str = "WorldSettings";
/// The way out of the jail island (its parent is the engine's `Actor`; it has no NPC id).
const JAIL_ESCAPE_CLASS: &str = "BP_JailEscape_C";
/// The chat area Blueprints (`ChatAreaMaradon_C`, … subclasses of `ChatArea_Base_C`).
const CHAT_AREA_PREFIX: &str = "ChatArea";
const BLUEPRINT_SUFFIX: &str = "_C";

/// Every property this part does not read: the class's open properties are Task 35's (catalog and
/// class defaults), the NPC's values are `content.npc_stat`'s (K62).
const NOT_MAPPED: &str = "actor setting that no column of content.map_replicated_actor maps: the class's open properties come from the catalog and the class defaults (Task 35), NPC values from content.npc_stat (K62)";
const NOT_REPLICATED: &str =
    "chat area whose bReplicates is false: the server opens no channel for it";

fn is_chat_area(class: &str) -> bool {
    class.starts_with(CHAT_AREA_PREFIX) && class.ends_with(BLUEPRINT_SUFFIX)
}

pub(super) const REPLICATED_ACTOR: Part = Part {
    name: "replicated_actor",
    owns: |class| {
        matches!(class, NPC_CLASS | WORLD_SETTINGS_CLASS | JAIL_ESCAPE_CLASS) || is_chat_area(class)
    },
    run: replicated_actors,
};

fn replicated_actors(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&REPLICATED_ACTOR) {
        let mut actor = Actor::new(level, export);
        if is_chat_area(&export.class) {
            let replicates = actor.required(export, "bReplicates")?;
            match replicates.scalar()? {
                Scalar::Bool(true) => {}
                Scalar::Bool(false) => {
                    actor.finish_all(NOT_REPLICATED);
                    continue;
                }
                _ => {
                    return Err(
                        replicates.error(format!("{}: bReplicates is not a boolean", actor.at()))
                    );
                }
            }
        }
        let npc_id = if export.class == NPC_CLASS {
            // the NPC id of a placed NPC (AICharacter_C.SSid); absent stops the import (K106: ask)
            actor.scalar("SSid")?
        } else {
            Scalar::Null
        };
        let mut fields = vec![
            ("LevelPath", Scalar::Text(level.path.clone())),
            ("ActorName", Scalar::Text(export.name.clone())),
            ("ActorClass", Scalar::Text(export.class.clone())),
            ("SSid", npc_id),
        ];
        fields.extend(root_transform(&mut actor)?);
        actor.finish_all(NOT_MAPPED);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

/// Location and rotation of the actor's RootComponent in the level; all NULL for `WorldSettings`,
/// which has no root component (an actor of another class without one is an error). An unattached
/// root keeps its location as exported; an attached root is composed with its attach parents
/// (`map_replicated_actor.md` section 2c). Every rotation axis is normalised to (-180, 180].
pub(super) fn root_transform(
    actor: &mut Actor<'_, '_>,
) -> Result<Vec<(&'static str, Scalar)>, ImportError> {
    let names = [
        "Location.X",
        "Location.Y",
        "Location.Z",
        "Rotation.Pitch",
        "Rotation.Yaw",
        "Rotation.Roll",
    ];
    let export = actor.export;
    if export.class == WORLD_SETTINGS_CLASS {
        if let Some(root) = actor.property(export, "RootComponent")?
            && root.scalar().ok() != Some(Scalar::Null)
        {
            return Err(root.error(format!(
                "{}: WorldSettings has a RootComponent; content.map_replicated_actor expects none",
                actor.at()
            )));
        }
        return Ok(names.into_iter().map(|n| (n, Scalar::Null)).collect());
    }
    let root = actor.component(export, "RootComponent")?;
    let location = actor.members(root, "RelativeLocation", &["X", "Y", "Z"])?;
    let rotation = actor.members(root, "RelativeRotation", &["Pitch", "Yaw", "Roll"])?;
    let values = match attach_parent(actor, root)? {
        None => {
            let rotation = numbers(&rotation, actor)?
                .into_iter()
                .map(|angle| number(normalized_degrees(angle)));
            location.into_iter().chain(rotation).collect()
        }
        Some(parent) => {
            let relative = Transform::relative(&location, &rotation, &[1.0, 1.0, 1.0], actor)?;
            let world = world_of(actor, parent, 0)?.compose(&relative, actor)?;
            world.scalars()
        }
    };
    Ok(names.into_iter().zip(values).collect())
}

/// The longest attach chain followed (a cycle or a deeper chain is an error).
const MAX_ATTACH_DEPTH: usize = 16;
/// The attachment properties that change how a relative transform applies: a socket transform, or
/// relative values that are world values. Only a socketless, relative attachment is composed.
const ABSOLUTE_FLAGS: [&str; 3] = ["bAbsoluteLocation", "bAbsoluteRotation", "bAbsoluteScale"];
const ATTACH_SOCKET: &str = "AttachSocketName";
/// The name UE writes for "no socket".
const NO_SOCKET: &str = "None";

/// The component an `AttachParent` reference of `component` points to, if it has one. An attached
/// component must be attached plainly: no socket, no absolute location, rotation or scale.
fn attach_parent<'l, 'a>(
    actor: &mut Actor<'l, 'a>,
    component: &'l Export<'a>,
) -> Result<Option<&'l Export<'a>>, ImportError> {
    let Some(reference) = actor.property(component, "AttachParent")? else {
        return Ok(None);
    };
    if matches!(reference.scalar(), Ok(Scalar::Null)) {
        return Ok(None);
    }
    if let Some(socket) = actor.property(component, ATTACH_SOCKET)? {
        match socket.scalar() {
            Ok(Scalar::Null) => {}
            Ok(Scalar::Text(name)) if name == NO_SOCKET => {}
            _ => {
                return Err(fail(
                    actor,
                    "an attached component names an AttachSocketName; only a socketless attachment is composed (map_replicated_actor.md 2c)",
                ));
            }
        }
    }
    for flag in ABSOLUTE_FLAGS {
        if let Some(value) = actor.property(component, flag)?
            && value.scalar().ok() != Some(Scalar::Bool(false))
        {
            return Err(fail(
                actor,
                "an attached component sets bAbsoluteLocation, bAbsoluteRotation or bAbsoluteScale; only a relative attachment is composed (map_replicated_actor.md 2c)",
            ));
        }
    }
    Ok(Some(actor.level.resolve(reference)?))
}

/// The world transform of a component: its relative transform composed with its attach parents.
fn world_of<'l, 'a>(
    actor: &mut Actor<'l, 'a>,
    component: &'l Export<'a>,
    depth: usize,
) -> Result<Transform, ImportError> {
    if depth > MAX_ATTACH_DEPTH {
        return Err(component.properties.error(format!(
            "{}: the attach chain is longer than {MAX_ATTACH_DEPTH} (a cycle?)",
            actor.at()
        )));
    }
    let location = actor.members(component, "RelativeLocation", &["X", "Y", "Z"])?;
    let rotation = actor.members(component, "RelativeRotation", &["Pitch", "Yaw", "Roll"])?;
    let scale = actor.members(component, "RelativeScale3D", &["X", "Y", "Z"])?;
    let scale = numbers(&scale, actor)?;
    let relative = Transform::relative(&location, &rotation, &scale, actor)?;
    match attach_parent(actor, component)? {
        None => Ok(relative),
        Some(parent) => world_of(actor, parent, depth + 1)?.compose(&relative, actor),
    }
}

/// A computed number as a scalar.
fn number(value: f64) -> Scalar {
    Scalar::Number(value.to_string().into())
}

/// A transform whose rotation is about yaw alone (the only rotation the composition supports).
struct Transform {
    location: [f64; 3],
    yaw_deg: f64,
    scale: [f64; 3],
}

impl Transform {
    fn relative(
        location: &[Scalar],
        rotation: &[Scalar],
        scale: &[f64],
        actor: &Actor<'_, '_>,
    ) -> Result<Self, ImportError> {
        let location = numbers(location, actor)?;
        let rotation = numbers(rotation, actor)?;
        let (Some(&pitch), Some(&yaw), Some(&roll)) =
            (rotation.first(), rotation.get(1), rotation.get(2))
        else {
            return Err(fail(actor, "a rotation without three members"));
        };
        if pitch != 0.0 || roll != 0.0 {
            return Err(fail(
                actor,
                "an attached root or attach parent rotates about pitch or roll; only yaw is composed (map_replicated_actor.md 2c)",
            ));
        }
        Ok(Self {
            location: triple(&location, actor)?,
            yaw_deg: normalized_degrees(yaw),
            scale: triple(scale, actor)?,
        })
    }

    /// `self` (the parent's world transform) applied to `child` (relative to it): UE's
    /// `FTransform::TransformPosition` for the location (scale, then rotation, then translation)
    /// and the yaw sum, normalised to (-180, 180] as UE's quaternion-to-rotator conversion gives it.
    fn compose(&self, child: &Self, actor: &Actor<'_, '_>) -> Result<Self, ImportError> {
        if self.scale[0] != self.scale[1] {
            return Err(fail(
                actor,
                "an attach parent with a different X and Y scale; only an even X/Y scale is composed",
            ));
        }
        let (sin, cos) = self.yaw_deg.to_radians().sin_cos();
        let x = self.scale[0] * child.location[0];
        let y = self.scale[1] * child.location[1];
        let z = self.scale[2] * child.location[2];
        Ok(Self {
            location: [
                self.location[0] + x * cos - y * sin,
                self.location[1] + x * sin + y * cos,
                self.location[2] + z,
            ],
            yaw_deg: normalized_degrees(self.yaw_deg + child.yaw_deg),
            scale: [
                self.scale[0] * child.scale[0],
                self.scale[1] * child.scale[1],
                self.scale[2] * child.scale[2],
            ],
        })
    }

    /// Location, then rotation (pitch 0, yaw, roll 0), as scalars.
    fn scalars(&self) -> Vec<Scalar> {
        vec![
            number(self.location[0]),
            number(self.location[1]),
            number(self.location[2]),
            number(0.0),
            number(self.yaw_deg),
            number(0.0),
        ]
    }
}

/// An angle in (-180, 180] (UE `FRotator::NormalizeAxis`).
fn normalized_degrees(angle: f64) -> f64 {
    let wrapped = angle.rem_euclid(360.0);
    if wrapped > 180.0 {
        wrapped - 360.0
    } else {
        wrapped
    }
}

fn numbers(values: &[Scalar], actor: &Actor<'_, '_>) -> Result<Vec<f64>, ImportError> {
    values
        .iter()
        .map(|v| match v {
            Scalar::Number(n) => n
                .parse::<f64>()
                .map_err(|_| fail(actor, "a transform member is not a number")),
            _ => Err(fail(actor, "a transform member is not a number")),
        })
        .collect()
}

fn triple(values: &[f64], actor: &Actor<'_, '_>) -> Result<[f64; 3], ImportError> {
    match values {
        [x, y, z] => Ok([*x, *y, *z]),
        _ => Err(fail(actor, "a vector without three members")),
    }
}

fn fail(actor: &Actor<'_, '_>, message: &str) -> ImportError {
    actor
        .export
        .properties
        .error(format!("{}: {message}", actor.at()))
}
