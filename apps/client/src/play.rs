//! Ordered clientbound presentation on a fresh epoch. A separate supervisor
//! must establish an authenticated stream. No constructor here establishes
//! login, owns credentials, writes packets, or grants access to a server.
//! IDs: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
use crate::{Error, Progress, View};
use kestrel_protocol::{
    abilities::{self, Abilities},
    actor, changes, column,
    entity::{self, Object},
    framing::{BlockHit, Framing, Packet},
    inventory::{self, OwnedStack, Stack, WireStack},
    login,
    outbound::Outbound,
    pose::{self, Join, Pose},
    stream::Assembler,
};
use kestrel_scene::{
    gpu::{Actor, Camera, FallingBlock, MAX_MOVING},
    session::{self, Scene},
};
use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

// Each reply is a framed, optionally compressed message of at most 123 raw
// bytes. Do not let a peer that refuses to read accumulate unlimited work.
const MAX_REPLIES: usize = 32;

// Keep spawn classes distinct. Mob IDs and object IDs are unrelated.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    Object,
    Player,
    Mob,
}

struct Tracked {
    object: Object,
    form: Form,
    head_yaw: u8,
    flags: u8,
}

impl Tracked {
    // Base visibility and crouch bits only. Omitted flag updates leave
    // visibility unchanged. Hidden transforms stay off GPU.
    // <https://c4k3.github.io/wiki.vg/Entity_metadata.html#Entity>
    fn hidden(&self) -> bool {
        self.flags & 0x20 != 0
    }

    // <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/entities.json>
    fn actor(&self) -> Option<Actor> {
        if self.hidden() {
            return None;
        }
        let style = match (self.form, self.object.kind) {
            (Form::Player, _) if self.flags & 2 != 0 => 128,
            (Form::Player, _) => 0,
            (Form::Mob, 90..=92) => self.object.kind - 89,
            _ => return None,
        };
        Some(Actor {
            position: self.object.position,
            style,
            yaw: self.object.yaw,
            head_yaw: self.head_yaw,
            pitch: self.object.pitch,
        })
    }
}

/// Scene submission sequences for the requested section and moving batch.
/// These do not establish GPU completion, visibility or actor movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    pub section_revision: u64,
    pub entity_revision: u64,
    pub state: u16,
}

// A click can outlive the actor it hit, even if the same ID is reused at
// the same position. Only the trusted pump keeps these within one session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PrimaryTarget {
    id: i32,
    view: AimView,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct UseTarget {
    view: AimView,
    slot: u8,
    revision: u64,
    hit: Option<BlockHit>,
}

impl UseTarget {
    pub(crate) fn is_block(self) -> bool {
        self.hit.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct AimView {
    correction: u64,
    pose: Pose,
    terrain: u64,
    // A view may have no moving instances yet.
    entities: Option<u64>,
}

/// Eligibility at the current position for the isolated flat-ground walk.
/// A frame can be rendered before its supporting terrain arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    WaitingPosition,
    /// The last camera position is no longer a reliable walking origin.
    WaitingCorrection,
    WaitingTerrain,
    Unsupported,
    Ready,
    /// Only respawn handling is allowed until the server starts a new life.
    Dead,
}

impl Readiness {
    pub(crate) fn allows_capture(self) -> bool {
        // A positioned player must be able to reclaim focus to request respawn.
        matches!(self, Self::Ready | Self::Dead)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Join(Join),
    KeepAlive(i32),
    /// A decline was queued. No pack URL or identifier is exposed.
    PackDeclined,
    Compression,
    Time,
    Weather,
    Spawn,
    Vitals,
    Inventory,
    HeldItem,
    Abilities,
    GameMode,
    Camera,
    /// Local mount changed or was removed. No vehicle physics are inferred.
    Riding,
    /// Local bed entry or wake. The bed block is not a walking position.
    Sleeping,
    Correction,
    /// Server-applied motion to this player. May include terrain removals.
    Impulse,
    Respawn,
    Terrain,
    Object,
    Disconnect,
    /// Accepted frame boundary only. Never infer that this content was handled.
    Unsupported(u8),
}

#[derive(Clone, Copy, PartialEq)]
enum Mapping {
    Custom,
    Catalog,
}

/// A missing update must not be presented as an empty slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    #[default]
    Unknown,
    Empty,
    Occupied(Stack),
}

impl From<Option<Stack>> for Slot {
    fn from(value: Option<Stack>) -> Self {
        value.map_or(Self::Empty, Self::Occupied)
    }
}

const HOTBAR_START: usize = 36;
const MAX_HELD_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Container {
    Player,
    Open(u8),
    Unknown,
}

// A display summary can survive an unknown container update. It cannot
// certify that the current hand is empty, or reconstruct a tagged stack.
enum HandSlot {
    Unavailable,
    Empty,
    Item(OwnedStack),
}

struct Inventory {
    slots: [Slot; inventory::PLAYER_SLOTS],
    // Only the selected hotbar slot can be used. Keep its exact bytes private
    // to this connection, including the original validated compound tag.
    hotbar_wire: [HandSlot; 9],
    selected: Option<u8>,
    held_revision: u64,
    container: Container,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [Slot::Unknown; inventory::PLAYER_SLOTS],
            hotbar_wire: [const { HandSlot::Unavailable }; 9],
            selected: None,
            held_revision: 0,
            container: Container::Player,
        }
    }
}

impl Inventory {
    fn replace(&mut self, index: usize, item: Option<WireStack<'_>>) {
        self.slots[index] = item.as_ref().map(WireStack::summary).into();
        if self.container == Container::Player
            && let Some(hotbar) = index.checked_sub(HOTBAR_START)
        {
            // A clear, oversized replacement or nonpositive stack must remove
            // the previous bytes even if its display summary has not changed.
            self.hotbar_wire[hotbar] = match item {
                None => HandSlot::Empty,
                Some(wire)
                    if wire.summary().id > 0
                        && wire.summary().count > 0
                        && wire.bytes().len() <= MAX_HELD_BYTES =>
                {
                    HandSlot::Item(wire.to_owned_stack())
                }
                Some(_) => HandSlot::Unavailable,
            };
        }
    }

    fn forget_wire(&mut self, sequence: u64) {
        // Other containers can alias the hotbar. Their slot mapping is not
        // known, so require a fresh player-window update before using an item.
        self.hotbar_wire = [const { HandSlot::Unavailable }; 9];
        self.held_revision = sequence;
    }

    fn hand(&self) -> Option<Option<WireStack<'_>>> {
        if self.container != Container::Player {
            return None;
        }
        match self.hotbar_wire.get(usize::from(self.selected?))? {
            HandSlot::Unavailable => None,
            HandSlot::Empty => Some(None),
            HandSlot::Item(stack) => Some(Some(stack.as_wire())),
        }
    }

    fn selected_wire(&self) -> Option<WireStack<'_>> {
        self.hand().flatten()
    }
}

pub struct Session {
    mapping: Option<Mapping>,
    view: View,
    dimension: Option<i32>,
    sky: crate::sky::Sky,
    spawn: Option<[i32; 3]>,
    vitals: Option<kestrel_protocol::vitals::Vitals>,
    inventory: Inventory,
    dead: bool,
    displaced: bool,
    vehicle: Option<i32>,
    sleeping: bool,
    pose: Option<Pose>,
    last_correction: u64,
    framing: Framing,
    assembler: Assembler,
    replies: VecDeque<Vec<u8>>,
    sequence: u64,
    local_id: Option<i32>,
    camera_target: Option<i32>,
    game_mode: Option<u8>,
    abilities: Option<Abilities>,
    objects: BTreeMap<i32, Tracked>,
    objects_dirty: bool,
    entity_revision: Option<u64>,
    closed: bool,
}

impl Session {
    pub fn new(scene: &mut Scene, framing: Framing) -> Self {
        Self {
            mapping: None,
            view: View::new(scene.reset()),
            dimension: None,
            sky: Default::default(),
            spawn: None,
            vitals: None,
            inventory: Inventory::default(),
            dead: false,
            displaced: false,
            vehicle: None,
            sleeping: false,
            pose: None,
            last_correction: 0,
            framing,
            assembler: Assembler::default(),
            replies: VecDeque::new(),
            sequence: 0,
            local_id: None,
            camera_target: None,
            game_mode: None,
            abilities: None,
            objects: BTreeMap::new(),
            objects_dirty: false,
            entity_revision: None,
            closed: false,
        }
    }

    pub fn dimension(&self) -> Option<i32> {
        self.dimension
    }

    pub fn world_time(&self) -> Option<kestrel_protocol::time::Time> {
        self.sky.time.map(|(time, _)| time)
    }

    pub fn weather(&self) -> crate::sky::Weather {
        self.sky.weather
    }

    pub(crate) fn daylight(&self, now: Instant) -> Option<kestrel_scene::gpu::Daylight> {
        self.sky.sample(self.dimension?, now)
    }
    pub fn spawn_marker(&self) -> Option<[i32; 3]> {
        self.spawn
    }
    pub fn pose(&self) -> Option<Pose> {
        self.pose
    }
    pub fn abilities(&self) -> Option<Abilities> {
        self.abilities
    }
    pub fn game_mode(&self) -> Option<u8> {
        self.game_mode
    }
    /// Server's requested target. Rendering another entity's POV is unsupported.
    pub fn camera_target(&self) -> Option<i32> {
        self.camera_target
    }
    /// The server can identify a mount before we have a model for it.
    pub fn vehicle(&self) -> Option<i32> {
        self.vehicle
    }
    pub fn sleeping(&self) -> bool {
        self.sleeping
    }
    pub(crate) fn suspended(&self) -> bool {
        self.vehicle.is_some() || self.sleeping
    }
    /// Additional restrictions for our flat-ground trial. The last abilities
    /// float is also described as an FOV modifier. A nonpositive value takes
    /// us outside the tested range. Never use it to derive a step distance.
    pub(crate) fn walking_permitted(&self) -> bool {
        !self.suspended()
            && self.local_id == self.camera_target
            && self.game_mode != Some(3)
            && self
                .abilities
                .is_none_or(|a| !a.flying() && a.walking_speed > 0.)
    }
    /// Latest footing and life state. A health update cannot start a new life.
    pub fn readiness(&self) -> Readiness {
        let Some(pose) = self.pose else {
            return Readiness::WaitingPosition;
        };
        if self.dead {
            return Readiness::Dead;
        }
        if self.suspended() {
            return Readiness::Unsupported;
        }
        if self.displaced {
            return Readiness::WaitingCorrection;
        }
        if !self.walking_permitted() {
            return Readiness::Unsupported;
        }
        crate::clearance::readiness(&self.view, pose.feet)
    }
    /// Latest server reading for this life. No health is assumed on join.
    pub fn vitals(&self) -> Option<kestrel_protocol::vitals::Vitals> {
        self.vitals
    }
    /// Last server selection or fully flushed local change. A flush does
    /// not establish that the server has accepted the player's selection.
    pub fn selected_slot(&self) -> Option<u8> {
        self.inventory.selected
    }
    pub fn inventory(&self) -> &[Slot; inventory::PLAYER_SLOTS] {
        &self.inventory.slots
    }
    /// Stack summaries only. Use inventory() to distinguish unknown from empty.
    pub fn hotbar(&self) -> [Option<Stack>; 9] {
        std::array::from_fn(|i| match self.inventory.slots[HOTBAR_START + i] {
            Slot::Occupied(stack) => Some(stack),
            Slot::Unknown | Slot::Empty => None,
        })
    }
    pub(crate) fn selection_request(&self, slot: u8) -> Result<Vec<u8>, Error> {
        Ok(self.framing.encode(&Outbound::HeldItem(slot))?)
    }
    pub(crate) fn selected(&mut self, slot: u8) {
        self.inventory.selected = Some(slot);
    }
    /// A tag can change without altering any of the public stack fields.
    pub(crate) fn held_revision(&self) -> u64 {
        self.inventory.held_revision
    }
    fn usable_wire(&self) -> Option<WireStack<'_>> {
        if self.readiness() != Readiness::Ready {
            return None;
        }
        self.inventory.selected_wire()
    }
    pub(crate) fn usable_item(&self) -> Option<Stack> {
        Some(self.usable_wire()?.summary())
    }
    pub(crate) fn use_item_request(&self) -> Result<Vec<u8>, Error> {
        let wire = self.usable_wire().ok_or(Error::Phase)?;
        Ok(self.framing.use_item(&wire)?)
    }
    pub(crate) fn release_item_request(&self) -> Result<Vec<u8>, Error> {
        // Loss of control or a replaced stack can itself require a release.
        self.local_id.ok_or(Error::Phase)?;
        Ok(self.framing.encode(&Outbound::ReleaseItem)?)
    }
    pub(crate) fn sneak_request(&self, held: bool) -> Result<Vec<u8>, Error> {
        let entity_id = self.local_id.ok_or(Error::Phase)?;
        Ok(self.framing.encode(&Outbound::Sneak { entity_id, held })?)
    }
    // The viewport separately verifies that this submission reached the
    // screen. Never use a newer CPU snapshot to pick from an older batch.
    fn aim_view(&self) -> Option<AimView> {
        if self.mapping != Some(Mapping::Catalog)
            || self.objects_dirty
            || self.view.dirty.len() != 0
            || self.readiness() != Readiness::Ready
        {
            return None;
        }
        Some(AimView {
            correction: self.last_correction,
            pose: self.pose?,
            terrain: self.view.last?,
            entities: self.entity_revision,
        })
    }
    fn displayed_view(&self, displayed: Pose) -> Option<AimView> {
        let mut view = self.aim_view()?;
        // A local turn can be displayed before the 50 ms movement sample.
        // Require this exact pose on the wire before sending the action.
        if view.pose.feet != displayed.feet {
            return None;
        }
        view.pose = displayed;
        Some(view)
    }
    pub(crate) fn secondary_aim(&self, camera: Camera, displayed: Pose) -> Option<UseTarget> {
        let view = self.displayed_view(displayed)?;
        let slot = self.selected_slot()?;
        let item = self.inventory.hand()?;
        // A mob with no displayed silhouette cannot be treated as clear air.
        let unknown_mobs = self
            .objects
            .values()
            .filter(|tracked| {
                tracked.form == Form::Mob && !tracked.hidden() && tracked.actor().is_none()
            })
            .map(|tracked| tracked.object.position);
        let actors = self.objects.values().filter_map(Tracked::actor);
        let obstacles = self
            .objects
            .values()
            .filter(|tracked| tracked.form == Form::Object && !tracked.hidden())
            .map(|tracked| tracked.object.position);
        let hit = crate::picking::secondary(camera, actors, obstacles, unknown_mobs, |pos| {
            self.view.known_state(pos)
        })?;
        if let Some(block) = hit {
            // Known cells can exist before the section reaches the scene.
            // Pin only a hit on a section the trusted presenter submitted.
            self.view.submitted_state(block.position)?;
        } else if item.is_none() {
            return None;
        }
        Some(UseTarget {
            view,
            slot,
            revision: self.held_revision(),
            hit,
        })
    }
    pub(crate) fn secondary_valid(&self, target: UseTarget) -> bool {
        self.aim_view() == Some(target.view)
            && self.selected_slot() == Some(target.slot)
            && self.held_revision() == target.revision
            && self
                .inventory
                .hand()
                .is_some_and(|item| target.is_block() || item.is_some())
    }
    pub(crate) fn use_block_request(&self, target: UseTarget) -> Result<Vec<u8>, Error> {
        let hit = target.hit.ok_or(Error::Phase)?;
        if !self.secondary_valid(target) {
            return Err(Error::Phase);
        }
        let item = self.inventory.hand().ok_or(Error::Phase)?;
        Ok(self.framing.use_block(hit, item.as_ref())?)
    }
    #[cfg(test)]
    fn primary_target(&self, camera: Camera) -> Option<PrimaryTarget> {
        self.displayed_target(camera, self.pose?)
    }
    pub(crate) fn displayed_target(
        &self,
        camera: Camera,
        displayed: Pose,
    ) -> Option<PrimaryTarget> {
        let view = self.displayed_view(displayed)?;
        let local = self.local_id?;
        let actors = self
            .objects
            .values()
            .filter(|tracked| tracked.object.id != local)
            .filter_map(|tracked| Some((tracked.object.id, tracked.actor()?)));
        // Conservatively block the ray even for object types without a model.
        let obstacles = self
            .objects
            .values()
            .filter(|tracked| tracked.form == Form::Object && !tracked.hidden())
            .map(|tracked| tracked.object.position);
        let id =
            crate::picking::target(camera, actors, obstacles, |pos| self.view.known_state(pos))?;
        Some(PrimaryTarget { id, view })
    }
    pub(crate) fn primary_valid(&self, target: PrimaryTarget) -> bool {
        self.aim_view() == Some(target.view)
            && self.local_id.is_some_and(|local| local != target.id)
            && self
                .objects
                .get(&target.id)
                .and_then(Tracked::actor)
                .is_some()
    }
    pub(crate) fn swing_request(&self) -> Result<Vec<u8>, Error> {
        if self.readiness() != Readiness::Ready {
            return Err(Error::Phase);
        }
        Ok(self.framing.encode(&Outbound::Swing)?)
    }
    pub(crate) fn attack_request(&self, target: PrimaryTarget) -> Result<Vec<u8>, Error> {
        if !self.primary_valid(target) {
            return Err(Error::Phase);
        }
        Ok(self.framing.encode(&Outbound::Attack(target.id))?)
    }
    pub(crate) fn client_settings(&self) -> Result<Vec<u8>, Error> {
        Ok(self.framing.encode(&Outbound::ClientSettings)?)
    }
    pub(crate) fn respawn_request(&self) -> Result<Vec<u8>, Error> {
        Ok(self.framing.encode(&Outbound::RequestRespawn)?)
    }
    pub(crate) fn predicted(&mut self, sent: Pose) {
        self.pose = Some(sent);
    }

    /// Only a small walk across known, solid flat ground is supported.
    /// Do not guess the player's on-ground flag for an unsupported position.
    pub(crate) fn walk(
        &self,
        intent: crate::controls::Intent,
        refresh: bool,
    ) -> Result<Option<(Vec<u8>, Pose)>, Error> {
        if self.dead || self.displaced || !self.walking_permitted() {
            return Ok(None);
        }
        let Some(base) = self.pose else {
            return Ok(None);
        };
        let Some(mut next) = crate::step::candidate(base, intent) else {
            return Ok(None);
        };
        if !crate::clearance::allows(&self.view, base.feet, next.feet) {
            if !crate::clearance::allows(&self.view, base.feet, base.feet) {
                return Ok(None);
            }
            // A wall stops translation, but the user can still turn.
            next.feet = base.feet;
        }
        let bytes = self
            .framing
            .encode(&crate::step::packet(base, next, refresh))?;
        Ok(Some((bytes, next)))
    }
    pub fn view(&self) -> &View {
        &self.view
    }

    /// For a trusted capture host with this session as the sole scene writer.
    /// Require the entire current client view to have reached the scene.
    pub fn observation(
        &self,
        scene: &Scene,
        position: [i32; 3],
        entity: i32,
    ) -> Result<Observation, Error> {
        self.check(scene)?;
        if self.mapping != Some(Mapping::Catalog) || self.objects_dirty {
            return Err(Error::Phase);
        }
        self.objects
            .get(&entity)
            .and_then(Tracked::actor)
            .ok_or(Error::Phase)?;
        let (state, section_revision) = self.view.submitted_state(position).ok_or(Error::Phase)?;
        // Pack selection changes textures, never the set of mapped states.
        if !crate::blocks::mapped(state) {
            return Err(Error::Phase);
        }
        Ok(Observation {
            state,
            section_revision,
            entity_revision: self.entity_revision.ok_or(Error::Phase)?,
        })
    }

    /// Adapt server degrees (+Z at zero, positive pitch down) to the scene
    /// convention (-Z, positive pitch up). The host chooses eye height and lens.
    pub fn camera(&self, eye_height: f64, fov_y: f32, far: f32) -> Option<Camera> {
        Self::camera_for(self.pose?, eye_height, fov_y, far)
    }

    pub(crate) fn camera_for(pose: Pose, eye_height: f64, fov_y: f32, far: f32) -> Option<Camera> {
        let mut eye = pose.feet;
        eye[1] += eye_height;
        let camera = Camera {
            eye,
            yaw: (pose.yaw.rem_euclid(360.) - 180.).to_radians(),
            pitch: -pose.pitch.to_radians(),
            fov_y,
            near: 0.05,
            far,
        };
        camera.frustum([1, 1]).ok()?;
        Some(camera)
    }

    pub(crate) fn check(&self, scene: &Scene) -> Result<(), Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        if !scene.is_current(&self.view.epoch) {
            return Err(Error::Presentation(session::Error::WrongSession));
        }
        Ok(())
    }

    fn clear_world(&mut self, scene: &mut Scene) {
        self.mapping = None;
        self.sky = Default::default();
        self.view = View::new(scene.reset());
        self.pose = None;
        self.spawn = None;
        self.vitals = None;
        self.inventory = Inventory::default();
        self.dead = false;
        self.displaced = false;
        self.vehicle = None;
        self.sleeping = false;
        self.objects.clear();
        self.objects_dirty = false;
        self.entity_revision = None;
    }

    pub fn close(&mut self, scene: &mut Scene) -> Result<(), Error> {
        self.check(scene)?;
        self.clear_world(scene);
        self.dimension = None;
        self.local_id = None;
        self.camera_target = None;
        self.abilities = None;
        self.game_mode = None;
        self.framing = Framing::default();
        self.assembler = Assembler::default();
        self.replies.clear();
        self.closed = true;
        Ok(())
    }

    /// Consume one complete frame from buffered input. Keep blocking socket
    /// reads off the render thread. Any malformed frame retires this epoch.
    pub fn receive(&mut self, scene: &mut Scene, input: &mut &[u8]) -> Result<Event, Error> {
        self.check(scene)?;
        match self.ingest(scene, input)? {
            Some(event) => Ok(event),
            None => {
                self.close(scene)?;
                Err(kestrel_protocol::Error::FrameSize.into())
            }
        }
    }

    /// Consume at most one event. A partial frame remains bound to this
    /// session. The caller owns any unconsumed suffix of the input.
    pub fn ingest(&mut self, scene: &mut Scene, input: &mut &[u8]) -> Result<Option<Event>, Error> {
        self.ingest_at(scene, input, Instant::now())
    }

    pub(crate) fn ingest_at(
        &mut self,
        scene: &mut Scene,
        input: &mut &[u8],
        now: Instant,
    ) -> Result<Option<Event>, Error> {
        self.check(scene)?;
        let result = self.ingest_inner(scene, input, now);
        if result.is_err() || result == Ok(Some(Event::Disconnect)) {
            self.close(scene)?;
        }
        result
    }

    fn ingest_inner(
        &mut self,
        scene: &mut Scene,
        input: &mut &[u8],
        now: Instant,
    ) -> Result<Option<Event>, Error> {
        let Some(packet) = self.assembler.packet(input, self.framing)? else {
            return Ok(None);
        };
        let event = self.apply(scene, &packet, now)?;
        // Encode now so a later threshold change cannot reframe an older reply.
        // Protocol 47 has no teleport ID. The ground value is provisional
        // pending observation of an authorized reference session.
        let response = match event {
            Event::KeepAlive(id) => self.framing.encode(&Outbound::KeepAlive(id))?,
            Event::PackDeclined => self.framing.decline_pack(packet.payload())?,
            Event::Correction => self.framing.encode(&Outbound::PositionLook {
                pose: self.pose.ok_or(Error::Phase)?,
                on_ground: false,
            })?,
            _ => return Ok(Some(event)),
        };
        if self.replies.len() >= MAX_REPLIES {
            return Err(Error::Capacity);
        }
        self.replies.push_back(response);
        Ok(Some(event))
    }

    /// The host writes these bytes through the protected stream, in order.
    pub fn take_reply(&mut self, scene: &Scene) -> Result<Option<Vec<u8>>, Error> {
        self.check(scene)?;
        Ok(self.replies.pop_front())
    }

    pub(crate) fn partial_frame(&self) -> bool {
        !self.assembler.is_empty()
    }

    pub(crate) fn remaining_in_frame(&self) -> Option<usize> {
        self.assembler.remaining_in_frame()
    }

    fn apply(&mut self, scene: &mut Scene, packet: &Packet, now: Instant) -> Result<Event, Error> {
        let id = packet.id();
        let payload = packet.payload();
        self.sequence = self.sequence.checked_add(1).ok_or(Error::Order)?;
        if id == 0x40 {
            login::disconnect(payload)?;
            return Ok(Event::Disconnect);
        }
        let Some(dimension) = self.dimension else {
            if id != 1 {
                return Err(Error::Phase);
            }
            let join = pose::join(payload)?;
            self.local_id = Some(join.entity_id);
            self.camera_target = self.local_id;
            self.game_mode = Some(join.game_mode);
            self.dimension = Some(join.dimension);
            return Ok(Event::Join(join));
        };
        let sky = dimension == 0;
        let event = match id {
            0 => Event::KeepAlive(packet.number()?),
            1 => return Err(Error::Phase),
            3 => {
                self.sky.time = Some((kestrel_protocol::time::decode(payload)?, now));
                Event::Time
            }
            5 => {
                self.spawn = Some(pose::spawn(payload)?);
                Event::Spawn
            }
            6 => {
                let reading = kestrel_protocol::vitals::decode(payload)?;
                self.dead |= reading.health <= 0.;
                self.vitals = Some(reading);
                Event::Vitals
            }
            7 => {
                let (next, mode) = pose::respawn_info(payload)?;
                // The server may retain loaded terrain for same-world respawns.
                if next != dimension {
                    self.clear_world(scene);
                }
                self.pose = None;
                self.camera_target = self.local_id;
                self.game_mode = Some(mode);
                self.abilities = None;
                self.vitals = None;
                self.inventory = Inventory::default();
                self.dead = false;
                self.displaced = false;
                self.vehicle = None;
                self.sleeping = false;
                self.dimension = Some(next);
                self.sky = Default::default();
                Event::Respawn
            }
            8 => {
                // We retain the last camera for display. It is not a valid
                // reference for relative coordinates after unmodeled motion.
                // A relative yaw or pitch still has a known base.
                if self.displaced && payload.last().is_some_and(|flags| flags & 7 != 0) {
                    return Err(Error::Phase);
                }
                self.pose = Some(pose::correct(payload, self.pose)?);
                self.last_correction = self.sequence;
                self.displaced = self.suspended();
                Event::Correction
            }
            0x09 => {
                self.selected(inventory::held(payload)?);
                Event::HeldItem
            }
            0x0a => {
                let (player, _) = actor::bed(payload)?;
                if Some(player) != self.local_id || self.sleeping {
                    return Ok(Event::Unsupported(id));
                }
                self.sleeping = true;
                Event::Sleeping
            }
            0x0b => {
                let (player, animation) = actor::animation(payload)?;
                // Protocol 47 animation 2 is Leave Bed.
                if Some(player) != self.local_id || animation != 2 || !self.sleeping {
                    return Ok(Event::Unsupported(id));
                }
                self.sleeping = false;
                Event::Sleeping
            }
            0x0c | 0x0e | 0x0f => {
                let tracked = if id == 0x0e {
                    let object = entity::spawn(payload)?;
                    Tracked {
                        object,
                        form: Form::Object,
                        head_yaw: object.yaw,
                        flags: 0,
                    }
                } else {
                    let actor::Spawn {
                        object,
                        flags,
                        head_yaw,
                    } = actor::spawn(id, payload)?;
                    Tracked {
                        object,
                        form: if id == 0x0c { Form::Player } else { Form::Mob },
                        head_yaw,
                        flags,
                    }
                };
                let key = tracked.object.id;
                if self.objects.contains_key(&key) || Some(key) == self.local_id {
                    return Err(Error::Phase);
                }
                if self.objects.len() >= MAX_MOVING {
                    return Err(Error::Capacity);
                }
                self.objects.insert(key, tracked);
                self.objects_dirty = true;
                Event::Object
            }
            0x12 => {
                let (key, velocity) = entity::velocity(payload)?;
                if self.local_id == Some(key) {
                    if velocity == [0; 3] {
                        // Stopping does not tell us where the player stopped.
                        Event::Object
                    } else {
                        self.displaced = true;
                        Event::Impulse
                    }
                } else if let Some(tracked) = self.objects.get_mut(&key) {
                    // Record the server value without extrapolating a transform.
                    tracked.object.velocity = Some(velocity);
                    Event::Object
                } else {
                    Event::Unsupported(id)
                }
            }
            0x13 => {
                let mut event = Event::Object;
                for key in entity::remove(payload)? {
                    self.objects_dirty |= self.objects.remove(&key).is_some();
                    if self.vehicle == Some(key) {
                        self.vehicle = None;
                        event = Event::Riding;
                    }
                }
                event
            }
            0x15..=0x18 => {
                let motion = entity::motion(id, payload)?;
                // A player or mob can also receive motion. Never create an
                // object from an unknown ID or borrow its previous transform.
                let Some(tracked) = self.objects.get_mut(&motion.id) else {
                    return Ok(Event::Unsupported(id));
                };
                let object = &mut tracked.object;
                let old = *object;
                motion.apply(object)?;
                self.objects_dirty |= *object != old;
                Event::Object
            }
            0x19 => {
                let (key, head) = actor::head(payload)?;
                let Some(tracked) = self.objects.get_mut(&key) else {
                    return Ok(Event::Unsupported(id));
                };
                self.objects_dirty |= tracked.head_yaw != head;
                tracked.head_yaw = head;
                Event::Object
            }
            0x1b => {
                let (passenger, vehicle, leash) = entity::attach(payload)?;
                if leash || Some(passenger) != self.local_id || self.vehicle == vehicle {
                    return Ok(Event::Unsupported(id));
                }
                if vehicle == self.local_id {
                    return Err(Error::Phase);
                }
                self.vehicle = vehicle;
                Event::Riding
            }
            0x1c => {
                let (key, flags) = actor::update(payload)?;
                let Some(tracked) = self.objects.get_mut(&key) else {
                    return Ok(Event::Unsupported(id));
                };
                if let Some(next) = flags {
                    self.objects_dirty |= next != tracked.flags;
                    tracked.flags = next;
                }
                Event::Object
            }
            0x21 => {
                self.view
                    .apply(self.sequence, &column::decode(payload, sky)?)?;
                Event::Terrain
            }
            0x26 => {
                let batch = column::decode_bulk(payload, sky)?;
                self.view.apply_columns(self.sequence, &batch)?;
                Event::Terrain
            }
            0x22 => {
                self.view.change(self.sequence, &changes::multi(payload)?)?;
                Event::Terrain
            }
            0x23 => {
                self.view
                    .change(self.sequence, &[changes::single(payload)?])?;
                Event::Terrain
            }
            0x27 => {
                let mut explosion = changes::explosion(payload)?;
                // The affected area can cross the edge of the supplied world.
                // Remove only cells in full columns, without allocating air
                // sections or inventing information for an unseen neighbor.
                explosion.changes.retain(|change| {
                    let [x, _, z] = change.position;
                    self.view.biome(x, z).is_some()
                });
                self.view.change(self.sequence, &explosion.changes)?;
                if explosion.motion == [0.; 3] {
                    Event::Terrain
                } else {
                    self.displaced = true;
                    Event::Impulse
                }
            }
            0x2b => match pose::mode_change(payload)? {
                Some(mode) => {
                    self.game_mode = Some(mode);
                    Event::GameMode
                }
                None => match kestrel_protocol::weather::decode(payload)? {
                    Some(update) => {
                        self.sky.weather.apply(update);
                        Event::Weather
                    }
                    None => Event::Unsupported(id),
                },
            },
            0x2d => {
                self.inventory.forget_wire(self.sequence);
                // A malformed open cannot be matched reliably with a close.
                // Keep use disabled for this life without interpreting its UI.
                if self.inventory.container != Container::Unknown {
                    self.inventory.container =
                        inventory::open_window(payload).map_or(Container::Unknown, Container::Open);
                }
                Event::Unsupported(id)
            }
            0x2e => {
                self.inventory.forget_wire(self.sequence);
                if let [window] = payload
                    && self.inventory.container == Container::Open(*window)
                {
                    self.inventory.container = Container::Player;
                }
                Event::Unsupported(id)
            }
            0x2f => {
                let Some((index, stack)) = inventory::set_wire(payload)? else {
                    self.inventory.forget_wire(self.sequence);
                    return Ok(Event::Unsupported(id));
                };
                if self
                    .selected_slot()
                    .is_some_and(|slot| HOTBAR_START + usize::from(slot) == index)
                {
                    self.inventory.held_revision = self.sequence;
                }
                self.inventory.replace(index, stack);
                Event::Inventory
            }
            0x30 => {
                let Some(slots) = inventory::window_wire(payload)? else {
                    self.inventory.forget_wire(self.sequence);
                    return Ok(Event::Unsupported(id));
                };
                self.inventory.held_revision = self.sequence;
                for (index, stack) in slots.into_iter().enumerate() {
                    self.inventory.replace(index, stack);
                }
                Event::Inventory
            }
            0x39 => {
                self.abilities = Some(abilities::decode(payload)?);
                Event::Abilities
            }
            0x43 => {
                self.camera_target = Some(entity::camera(payload)?);
                Event::Camera
            }
            0x46 => {
                self.framing = Framing::negotiated(payload)?;
                Event::Compression
            }
            0x48 => Event::PackDeclined,
            _ if id <= 0x49 => Event::Unsupported(id),
            _ => return Err(Error::Phase),
        };
        // Neither vehicle motion nor bed placement gives a reliable player
        // origin. Require a correction after the last restriction clears.
        if matches!(event, Event::Riding | Event::Sleeping) {
            self.displaced = true;
        }
        Ok(event)
    }

    // Mesh slots and cached object colors must agree for the entire epoch.
    fn bind(&mut self, scene: &Scene, mapping: Mapping) -> Result<(), Error> {
        self.check(scene)?;
        if self.mapping.is_some_and(|old| old != mapping) {
            return Err(Error::Phase);
        }
        self.mapping = Some(mapping);
        Ok(())
    }

    /// Present using a host-prepared pack. Reusing a table preserves animation
    /// and avoids re-upload. Slot bindings remain stable across pack changes.
    pub fn present(
        &mut self,
        scene: &mut Scene,
        queue: &wgpu::Queue,
        budget: usize,
        terrain: &crate::terrain::Terrain,
    ) -> Result<Progress, Error> {
        self.bind(scene, Mapping::Catalog)?;
        scene
            .set_materials(&self.view.epoch, queue, terrain.materials.clone())
            .map_err(Error::Presentation)?;
        self.publish_mapped(
            scene,
            budget,
            |state| terrain.slot(state),
            terrain.palette(),
        )
    }

    /// Low-level fixture path. Keep the same mapping and palette throughout
    /// the epoch. Switching to or from `present` requires a new scene epoch.
    pub fn publish(
        &mut self,
        scene: &mut Scene,
        budget: usize,
        material: impl Fn(u16) -> Option<u8>,
        palette: &kestrel_scene::Palette,
    ) -> Result<Progress, Error> {
        self.bind(scene, Mapping::Custom)?;
        self.publish_mapped(scene, budget, material, palette)
    }

    fn publish_mapped(
        &mut self,
        scene: &mut Scene,
        budget: usize,
        material: impl Fn(u16) -> Option<u8>,
        palette: &kestrel_scene::Palette,
    ) -> Result<Progress, Error> {
        if budget > 0 {
            let focus = self
                .pose
                .map(|pose| pose.feet.map(|v| (v / 16.).floor() as i32));
            self.view.dirty.focus(focus);
        }
        let mut progress = self.view.publish(scene, budget, &material)?;
        if self.objects_dirty {
            let mut batch = Vec::new();
            let mut actors = Vec::new();
            for tracked in self.objects.values() {
                if let Some(actor) = tracked.actor() {
                    actors.push(actor);
                    continue;
                }
                if tracked.hidden() {
                    continue;
                }
                let object = &tracked.object;
                // <https://c4k3.github.io/wiki.vg/Object_Data.html#Falling_Block_.28id_70.29>
                if tracked.form != Form::Object
                    || object.kind != 70
                    || !(1..=65535).contains(&object.data)
                    || object.data & 4095 == 0
                {
                    progress.unsupported_objects += 1;
                    continue;
                }
                let state = (object.data as u16).rotate_left(4);
                let color = match material(state) {
                    Some(slot @ 1..=254) => palette[usize::from(slot)],
                    _ => {
                        progress.unmapped_objects += 1;
                        palette[255]
                    }
                };
                batch.push(FallingBlock {
                    position: object.position,
                    color,
                });
            }
            scene
                .moving_instances(&self.view.epoch, self.sequence, &batch, &actors)
                .map_err(Error::Presentation)?;
            self.entity_revision = Some(self.sequence);
            self.objects_dirty = false;
        }
        Ok(progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Terrain;
    use kestrel_studio::capture::{FORMAT, Offscreen};

    #[test]
    fn use_item_limits_each_encoded_slot_and_clears_stale_bytes() {
        fn slot(size: usize) -> Vec<u8> {
            // Set slot 44 with a named compound containing one byte array.
            let mut bytes = vec![0, 0, 44, 1, 11, 1, 0, 5, 10, 0, 0, 7, 0, 1, b'x'];
            let len = size - (bytes.len() - 3) - 4 - 1;
            bytes.extend((len as i32).to_be_bytes());
            bytes.resize(3 + size, 0);
            bytes
        }
        let replace = |inventory: &mut Inventory, bytes: &[u8]| {
            let (index, wire) = inventory::set_wire(bytes).unwrap().unwrap();
            inventory.replace(index, wire);
        };
        let mut inventory = Inventory::default();
        let limit = slot(MAX_HELD_BYTES);
        replace(&mut inventory, &limit);
        assert!(inventory.selected_wire().is_none());
        inventory.selected = Some(8);
        let expected = inventory.slots[44];
        assert_eq!(inventory.selected_wire().unwrap().bytes(), &limit[3..]);
        replace(&mut inventory, &slot(MAX_HELD_BYTES + 1));
        assert_eq!(inventory.slots[44], expected);
        assert!(inventory.hand().is_none());
        for replacement in [
            &[0, 0, 44, 255, 255][..],
            &[0, 0, 44, 0, 0, 1, 0, 5, 0],
            &[0, 0, 44, 1, 11, 0, 0, 5, 0],
            &[0, 0, 44, 1, 11, 255, 0, 5, 0],
        ] {
            replace(&mut inventory, &limit);
            replace(&mut inventory, replacement);
            assert!(inventory.selected_wire().is_none());
            assert_eq!(
                inventory.hand().is_some(),
                inventory.slots[44] == Slot::Empty
            );
        }
    }

    fn positioned(scene: &mut Scene) -> (Session, Vec<u8>) {
        let mut session = Session::new(scene, Framing::default());
        // Join with one supported block under the player.
        let mut start = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0".to_vec();
        start.extend([0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 16]);
        start.resize(start.len() + 12_288 + 256 - 1, 0);
        let mut correction = vec![34, 8];
        for coordinate in [0.5_f64, 1., 0.5] {
            correction.extend(coordinate.to_be_bytes());
        }
        correction.extend([0; 9]);
        start.extend(&correction);
        let mut wire = start.as_slice();
        while !wire.is_empty() {
            session.receive(scene, &mut wire).unwrap();
        }
        (session, correction)
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_use_block_pins_submitted_wall_and_requires_proven_hand_after_close() {
        let gpu = Offscreen::rgba8(true).unwrap();
        let terrain = Terrain::load(None, &[]).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, *terrain.palette());
        let (mut session, _) = positioned(&mut scene);
        let camera = session.camera(1.5, 1., 128.).unwrap();
        let aim = |s: &Session| s.secondary_aim(camera, s.pose().unwrap());
        let receive = |s: &mut Session, scene: &mut Scene, mut frame: &[u8]| {
            s.receive(scene, &mut frame).unwrap();
            assert!(frame.is_empty());
        };
        let empty = [6, 0x2f, 0, 0, 36, 255, 255];
        let wall = [10, 0x23, 0, 0, 0, 0, 8, 0, 0, 3, 16];
        receive(&mut session, &mut scene, &[2, 9, 0]);
        session
            .present(&mut scene, gpu.queue(), 32, &terrain)
            .unwrap();
        assert!(aim(&session).is_none());
        receive(&mut session, &mut scene, &empty);
        assert!(aim(&session).is_none()); // Empty hand in air.
        receive(&mut session, &mut scene, &wall);
        assert!(aim(&session).is_none()); // Pending presentation.
        session
            .present(&mut scene, gpu.queue(), 32, &terrain)
            .unwrap();
        let target = aim(&session).unwrap();
        assert_eq!(target.hit.unwrap().position, [0, 2, 3]);
        assert_eq!(
            &session.use_block_request(target).unwrap()[11..13],
            &[255, 255]
        );
        receive(&mut session, &mut scene, &empty);
        assert_eq!(session.use_block_request(target), Err(Error::Phase));
        receive(
            &mut session,
            &mut scene,
            b"\x24\x2d\x01\x0fminecraft:chest\x10{\"text\":\"Chest\"}\x1b",
        );
        receive(&mut session, &mut scene, &empty);
        receive(&mut session, &mut scene, &[2, 0x2e, 1]);
        assert_eq!(session.inventory()[36], Slot::Empty);
        assert!(aim(&session).is_none());
        let tagged = [13, 0x2f, 0, 0, 36, 1, 11, 1, 0, 5, 10, 0, 0, 0];
        receive(&mut session, &mut scene, &tagged);
        let target = aim(&session).unwrap();
        assert_eq!(
            &session.use_block_request(target).unwrap()[11..20],
            &tagged[5..]
        );
        receive(&mut session, &mut scene, &wall);
        assert!(!session.secondary_valid(target));
        // Even the conservative two-block envelope of the first mob is
        // entirely behind the wall. Only the second one obstructs it.
        for (id, z, visible) in [(9, 192, true), (10, 48, false)] {
            let mut mob = vec![25, 0x0f, id, 93];
            for coordinate in [16_i32, 32, z] {
                mob.extend(coordinate.to_be_bytes());
            }
            mob.extend([0; 9]);
            mob.push(127);
            receive(&mut session, &mut scene, &mob);
            session
                .present(&mut scene, gpu.queue(), 32, &terrain)
                .unwrap();
            assert_eq!(aim(&session).is_some(), visible);
        }
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_use_item_requires_matching_close_then_fresh_player_slot() {
        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
        let (mut session, _) = positioned(&mut scene);
        let mut receive = |s: &mut Session, mut packet: &[u8]| {
            s.receive(&mut scene, &mut packet).unwrap();
            assert!(packet.is_empty());
        };
        let held = [10, 0x2f, 0, 0, 36, 1, 11, 1, 0, 5, 0];
        let mut snapshot = vec![98, 0x30, 0, 0, 45];
        snapshot.extend([255; 36 * 2]);
        snapshot.extend(&held[5..]);
        snapshot.extend([255; 8 * 2]);
        receive(&mut session, &[2, 9, 0]);
        receive(&mut session, &held);
        let initial = session.held_revision();
        receive(&mut session, &[6, 0x2f, 0, 0, 37, 255, 255]);
        assert_eq!(session.held_revision(), initial);
        receive(&mut session, &held);
        assert!(session.held_revision() > initial);
        let repeated = session.held_revision();
        receive(&mut session, &snapshot);
        assert!(session.held_revision() > repeated);
        let first = session.usable_item().unwrap();

        receive(
            &mut session,
            b"\x24\x2d\x01\x0fminecraft:chest\x10{\"text\":\"Chest\"}\x1b",
        );
        assert_eq!(session.usable_item(), None);
        receive(&mut session, &held);
        assert_eq!(session.usable_item(), None);
        receive(&mut session, &[2, 0x2e, 2]);
        receive(&mut session, &snapshot);
        assert_eq!(session.usable_item(), None);
        receive(&mut session, &[2, 0x2e, 1]);
        assert_eq!(session.usable_item(), None);
        receive(&mut session, &snapshot);
        assert_eq!(session.usable_item(), Some(first));

        receive(&mut session, &[2, 0x2d, 1]);
        receive(&mut session, &[2, 0x2e, 1]);
        receive(&mut session, &held);
        assert_eq!(session.hotbar()[0], Some(first));
        assert_eq!(session.usable_item(), None);
        receive(&mut session, b"\x0c\x07\0\0\0\0\x01\0\x04flat");
        assert!(session.inventory.container == Container::Player);
        assert!(
            session
                .inventory
                .hotbar_wire
                .iter()
                .all(|slot| matches!(slot, HandSlot::Unavailable))
        );
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_use_item_forgets_unmapped_containers_and_releases_after_control_loss() {
        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
        let (mut session, _) = positioned(&mut scene);
        let held = [13, 0x2f, 0, 0, 36, 1, 11, 1, 0, 5, 10, 0, 0, 0];
        session.receive(&mut scene, &mut &[2, 9, 0][..]).unwrap();
        assert_eq!(session.use_item_request(), Err(Error::Phase));
        for mut invalidate in [
            &[6, 0x2f, 1, 0, 36, 255, 255][..],
            &[6, 0x30, 1, 0, 1, 255, 255],
            &[6, 0x2f, 255, 255, 255, 255, 255],
            &[2, 0x2e, 1],
        ] {
            session.receive(&mut scene, &mut held.as_slice()).unwrap();
            let summary = session.usable_item().unwrap();
            assert_eq!(&session.use_item_request().unwrap()[11..20], &held[5..]);
            session.receive(&mut scene, &mut invalidate).unwrap();
            assert_eq!(session.hotbar()[0], Some(summary));
            assert_eq!(session.usable_item(), None);
            assert_eq!(session.use_item_request(), Err(Error::Phase));
        }
        session.receive(&mut scene, &mut held.as_slice()).unwrap();
        session.receive(&mut scene, &mut &[2, 0x43, 2][..]).unwrap();
        assert_eq!(session.readiness(), Readiness::Unsupported);
        assert_eq!(session.use_item_request(), Err(Error::Phase));
        assert!(session.release_item_request().is_ok());
        session.close(&mut scene).unwrap();
        assert!(session.inventory.selected_wire().is_none());
        assert_eq!(session.release_item_request(), Err(Error::Phase));
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_primary_target_expires_on_reuse_even_with_identical_geometry() {
        let gpu = Offscreen::rgba8(true).unwrap();
        let terrain = Terrain::load(None, &[]).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, *terrain.palette());
        let (mut session, correction) = positioned(&mut scene);
        let present = |s: &mut Session, scene: &mut Scene| {
            s.present(scene, gpu.queue(), 32, &terrain).unwrap();
        };
        // A sheep stands two blocks ahead.
        let mut sheep = vec![25, 0x0f, 9, 91];
        for coordinate in [16_i32, 32, 80] {
            sheep.extend(coordinate.to_be_bytes());
        }
        sheep.extend([0; 9]);
        sheep.push(127);
        session.receive(&mut scene, &mut sheep.as_slice()).unwrap();
        let camera = session.camera(0.82, 1., 128.).unwrap();
        assert!(session.primary_target(camera).is_none());
        present(&mut session, &mut scene);
        let first = session.primary_target(camera).unwrap();
        assert_eq!(session.attack_request(first).unwrap(), [3, 2, 9, 1]);

        let mut replace = vec![3, 0x13, 1, 9];
        replace.extend(&sheep);
        let mut wire = replace.as_slice();
        for _ in 0..2 {
            assert_eq!(session.receive(&mut scene, &mut wire), Ok(Event::Object));
            assert!(!session.primary_valid(first));
        }
        present(&mut session, &mut scene);
        assert_eq!(session.attack_request(first), Err(Error::Phase));
        let second = session.primary_target(camera).unwrap();
        assert!(session.primary_valid(second));
        session
            .receive(&mut scene, &mut correction.as_slice())
            .unwrap();
        assert!(!session.primary_valid(second));

        let mut hidden = &[5, 0x1c, 9, 0, 0x20, 127][..];
        session.receive(&mut scene, &mut hidden).unwrap();
        present(&mut session, &mut scene);
        assert!(session.primary_target(camera).is_none());

        // A nearby mob with no displayed model cannot become the target.
        sheep[2] = 10;
        sheep[3] = 93;
        session.receive(&mut scene, &mut sheep.as_slice()).unwrap();
        present(&mut session, &mut scene);
        assert!(session.primary_target(camera).is_none());
    }
}
