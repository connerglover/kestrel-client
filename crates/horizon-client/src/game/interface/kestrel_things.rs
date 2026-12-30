//! What Kestrel's plugins change about the creatures and things in the world: which ones show,
//! how large they are, what is written above them, and the places the player marked.
use super::{
    Game, Vertex,
    kestrel_changes::{change, has, on},
    names::{NAME_TAG_UNIT, NameTag},
};
use horizon_client::{
    entities::ItemEntity,
    gizmos::{BLUE, Gizmos, RED},
    hud::{GuiScale, HudBatch},
    join_seq::JoinSeq,
    projectiles::ProjectileKind,
    text::Text,
};
use kestrel_seam as seam;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    sync::RwLock,
    time::Instant,
};

// Bits of `hide_things`, as in `Extras.java`.
pub(in crate::game) const STUCK: i32 = 1;
const ARROWS: i32 = 2;
const STANDS: i32 = 4;
const FRAMES: i32 = 8;
pub(in crate::game) const SKULLS: i32 = 16;
const PAINTINGS: i32 = 32;
pub(in crate::game) const DUST: i32 = 64;
pub(in crate::game) const SWIRLS: i32 = 128;

/// What isn't drawn in this frame, by its number and by when it came. Several threads draw.
static LEFT: RwLock<Option<(HashSet<u32>, HashSet<JoinSeq>)>> = RwLock::new(None);

pub(in crate::game) fn hides(bit: i32) -> bool {
    has("hide_things", bit)
}
pub(in crate::game) fn left_out(id: u32) -> bool {
    LEFT.read().is_ok_and(|l| l.as_ref().is_some_and(|l| l.0.contains(&id)))
}
pub(super) fn unseen(join: JoinSeq) -> bool {
    LEFT.read().is_ok_and(|l| l.as_ref().is_some_and(|l| l.1.contains(&join)))
}

/// A place with a label or a beam of light.
pub(super) struct Flag {
    pub at: [f64; 3],
    pub name: String,
    pub color: u32,
    pub beam: bool,
    /// The player marked it, so it also says how far it is.
    pub own: bool,
}

/// Names of players that the player doesn't want to see.
#[derive(Default)]
struct Names {
    how: i32,
    own: String,
    /// Every one seen so far, so that messages of players who left stay hidden.
    seen: HashSet<String>,
    looked: Option<Instant>,
}
thread_local! {
    static NAMES: RefCell<Names> = RefCell::default();
    static SHADOWS: Cell<bool> = const { Cell::new(false) };
}
impl Names {
    // shortcut: a name that a server splits into several colors stays, until someone misses it.
    fn hide(&self, text: &str) -> Option<String> {
        let letter = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut all = String::new();
        let mut any = false;
        let mut rest = text;
        while !rest.is_empty() {
            let end = rest.find(|c| !letter(c)).unwrap_or(rest.len());
            let word = &rest[..end];
            let other = if !(3..=16).contains(&end) {
                None
            } else if word.eq_ignore_ascii_case(&self.own) {
                Some("You")
            } else {
                (self.how > 1 && self.seen.contains(word)).then_some("Player")
            };
            any |= other.is_some();
            all += other.unwrap_or(word);
            let mut after = rest[end..].chars();
            all.extend(after.next());
            rest = after.as_str();
        }
        any.then_some(all)
    }
}
/// The text without names, if the player hides them and one is in it.
pub(super) fn nameless(text: &str) -> Option<String> {
    NAMES.with_borrow(|n| (n.how > 0).then(|| n.hide(text)).flatten())
}
fn hide_names(text: &mut Text) {
    if text.spans.iter().all(|s| nameless(&s.text).is_none()) {
        return;
    }
    let spans = text.spans.iter().cloned().map(|mut s| {
        s.text = nameless(&s.text).unwrap_or(s.text);
        s
    });
    *text = Text::from_spans(spans.collect());
}

/// How opaque the game draws what is behind a name.
pub(super) fn name_back() -> u32 {
    change("name_back").map_or(0x3F, |n| (n * 255.) as u32) << 24
}
pub(super) fn name_unit() -> f32 {
    NAME_TAG_UNIT * change("name_size").unwrap_or(1.)
}
pub(super) fn name_shadow() -> bool {
    SHADOWS.get()
}

/// A dropped item that lies there or faces the player. Its turn comes before the item's own
/// thickness is known, so the drawing asks for all of it at once.
pub(super) struct Drop {
    pub size: f32,
    pub style: i32,
}
pub(super) fn drop() -> Option<Drop> {
    let size = change("drop_size").unwrap_or(1.);
    let style = change("drop_style").unwrap_or(0.).round() as i32;
    ((size, style) != (1., 0)).then_some(Drop { size, style })
}
impl Drop {
    /// From the item's own middle, which reaches from `lo` to `hi`, to where it is.
    pub fn pose(
        &self,
        item: &ItemEntity,
        pos: glam::Vec3,
        [lo, hi]: [glam::Vec3; 2],
        age: f32,
        face: glam::Quat,
    ) -> glam::Mat4 {
        use glam::{Mat4, Quat, Vec3};
        let middle = (lo + hi) / 2.;
        let half = (hi - lo) / 2. * self.size;
        // Blocks are about as thick as they are wide.
        let solid = half.z > half.x * 0.4;
        let spin = Quat::from_rotation_y(age / 20. + item.bob_offset);
        let bob = (age / 10. + item.bob_offset).sin() * 0.1 + 0.1;
        let hover = bob + half.y + 0.0625;
        let (up, turn) = match self.style {
            1 if !item.on_ground => (
                half.y,
                Quat::from_rotation_y(item.bob_offset) * Quat::from_rotation_x(age * 0.314),
            ),
            1 if solid => (half.y, Quat::from_rotation_y(item.bob_offset)),
            1 => (
                half.z + 0.005,
                Quat::from_rotation_y(item.bob_offset)
                    * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            2 if !solid => (hover, face),
            _ => (hover, spin),
        };
        Mat4::from_scale_rotation_translation(
            Vec3::splat(self.size),
            turn,
            pos + Vec3::new(0., up, 0.),
        ) * Mat4::from_translation(-middle)
    }
}

impl Game<'_> {
    /// With every frame, before anything of the world is drawn.
    pub(super) fn kestrel_leaves_out(&mut self) {
        SHADOWS.set(on("name_shadow"));
        let [r, g, b] = [16, 8, 0].map(|by| (change("hurt_players").unwrap_or(0.) as u32) >> by & 255);
        let left = 1. - change("hurt_strength").unwrap_or(0.3);
        seam::shared::HURT_PLAYERS.set(match change("hurt_players") {
            Some(_) => u32::from_le_bytes([r as u8, g as u8, b as u8, (left * 255.) as u8]).max(1),
            None => 0,
        });
        seam::shared::CREATURES.put(change("creature_size").unwrap_or(1.));
        seam::shared::CAPES.put(change("cape_wave").unwrap_or(0.));
        let faint = change("mount_strength").filter(|n| *n < 1. && self.camera_type.is_first_person());
        seam::shared::MOUNT.set(faint.and(self.riding).unwrap_or(u32::MAX));
        seam::shared::FAINT.put(faint.unwrap_or(1.));
        self.kestrel_names();
        let left = self.kestrel_leaves();
        if let Ok(mut l) = LEFT.write() {
            *l = left;
        }
    }
    fn kestrel_names(&self) {
        let how = change("hide_names").unwrap_or(0.) as i32;
        NAMES.with_borrow_mut(|n| {
            n.how = how;
            let looked = n.looked.is_some_and(|l| l.elapsed().as_millis() < 500);
            if how == 0 || looked {
                return;
            }
            n.looked = Some(Instant::now());
            n.own = self.own_profile_name();
            if let Some(r) = &self.remote {
                let names = r.tab_players.values().map(|p| &p.name);
                // Servers list figures of their own under empty and strange names.
                n.seen.extend(names.filter(|n| n.len() >= 3).cloned());
            }
        });
    }
    /// What a plugin leaves out: kinds of things, one's own shots just after they left, and
    /// whatever is too far away.
    fn kestrel_leaves(&mut self) -> Option<(HashSet<u32>, HashSet<JoinSeq>)> {
        let far = ["far_players", "far_creatures", "far_things"].map(|n| {
            let most = change(n).filter(|n| *n > 0.).map_or(f64::MAX, f64::from);
            most * most
        });
        let early = on("hide_early");
        let sky = super::kestrel_skyblock::hidden();
        if !early && far == [f64::MAX; 3] && change("hide_things").is_none_or(|n| n == 0.) && sky.is_none() {
            return None;
        }
        let sky = sky.unwrap_or_default();
        let eye = self.camera_view(1.)?.0;
        let mut ids = HashSet::new();
        let mut joins = HashSet::new();
        let away = |x: f64, y: f64, z: f64| {
            eye.distance_squared(glam::DVec3::new(x, y, z))
        };
        let mut look = |id: u32, join: JoinSeq, hidden: bool| {
            if (hidden || sky.contains(&id)) && Some(id) != self.riding {
                joins.insert(join);
                if id != 0 {
                    ids.insert(id);
                }
            }
        };
        for m in self.mobs.iter() {
            let player = &*m.kind.id == "minecraft:player";
            let far = far[usize::from(!player)];
            look(m.id, m.join, away(m.position.x, m.position.y, m.position.z) > far);
        }
        for a in self.armor_stands.iter() {
            // Servers write with stands that can't be seen themselves.
            let hidden = hides(STANDS) && !(a.invisible && a.custom_name.is_some())
                || away(a.position.x, a.position.y, a.position.z) > far[1];
            look(a.id, a.join, hidden);
        }
        for p in self.creatures.projectiles.iter() {
            let at = away(p.position.x, p.position.y, p.position.z);
            let arrow = matches!(p.kind, ProjectileKind::Arrow { .. });
            let hidden = arrow && p.stuck && hides(ARROWS) || early && p.age < 2 && at < 25.;
            look(p.id, p.join, hidden || at > far[2]);
        }
        for t in self.tridents.iter() {
            let at = away(t.position.x, t.position.y, t.position.z);
            let hidden = t.in_ground && hides(ARROWS) || early && t.age < 2 && at < 25.;
            look(t.id, t.join, hidden || at > far[2]);
        }
        for f in self.item_frames.iter() {
            let [x, y, z] = f.pos.map(|n| f64::from(n) + 0.5);
            look(f.id, f.join, hides(FRAMES) || away(x, y, z) > far[2]);
        }
        for p in self.paintings.iter() {
            let [x, y, z] = p.pos.map(|n| f64::from(n) + 0.5);
            look(p.id, p.join, hides(PAINTINGS) || away(x, y, z) > far[2]);
        }
        macro_rules! rest {
            ($($list:expr),*) => {$(
                for t in $list.iter() {
                    look(t.id, t.join, away(t.position.x, t.position.y, t.position.z) > far[2]);
                }
            )*};
        }
        if far[2] < f64::MAX || !sky.is_empty() {
            rest!(self.dropped, self.orbs, self.tnts, self.boats, self.carts, self.rockets, self.falling);
        }
        Some((ids, joins))
    }

    /// The names above everything, once the game has collected them.
    pub(super) fn kestrel_tags(&self, tags: &mut Vec<NameTag>, camera: glam::DVec3, alpha: f64) {
        if !seam::on() {
            return;
        }
        if on("name_hud") && self.ui.hide_gui {
            tags.clear();
            return;
        }
        if change("hide_names").is_some_and(|n| n > 0.) {
            let lines = tags.iter_mut().flat_map(|t| &mut t.lines);
            lines.for_each(|l| hide_names(&mut l.0));
        }
        if !on("tnt_timer") {
            return;
        }
        for t in self.tnts.iter() {
            let at = super::entity_culling::at(t.previous)
                .lerp(super::entity_culling::at(t.position), alpha);
            if at.distance_squared(camera) > 64. * 64. {
                continue;
            }
            let left = t.fuse.max(0) as f32 / 20.;
            let color = match left {
                n if n > 2. => 0x55ff55,
                n if n > 1. => 0xffff55,
                _ => 0xff5555,
            };
            let text = Text::colored(format!("{left:.1}"), color);
            let [x, y, z] = at.to_array().map(|n| n.floor() as i32);
            tags.push(NameTag {
                at: at + glam::DVec3::Y * 1.48,
                lines: vec![(text, 0.)],
                light: self.world.light(x, y + 1, z),
                discrete: false,
                marks: Default::default(),
                faded_alpha: None,
                exact_light: false,
            });
        }
    }

    /// A beam and a label for each place the player marked. The label is as large on the screen
    /// however far away it is.
    pub(super) fn kestrel_marks(
        &mut self,
        camera: glam::DVec3,
        solid: &mut Vec<Vertex>,
        out: &mut Vec<Vertex>,
    ) {
        self.kestrel_bird(camera, solid);
        let mut marks = Vec::new();
        if on("marks") && !self.ui.hide_gui {
            let color = change("marks_color").unwrap_or(16765562.) as u32;
            let own = |(at, name)| Flag { at, name, color, beam: on("marks_beam"), own: true };
            marks.extend(seam::answer(|a| a.marks.clone()).into_iter().map(own));
        }
        self.kestrel_flags(&mut marks);
        let sides = self.kestrel_sides();
        if marks.is_empty() && sides.is_empty() {
            return;
        }
        let most = change("marks_far").filter(|n| *n > 0.).map_or(f64::MAX, f64::from);
        let size = f64::from(change("marks_size").unwrap_or(1.));
        // Farther ones are drawn at this distance, in the same direction and size.
        let end = f64::from(self.settings.render_distance * 12).max(24.);
        let top = f64::from(self.world.bottom_y() + self.world.layout().height());
        let (right, up, _) = self.name_tag_camera_basis();
        let white = horizon_client::gfx::lightning::white_uv(&self.gui.atlas.font.white());
        let mut patches = Vec::new();
        let mut far_first = marks;
        far_first.sort_by(|a, b| {
            let far = |m: &Flag| camera.distance_squared(m.at.into());
            far(b).total_cmp(&far(a))
        });
        for (corners, color) in sides {
            out.extend(corners.map(|at| Vertex {
                pos: (glam::DVec3::from(at) - camera).as_vec3().to_array(),
                uv: white,
                layer: 2,
                color,
                light: 0,
                normal: [0; 4],
                glint_uv: [0.; 2],
            }));
        }
        for Flag { at, name, color, beam, own } in far_first {
            let [_, r, g, b] = color.to_be_bytes();
            let base = glam::DVec3::from(at) - camera;
            // The player's own stand on the ground, and those of plugins are where they say.
            let to = base + glam::DVec3::Y * if own { 1.5 } else { 0. };
            let far = to.length();
            if own && far > most {
                continue;
            }
            if beam {
                let flat = base.x.hypot(base.z);
                let near = if flat > end { end / flat } else { 1. };
                let wide = (flat * near * 0.004).max(0.12);
                let side = if flat == 0. {
                    glam::DVec3::X * wide
                } else {
                    glam::DVec3::new(-base.z, 0., base.x) / flat * wide
                };
                let low = base * near;
                let high = glam::DVec3::new(low.x, (top - camera.y) * near, low.z);
                let corners = [(low - side, 140), (low + side, 140), (high + side, 0), (high - side, 0)];
                out.extend(corners.map(|(at, a)| Vertex {
                    pos: at.as_vec3().to_array(),
                    uv: white,
                    layer: 2,
                    color: u32::from_le_bytes([r, g, b, a]),
                    light: 0,
                    normal: [0; 4],
                    glint_uv: [0.; 2],
                }));
            }
            if !own && beam {
                continue;
            }
            let near = if far > end { end / far } else { 1. };
            // Kestrel's renderer needs a distance for letters, and what has one can be hidden.
            // So there they are right in front of the eye, just as large.
            let close = if seam::world() {
                1. / (far * near).max(0.01)
            } else {
                1.
            };
            let origin = to * near * close;
            let unit = (far * near).max(4.) * 0.0032 * size * close;
            let blocks = if far < 1000. {
                format!("{far:.0} m")
            } else {
                format!("{:.1} km", far / 1000.)
            };
            let mut lines = vec![(Text::literal(name), -10., !0)];
            if own {
                lines.push((Text::literal(blocks), 1., 0xffc8_d0e0));
            }
            // A label of one line is as high as its line.
            let low = if own { 11. } else { 0. };
            let atlas = &self.gui.atlas;
            let mut batch = HudBatch::new([1, 1], GuiScale { requested: 1, unicode: false });
            let wide = lines.iter().map(|l| atlas.font.width_text(&l.0)).fold(0., f32::max);
            let half = (wide / 2.).ceil() + 3.;
            let color = |a, r, g, b| horizon_client::hud::rgba(r, g, b, a);
            batch.fill(atlas, -half, -12., half * 2., low + 12., color(153, 13, 18, 31));
            batch.fill(atlas, -half, low, half * 2., 1., color(255, r, g, b));
            let mut quads = std::mem::take(&mut batch.vertices);
            for (text, y, color) in &lines {
                batch.name_tag(atlas, text, *y, *color, 0);
                quads.append(&mut batch.vertices);
            }
            for (i, quad) in quads.as_chunks::<6>().0.iter().enumerate() {
                for mut v in [quad[5], quad[2], quad[1], quad[0]] {
                    let [x, y] = v.pos.map(f64::from);
                    let at = origin + (right * x - up * y) * unit;
                    if !seam::world() {
                        out.push(v.world_text_vertex(at.as_vec3().to_array(), 2, 0));
                        continue;
                    }
                    // White as in `name_tag_quads`. The boxes behind let a little through, or
                    // together they would count as solid.
                    let alpha = if i < 2 { 0xa000_0000 } else { 0xfa00_0000 };
                    v.color = v.color & 0xff_ffff | alpha;
                    let at = if i < 2 { at * 1.002 } else { at };
                    solid.push(v.world_text_vertex(at.as_vec3().to_array(), 0, 0xff));
                }
            }
            patches.append(&mut batch.patches);
        }
        self.map_patches.extend(patches);
    }

    /// The boxes around creatures the way the player set them. False leaves them to the game.
    pub(super) fn kestrel_boxes(&self, alpha: f32, g: &mut Gizmos) -> bool {
        let Some(parts) = change("hitbox_parts").map(|n| n as i32) else {
            return false;
        };
        let players: HashSet<u32> = self
            .mobs
            .iter()
            .filter(|m| &*m.kind.id == "minecraft:player")
            .map(|m| m.id)
            .collect();
        let items: HashSet<u32> = self.dropped.iter().map(|i| i.id).collect();
        let color = 0xff00_0000 | change("hitbox_color").unwrap_or(16777215.) as u32;
        let width = change("hitbox_width").unwrap_or(2.);
        self.for_each_debug_hitbox(alpha, |id, _, _, shape| {
            // The player has no number of their own in a world of this computer.
            let own = shape.living && self.own(id);
            let kind = match () {
                _ if own || players.contains(&id) => 1,
                _ if shape.living => 2,
                _ if items.contains(&id) => 4,
                _ => 8,
            };
            if !has("hitbox_kinds", kind) || left_out(id) {
                return;
            }
            let [min, max] = shape.bounds;
            if parts & 1 != 0 {
                g.cuboid(min, max, color, width);
            }
            let [x, y, z] = shape.position;
            let eye = y + f64::from(shape.eye);
            if parts & 2 != 0 && shape.living {
                g.cuboid([min[0], eye - 0.01, min[2]], [max[0], eye + 0.01, max[2]], RED, width);
            }
            if parts & 4 != 0 {
                let [dx, dy, dz] = horizon_client::gizmos::view_vector(shape.view.0, shape.view.1);
                g.line([x, eye, z], [x + dx * 2., eye + dy * 2., z + dz * 2.], BLUE, width);
            }
        });
        true
    }
    pub(super) fn own(&self, id: u32) -> bool {
        id == super::wire_entity_id_to_u32(self.own_entity_id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_hidden_as_whole_words() {
        let mut names = Names {
            how: 1,
            own: "Wren".into(),
            ..Names::default()
        };
        names.seen.insert("Robin_1".into());
        assert_eq!(names.hide("<wren> hi Wrens").as_deref(), Some("<You> hi Wrens"));
        assert_eq!(names.hide("Robin_1 joined"), None);
        names.how = 2;
        assert_eq!(names.hide("Robin_1: \u{fc}Wren!").as_deref(), Some("Player: \u{fc}You!"));
    }
}
