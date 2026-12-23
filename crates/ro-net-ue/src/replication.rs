//! The actor channel body the server writes: `SerializeNewActor` with its spawn info, the content
//! blocks of the actor and its sub-objects, the replication conditions and the per-connection
//! shadow state (spec §9.4).
//!
//! Grammar (UE 5.8.2, prototype `docs/pc-rpc-sequence.md` "Grammar", verified on the captured opens
//! and RPC bunches of `tests/golden/2026-12-04/udp-bunches.jsonl` by `tests/replication_golden.rs`):
//!
//! ```text
//! open bunch    = SerializeNewActor [OnSerializeNewActor] content-block*
//! content block = bHasRepLayout bIsActor [sub-object header] IntPacked NumPayloadBits payload
//! payload       = RepLayout tape (bHasRepLayout) | field*    (RPCs: see `rpc`)
//! ```
//!
//! References in these headers (the new actor, archetype, level, sub-objects, classes) are object
//! references like any property: they go through the bunch's `RepContext`, which decides the
//! exports of the bunch (`export`).

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::bits::{BitCodec, read_err};
use ro_protocol::rep::{FieldMask, RepContext, Replicated};
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::{ObjectRef, Rotator, VectorNetQuantize10, read_packed32, read_packed64};
use ro_protocol::{DecodeError, EncodeError};

use crate::netguid::NetGuid;
use crate::packet_id::{PacketId, PacketIdRange};

/// Runs a writer and, when it fails, takes back the references it recorded in `ctx`, so a failed
/// write leaves no export behind.
pub(crate) fn or_rollback<T>(
    ctx: &mut dyn RepContext,
    write: impl FnOnce(&mut dyn RepContext) -> Result<T, EncodeError>,
) -> Result<T, EncodeError> {
    let mark = ctx.mark();
    let result = write(ctx);
    if result.is_err() {
        ctx.rollback(mark);
    }
    result
}

/// Passes a header reference to the context, then writes it (`UPackageMapClient::SerializeObject`
/// outside an export bunch: the packed NetGUID only).
fn write_ref(
    guid: NetGuid,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
    field: &'static str,
) -> Result<(), EncodeError> {
    let object = ObjectRef::new(guid.0);
    ctx.object_written(&object, field)?;
    w.write_int_packed64(guid.0);
    Ok(())
}

/// Reads a header reference. The client may send the default GUID with a path (an object it has
/// no NetGUID for); the reference is returned whole and passed to the context.
fn read_ref(
    r: &mut BitReader<'_>,
    ctx: &mut dyn RepContext,
    field: &'static str,
) -> Result<ObjectRef, DecodeError> {
    let object = ObjectRef::read(r, field)?;
    ctx.object_read(&object, field)?;
    Ok(object)
}

// ---------------------------------------------------------------------------------------------
// SerializeNewActor
// ---------------------------------------------------------------------------------------------

/// A spawn vector: `FVector_NetQuantize10` or the full doubles (`bShouldQuantize`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpawnVector {
    /// `bShouldQuantize` 1: `FVector_NetQuantize10::NetSerialize`.
    Quantized(VectorNetQuantize10),
    /// `bShouldQuantize` 0: `Ar << FVector`, three doubles.
    Full([f64; 3]),
}

/// A spawn rotation: `FRotator::NetSerialize` (`SerializeCompressedShort`) when
/// `net.QuantizeActorRotationOnSpawn`, else `Ar << FRotator`, three doubles. The choice is the
/// sender's cvar and not on the wire; the reader is told which.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpawnRotation {
    /// Compressed to shorts.
    Quantized(Rotator),
    /// Pitch, yaw, roll as doubles.
    Full([f64; 3]),
}

/// The spawn information of a dynamic actor (`SerializeNewActor`, UE 5.8.2
/// `Engine/Private/PackageMapClient.cpp:563-735`). A component that is `None` is not serialized
/// and the client uses its default (location, rotation and velocity zero, scale one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnInfo {
    /// The archetype (`Default__<Class>` or the child actor template).
    pub archetype: NetGuid,
    /// The actor's level (`net.SerializeNewActorOverrideLevel` is 1, `NetDriver.cpp:360`).
    pub level: NetGuid,
    /// `bSerializeLocation`.
    pub location: Option<SpawnVector>,
    /// `bSerializeRotation`.
    pub rotation: Option<SpawnRotation>,
    /// `bSerializeScale`.
    pub scale: Option<SpawnVector>,
    /// `bSerializeVelocity`.
    pub velocity: Option<SpawnVector>,
}

/// `GbQuantizeActorLocationOnSpawn` default (`PackageMapClient.cpp:210`).
const QUANTIZE_LOCATION: bool = true;
/// `GbQuantizeActorRotationOnSpawn` default (`PackageMapClient.cpp:224`).
const QUANTIZE_ROTATION: bool = true;
/// `GbQuantizeActorScaleOnSpawn` default (`PackageMapClient.cpp:203`).
const QUANTIZE_SCALE: bool = false;
/// `GbQuantizeActorVelocityOnSpawn` default (`PackageMapClient.cpp:217`).
const QUANTIZE_VELOCITY: bool = true;
/// `Epsilon_Quantized` of `SerializeNewActor` (`PackageMapClient.cpp:672`).
const EPSILON_QUANTIZED: f32 = 0.01;
/// `UE_KINDA_SMALL_NUMBER`, the tolerance of an unquantized comparison.
const KINDA_SMALL_NUMBER: f32 = 1.0e-4;
/// Rotation tolerance of `Rotation.IsNearlyZero(0.001f)`.
const ROTATION_TOLERANCE: f32 = 0.001;
// The engine's tolerances are `float` constants compared with double components, so they widen
// from `f32` (0.01f is 0.009999999776…), as here.

fn nearly(value: [f64; 3], default: [f64; 3], tolerance: f64) -> bool {
    value
        .iter()
        .zip(default)
        .all(|(v, d)| (v - d).abs() <= tolerance)
}

fn spawn_vector(value: [f64; 3], quantize: bool) -> SpawnVector {
    if quantize {
        SpawnVector::Quantized(VectorNetQuantize10::from_vector(value))
    } else {
        SpawnVector::Full(value)
    }
}

/// `FRotator::NormalizeAxis`: the angle in (-180, 180].
fn normalize_axis(angle: f64) -> f64 {
    let a = angle.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

impl SpawnInfo {
    /// The spawn information the engine writes for an actor at this transform, with the engine's
    /// default cvars: a component is serialized only when it differs from its default
    /// (`PackageMapClient.cpp:665-686`); location, rotation and velocity quantized, scale not.
    /// Rotation is (pitch, yaw, roll) in degrees.
    pub fn from_transform(
        archetype: NetGuid,
        level: NetGuid,
        location: [f64; 3],
        rotation: [f64; 3],
        scale: [f64; 3],
        velocity: [f64; 3],
    ) -> Self {
        let tolerance = |quantize: bool| {
            if quantize {
                f64::from(EPSILON_QUANTIZED)
            } else {
                f64::from(KINDA_SMALL_NUMBER)
            }
        };
        let location = (!nearly(location, [0.0; 3], tolerance(QUANTIZE_LOCATION)))
            .then(|| spawn_vector(location, QUANTIZE_LOCATION));
        let velocity = (!nearly(velocity, [0.0; 3], tolerance(QUANTIZE_VELOCITY)))
            .then(|| spawn_vector(velocity, QUANTIZE_VELOCITY));
        let scale = (!nearly(scale, [1.0; 3], tolerance(QUANTIZE_SCALE)))
            .then(|| spawn_vector(scale, QUANTIZE_SCALE));
        let rotation_is_zero = rotation
            .iter()
            .all(|a| normalize_axis(*a).abs() <= f64::from(ROTATION_TOLERANCE));
        let rotation = (!rotation_is_zero).then(|| {
            if QUANTIZE_ROTATION {
                let [pitch, yaw, roll] = rotation;
                SpawnRotation::Quantized(Rotator::from_degrees(pitch, yaw, roll))
            } else {
                SpawnRotation::Full(rotation)
            }
        });
        Self {
            archetype,
            level,
            location,
            rotation,
            scale,
            velocity,
        }
    }
}

/// The new-actor part of an actor channel's open bunch (`SerializeNewActor`): the actor and, for a
/// dynamic actor, its spawn information. A static actor (a level actor) has none: the client finds
/// it by its exported path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewActor {
    /// The actor.
    pub actor: NetGuid,
    /// The spawn information, exactly when the actor is dynamic.
    pub spawn: Option<SpawnInfo>,
}

fn write_spawn_vector(w: &mut BitWriter, value: Option<&SpawnVector>) -> Result<(), EncodeError> {
    w.write_bit(value.is_some());
    match value {
        Some(SpawnVector::Quantized(v)) => {
            w.write_bit(true);
            v.write(w, "spawn vector")?;
        }
        Some(SpawnVector::Full([x, y, z])) => {
            w.write_bit(false);
            w.write_fvector_f64(*x, *y, *z);
        }
        None => {}
    }
    Ok(())
}

/// Writes `SerializeNewActor` (`PackageMapClient.cpp:491-735`): the actor reference and, for a
/// dynamic actor, the archetype and level references and the spawn information. The `NET_CHECKSUM`
/// is empty in a shipping build. An actor whose kind does not match the presence of the spawn
/// information is [`EncodeError::Inconsistent`].
pub fn write_new_actor(
    actor: &NewActor,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<(), EncodeError> {
    const FIELD: &str = "SerializeNewActor";
    if !actor.actor.is_valid() || actor.actor.is_dynamic() != actor.spawn.is_some() {
        return Err(EncodeError::Inconsistent { field: FIELD });
    }
    let out = or_rollback(ctx, |ctx| new_actor_bits(actor, ctx))?;
    w.append(&out);
    Ok(())
}

fn new_actor_bits(actor: &NewActor, ctx: &mut dyn RepContext) -> Result<BitWriter, EncodeError> {
    const FIELD: &str = "SerializeNewActor";
    let mut out = BitWriter::new();
    write_ref(actor.actor, ctx, &mut out, FIELD)?;
    if let Some(spawn) = &actor.spawn {
        write_ref(
            spawn.archetype,
            ctx,
            &mut out,
            "SerializeNewActor.Archetype",
        )?;
        write_ref(spawn.level, ctx, &mut out, "SerializeNewActor.Level")?;
        write_spawn_vector(&mut out, spawn.location.as_ref())?;
        out.write_bit(spawn.rotation.is_some());
        match &spawn.rotation {
            Some(SpawnRotation::Quantized(r)) => r.write(&mut out, "SerializeNewActor.Rotation")?,
            Some(SpawnRotation::Full([p, y, r])) => out.write_frotator_f64(*p, *y, *r),
            None => {}
        }
        write_spawn_vector(&mut out, spawn.scale.as_ref())?;
        write_spawn_vector(&mut out, spawn.velocity.as_ref())?;
    }
    Ok(out)
}

fn read_spawn_vector(r: &mut BitReader<'_>) -> Result<Option<SpawnVector>, DecodeError> {
    const FIELD: &str = "SerializeNewActor spawn vector";
    if !r.read_bit().map_err(read_err(FIELD))? {
        return Ok(None);
    }
    if r.read_bit().map_err(read_err(FIELD))? {
        Ok(Some(SpawnVector::Quantized(VectorNetQuantize10::read(
            r, FIELD,
        )?)))
    } else {
        Ok(Some(SpawnVector::Full(
            r.read_fvector_f64().map_err(read_err(FIELD))?,
        )))
    }
}

/// Reads `SerializeNewActor`. `quantized_rotation` is the sender's
/// `net.QuantizeActorRotationOnSpawn` (not on the wire; the engine default is quantized).
pub fn read_new_actor(
    r: &mut BitReader<'_>,
    quantized_rotation: bool,
    ctx: &mut dyn RepContext,
) -> Result<NewActor, DecodeError> {
    const FIELD: &str = "SerializeNewActor";
    let actor = read_ref(r, ctx, FIELD)?;
    if actor.export.is_some() || actor.net_guid == 0 {
        return Err(DecodeError::Unsupported {
            field: FIELD,
            what: "a new actor without a NetGUID",
        });
    }
    let guid = NetGuid(actor.net_guid);
    if !guid.is_dynamic() {
        return Ok(NewActor {
            actor: guid,
            spawn: None,
        });
    }
    let archetype = read_ref(r, ctx, "SerializeNewActor.Archetype")?;
    let level = read_ref(r, ctx, "SerializeNewActor.Level")?;
    if archetype.export.is_some() || level.export.is_some() {
        return Err(DecodeError::Unsupported {
            field: FIELD,
            what: "an archetype or level by path",
        });
    }
    let location = read_spawn_vector(r)?;
    let rotation = if r.read_bit().map_err(read_err(FIELD))? {
        Some(if quantized_rotation {
            SpawnRotation::Quantized(Rotator::read(r, FIELD)?)
        } else {
            SpawnRotation::Full(r.read_frotator_f64().map_err(read_err(FIELD))?)
        })
    } else {
        None
    };
    let scale = read_spawn_vector(r)?;
    let velocity = read_spawn_vector(r)?;
    Ok(NewActor {
        actor: guid,
        spawn: Some(SpawnInfo {
            archetype: NetGuid(archetype.net_guid),
            level: NetGuid(level.net_guid),
            location,
            rotation,
            scale,
            velocity,
        }),
    })
}

/// What `APlayerController::OnSerializeNewActor` appends to a PlayerController's open
/// (`Engine/Private/PlayerController.cpp:1459-1465`, types `Classes/GameFramework/PlayerController.h`):
/// it matches the controller to the client's local player and viewport. The prototype found the
/// 72 bits after the spawn information of every captured PlayerController open to be these three,
/// all 0 (prototype `docs/live-kick-investigation.md` item 12).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerControllerInit {
    /// `NetPlayerIndex`: index of the local player of the connection (0 for the primary player;
    /// child connections of split screen have others).
    pub net_player_index: u8,
    /// `ClientHandshakeId`.
    pub client_handshake_id: u32,
    /// `LocalPlayerConnectionIdentifier`.
    pub local_player_connection_identifier: i32,
}

impl PlayerControllerInit {
    /// Appends the three values (`u8`, `u32`, `int32`, little-endian).
    pub fn write(&self, w: &mut BitWriter) {
        w.write_bits(u64::from(self.net_player_index), u8::BITS);
        w.write_u32_le(self.client_handshake_id);
        w.write_u32_le(u32::from_ne_bytes(
            self.local_player_connection_identifier.to_ne_bytes(),
        ));
    }

    /// Reads the three values.
    pub fn read(r: &mut BitReader<'_>) -> Result<Self, DecodeError> {
        const FIELD: &str = "OnSerializeNewActor";
        let index = r.read_bits(u8::BITS).map_err(read_err(FIELD))?;
        Ok(Self {
            net_player_index: u8::try_from(index)
                .map_err(|_| DecodeError::InvalidLength { field: FIELD })?,
            client_handshake_id: r.read_u32_le().map_err(read_err(FIELD))?,
            local_player_connection_identifier: i32::from_ne_bytes(
                r.read_u32_le().map_err(read_err(FIELD))?.to_ne_bytes(),
            ),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Content blocks
// ---------------------------------------------------------------------------------------------

/// The object a content block is about (`UActorChannel::WriteContentBlockHeader`,
/// `Engine/Private/DataChannel.cpp:4652-4718`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentObject {
    /// The channel's actor: `bIsActor` 1 and nothing else.
    Actor,
    /// A sub-object with a stable name (a default sub-object such as a component): its reference
    /// and the bit `bStablyNamed` 1.
    StablyNamed(NetGuid),
    /// A sub-object the client creates: its reference, `bStablyNamed` 0, `bIsDestroyMessage` 0,
    /// its class, and its outer when the outer is not the actor (`bActorIsOuter`).
    Created {
        /// The sub-object.
        object: NetGuid,
        /// Its class.
        class: NetGuid,
        /// Its outer; `None` when it is the actor.
        outer: Option<NetGuid>,
    },
    /// The header a client writes for a sub-object: the reference only (the client never tells
    /// the server to create objects, `DataChannel.cpp:4683-4685`). Never written by the server.
    ClientSubObject(ObjectRef),
}

fn write_content_header(
    target: &ContentObject,
    has_rep_layout: bool,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<(), EncodeError> {
    const FIELD: &str = "content block header";
    w.write_bit(has_rep_layout);
    w.write_bit(matches!(target, ContentObject::Actor));
    match target {
        ContentObject::Actor => {}
        ContentObject::StablyNamed(object) => {
            write_ref(*object, ctx, w, FIELD)?;
            w.write_bit(true);
        }
        ContentObject::Created {
            object,
            class,
            outer,
        } => {
            write_ref(*object, ctx, w, FIELD)?;
            w.write_bit(false);
            w.write_bit(false);
            write_ref(*class, ctx, w, "content block class")?;
            w.write_bit(outer.is_none());
            if let Some(outer) = outer {
                write_ref(*outer, ctx, w, "content block outer")?;
            }
        }
        ContentObject::ClientSubObject(object) => {
            ctx.object_written(object, FIELD)?;
            object.write(w, FIELD)?;
        }
    }
    Ok(())
}

/// `UActorChannel::WriteContentBlockPayload` (`DataChannel.cpp:4760-4783`): the header, the packed
/// payload size and the payload. On error nothing is written.
pub fn write_content_block_payload(
    target: &ContentObject,
    has_rep_layout: bool,
    payload: &BitWriter,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<(), EncodeError> {
    let bits = u32::try_from(payload.num_bits()).map_err(|_| EncodeError::TooLong {
        field: "content block payload",
        len: payload.num_bits(),
    })?;
    let out = or_rollback(ctx, |ctx| {
        let mut out = BitWriter::new();
        write_content_header(target, has_rep_layout, ctx, &mut out)?;
        out.write_int_packed(bits);
        out.append(payload);
        Ok(out)
    })?;
    w.append(&out);
    Ok(())
}

/// The property content block of `obj` (`FObjectReplicator::ReplicateProperties`,
/// `Engine/Private/DataReplication.cpp:2016-2122`): the RepLayout tape of the fields in `mask` as
/// the payload, `bHasRepLayout` set. When the tape is empty (no field selected) nothing is written
/// and the result is `false`, as the engine writes no block without data. On error nothing is
/// written.
pub fn write_content_block(
    obj: &dyn Replicated,
    target: &ContentObject,
    mask: &FieldMask,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<bool, EncodeError> {
    or_rollback(ctx, |ctx| {
        let mut tape = BitWriter::new();
        obj.write_props(&mut tape, mask, ctx)?;
        if tape.num_bits() == 0 {
            return Ok(false);
        }
        write_content_block_payload(target, true, &tape, ctx, w)?;
        Ok(true)
    })
}

/// A content block header as read (`UActorChannel::ReadContentBlockHeader`, `DataChannel.cpp:4785`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentBlockHeader {
    /// `bHasRepLayout`.
    pub has_rep_layout: bool,
    /// The object.
    pub object: ContentObject,
    /// `NumPayloadBits`; checked against the bits left.
    pub payload_bits: usize,
}

/// Reads a content block header. `from_server` selects the server's header form (with the
/// sub-object's creation information) or the client's (the reference only). A payload size beyond
/// the remaining bits and a delete message are errors.
pub fn read_content_block_header(
    r: &mut BitReader<'_>,
    from_server: bool,
    ctx: &mut dyn RepContext,
) -> Result<ContentBlockHeader, DecodeError> {
    const FIELD: &str = "content block header";
    let has_rep_layout = r.read_bit().map_err(read_err(FIELD))?;
    let is_actor = r.read_bit().map_err(read_err(FIELD))?;
    let object = if is_actor {
        ContentObject::Actor
    } else if !from_server {
        ContentObject::ClientSubObject(read_ref(r, ctx, FIELD)?)
    } else {
        let object = read_ref(r, ctx, FIELD)?;
        if object.export.is_some() {
            return Err(DecodeError::Unsupported {
                field: FIELD,
                what: "a server sub-object by path",
            });
        }
        let object = NetGuid(object.net_guid);
        if r.read_bit().map_err(read_err(FIELD))? {
            ContentObject::StablyNamed(object)
        } else {
            if r.read_bit().map_err(read_err(FIELD))? {
                return Err(DecodeError::Unsupported {
                    field: FIELD,
                    what: "a sub-object delete message",
                });
            }
            let class = NetGuid(read_packed64(r, "content block class")?);
            let outer = if r.read_bit().map_err(read_err(FIELD))? {
                None
            } else {
                Some(NetGuid(read_packed64(r, "content block outer")?))
            };
            ctx.object_read(&ObjectRef::new(class.0), "content block class")?;
            if let Some(outer) = outer {
                ctx.object_read(&ObjectRef::new(outer.0), "content block outer")?;
            }
            ContentObject::Created {
                object,
                class,
                outer,
            }
        }
    };
    let payload_bits = usize::try_from(read_packed32(r, FIELD)?)
        .map_err(|_| DecodeError::InvalidLength { field: FIELD })?;
    if payload_bits > r.remaining() {
        return Err(DecodeError::Truncated {
            field: FIELD,
            needed: payload_bits,
            remaining: r.remaining(),
        });
    }
    Ok(ContentBlockHeader {
        has_rep_layout,
        object,
        payload_bits,
    })
}

// ---------------------------------------------------------------------------------------------
// Replication conditions
// ---------------------------------------------------------------------------------------------

/// `FReplicationFlags` of one actor for one connection, as `UActorChannel::ReplicateActor` sets
/// them (`DataChannel.cpp:3798-3844`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RepFlags {
    /// `bNetInitial`: the channel is being opened.
    pub net_initial: bool,
    /// `bNetOwner`: the connection owns the actor.
    pub net_owner: bool,
    /// `bNetSimulated`: the actor's remote role for this connection is `ROLE_SimulatedProxy`.
    pub net_simulated: bool,
    /// `bRepPhysics`: `ReplicatedMovement.bRepPhysics` of the actor.
    pub rep_physics: bool,
}

/// A replication condition of the catalog that is not an engine condition.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("field `{field}` has the unknown replication condition `{cond}`")]
pub struct ConditionError {
    /// The field.
    pub field: &'static str,
    /// The condition text.
    pub cond: &'static str,
}

/// Whether a field with the catalog condition `cond` is sent under `flags`:
/// `UE::Net::BuildConditionMapFromRepFlags` (UE 5.8.2 `Engine/Public/Net/RepLayout.h:135-170`) for
/// a game connection (never a replay). `custom` is active: a `COND_Custom` property is sent unless
/// the game turns it off with `DOREPLIFETIME_ACTIVE_OVERRIDE`, and the server decides that by not
/// setting the field. `None` is `COND_None`.
pub fn condition_holds(cond: Option<&str>, flags: RepFlags) -> Option<bool> {
    let replay = false;
    Some(match cond {
        None | Some("none") => true,
        Some("initial_only") => flags.net_initial,
        Some("owner_only") => flags.net_owner,
        Some("skip_owner") => !flags.net_owner,
        Some("simulated_only") => flags.net_simulated,
        Some("simulated_only_no_replay") => flags.net_simulated && !replay,
        Some("autonomous_only") => !flags.net_simulated,
        Some("simulated_or_physics") => flags.net_simulated || flags.rep_physics,
        Some("simulated_or_physics_no_replay") => {
            (flags.net_simulated || flags.rep_physics) && !replay
        }
        Some("initial_or_owner") => flags.net_initial || flags.net_owner,
        Some("replay_or_owner") => replay || flags.net_owner,
        Some("replay_only") => replay,
        Some("skip_replay") => !replay,
        Some("custom") | Some("dynamic") => true,
        Some("never") => false,
        Some(_) => return None,
    })
}

/// The fields of `class` whose condition holds under `flags`.
pub fn condition_mask(class: &ClassInfo, flags: RepFlags) -> Result<FieldMask, ConditionError> {
    let mut mask = FieldMask::empty();
    for (index, field) in class.fields.iter().enumerate() {
        match condition_holds(field.cond, flags) {
            Some(true) => {
                mask.insert(index);
            }
            Some(false) => {}
            None => {
                return Err(ConditionError {
                    field: field.name,
                    cond: field.cond.unwrap_or_default(),
                });
            }
        }
    }
    Ok(mask)
}

// ---------------------------------------------------------------------------------------------
// Change versions and shadow state
// ---------------------------------------------------------------------------------------------

/// Per-field change versions of one replicated object (spec §9.4): in the replicate phase the
/// dirty bits of the generated struct are folded into versions, so any number of connections can
/// compare what they have sent with what changed. Version 0 means "never set".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeVersions {
    versions: Vec<u64>,
    current: u64,
}

impl ChangeVersions {
    /// Versions for an object of `class`, nothing set yet.
    pub fn new(class: &ClassInfo) -> Self {
        Self {
            versions: vec![0; class.fields.len()],
            current: 0,
        }
    }

    /// Folds the dirty bits of `obj` into a new version and clears them. Nothing changes when no
    /// bit is set.
    pub fn fold(&mut self, obj: &mut dyn Replicated) {
        let dirty = obj.dirty_mask();
        if dirty.is_empty() {
            return;
        }
        self.current = self.current.saturating_add(1);
        for index in dirty.iter() {
            if let Some(version) = self.versions.get_mut(index) {
                *version = self.current;
            }
        }
        obj.clear_dirty();
    }

    /// Marks the fields in `mask` as changed in a new version, whatever their dirty bits say: for
    /// an object whose state was set without dirty bits (values taken over from elsewhere, such as
    /// a decoded tape), so that every connection gets them. Nothing changes for an empty mask.
    pub fn touch(&mut self, mask: &FieldMask) {
        if mask.is_empty() {
            return;
        }
        self.current = self.current.saturating_add(1);
        for index in mask.iter() {
            if let Some(version) = self.versions.get_mut(index) {
                *version = self.current;
            }
        }
    }

    /// The version of a field; 0 when it was never set.
    pub fn version(&self, field: usize) -> u64 {
        self.versions.get(field).copied().unwrap_or(0)
    }

    /// The fields that were ever set: the full state an open writes.
    pub fn set_fields(&self) -> FieldMask {
        let mut mask = FieldMask::empty();
        for (index, version) in self.versions.iter().enumerate() {
            if *version > 0 {
                mask.insert(index);
            }
        }
        mask
    }
}

/// What one connection has of one replicated object (the engine's per-connection
/// `FSendingRepState`): per field the version last sent and the version known to be delivered, and
/// the versions in flight per bunch with the packets it went out in (a partial bunch spans several,
/// `FPacketIdRange`). The first update of a new shadow is the full state, whatever the dirty bits
/// say; later updates carry only the fields whose version moved on; a lost packet makes the fields
/// of its bunch pending again for this connection only.
///
/// Whether an update is the channel's initial one (`RepFlags::net_initial`, `bNetInitial`) is the
/// channel's state, not the shadow's: it holds only until the open bunch is sent
/// (`OpenPacketId.First == INDEX_NONE`, `DataChannel.cpp:3779-3803`); the reliable open is resent
/// by the channel layer, and a NAK never makes the channel initial again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepShadow {
    sent: Vec<u64>,
    delivered: Vec<u64>,
    in_flight: Vec<(PacketIdRange, Vec<(usize, u64)>)>,
}

impl RepShadow {
    /// A connection that has received nothing of an object of `class` (the channel is opening).
    pub fn new(class: &ClassInfo) -> Self {
        Self {
            sent: vec![0; class.fields.len()],
            delivered: vec![0; class.fields.len()],
            in_flight: Vec::new(),
        }
    }

    /// Whether no field is sent or in flight (a new shadow, or every send was lost). Not
    /// `bNetInitial`: see the type docs.
    pub fn nothing_sent(&self) -> bool {
        self.sent.iter().all(|v| *v == 0)
    }

    /// The fields this connection has not received in their current version. For a new shadow
    /// that is every field ever set: the full state.
    pub fn pending(&self, versions: &ChangeVersions) -> FieldMask {
        let mut mask = FieldMask::empty();
        for (index, sent) in self.sent.iter().enumerate() {
            if versions.version(index) > *sent {
                mask.insert(index);
            }
        }
        mask
    }

    /// Records that the fields in `mask` went out, with their current versions, in the bunch sent
    /// in `packets`.
    pub fn sent(&mut self, packets: PacketIdRange, mask: &FieldMask, versions: &ChangeVersions) {
        let mut fields = Vec::new();
        for index in mask.iter() {
            if let Some(sent) = self.sent.get_mut(index) {
                let version = versions.version(index);
                *sent = version;
                fields.push((index, version));
            }
        }
        if !fields.is_empty() {
            self.in_flight.push((packets, fields));
        }
    }

    /// Every packet up to and including `packet` arrived: a bunch whose last packet is among them
    /// is delivered (`OutPacketIdRange.Last <= OutAckPacketId`). Reports come in packet order, so a
    /// lost packet of the bunch was reported first.
    pub fn on_delivered(&mut self, packet: PacketId) {
        let delivered = &mut self.delivered;
        self.in_flight.retain(|(packets, fields)| {
            if packets.last() > packet {
                return true;
            }
            for (index, version) in fields {
                if let Some(d) = delivered.get_mut(*index) {
                    *d = (*d).max(*version);
                }
            }
            false
        });
    }

    /// The packet was lost (NAK): the fields of every bunch in flight that went out in it
    /// (`OutPacketIdRange.InRange`) become pending again, the whole lost changelist, even a field a
    /// later bunch already carries: the engine marks the history item `Resend` and merges its
    /// changelist into the next send (`FObjectReplicator::ReceivedNak`, `FRepLayout::
    /// ReplicateProperties` with `NumNaks`; Phase 2 G-P2-22 (b)). The field goes out again with its
    /// current value.
    pub fn on_lost(&mut self, packet: PacketId) {
        let mut lost = Vec::new();
        self.in_flight.retain(|(packets, fields)| {
            if packets.contains(packet) {
                lost.extend_from_slice(fields);
                false
            } else {
                true
            }
        });
        for (index, version) in lost {
            if let (Some(sent), Some(delivered)) =
                (self.sent.get_mut(index), self.delivered.get(index))
            {
                // Below the lost version even when a later send moved `sent` on, so that the field
                // is pending; never above what the client is known to hold.
                *sent = (*delivered).min(version.saturating_sub(1));
            }
        }
    }
}
