//! Ancillary Play requests. Editor writes require a nearby matching target,
//! creative mode and operator status. No client-provided data is executed.
use super::*;
use ironleaf_model::BlockEntityRecord;
use multiplayer_packets::{
    ClientboundMultiplayer as C, ServerboundMultiplayer as S, StructureUpdateTypeWire as Update,
};

#[derive(Default)]
pub(super) struct Editors {
    carts: BTreeMap<[u8; 16], (String, bool)>,
    templates: BTreeMap<String, Vec<(BlockPos, VanillaBlockState)>>,
}

struct Compound(Vec<u8>);
impl Compound {
    fn new() -> Self {
        Self(vec![10])
    }
    fn header(&mut self, kind: u8, key: &str) {
        self.0.push(kind);
        self.0.extend((key.len() as u16).to_be_bytes());
        self.0.extend(key.as_bytes());
    }
    fn string(&mut self, key: &str, value: &str) -> Option<()> {
        if value.len() > 4096 {
            return None;
        }
        let data: Vec<_> = value.encode_utf16().collect();
        let mut buf = vec![0; 2 + data.len() * 3];
        let n = encode_prefixed_mutf8(
            &data,
            Mutf8Limits {
                maximum_utf16_units: 4096,
                maximum_bytes: 12288,
            },
            &mut buf,
        )
        .ok()?;
        self.header(8, key);
        self.0.extend_from_slice(&buf[..n]);
        Some(())
    }
    fn int(&mut self, key: &str, value: i32) {
        self.header(3, key);
        self.0.extend(value.to_be_bytes());
    }
    fn flag(&mut self, key: &str, value: bool) {
        self.header(1, key);
        self.0.push(value.into());
    }
    fn finish(mut self) -> Vec<u8> {
        self.0.push(0);
        self.0
    }
}

fn pos([x, y, z]: [i32; 3]) -> BlockPos {
    BlockPos { x, y, z }
}
fn offset(base: BlockPos, d: BlockPos) -> BlockPos {
    BlockPos {
        x: base.x + d.x,
        y: base.y + d.y,
        z: base.z + d.z,
    }
}

impl MultiplayerWorld {
    pub(super) fn handle_extra_play(&mut self, eid: i32, packet: S) {
        let Some(p) = self.players.get_mut(&eid) else {
            return;
        };
        let dim = p.dimension;
        match packet {
            S::ConfigurationAcknowledged => {
                // Only valid after StartConfiguration. This host never requests reconfiguration.
                self.disconnect_player(eid, "Unexpected configuration acknowledgement");
            }
            S::Pong { id } => {
                if p.pending_ping == Some(id) {
                    p.pending_ping = None;
                }
            }
            S::RecipeBookChangeSettings {
                book_type,
                open,
                filtering,
            } => {
                p.progress.settings[book_type as usize] = (open, filtering);
                let packet = p.progress.recipe_settings();
                self.send_packet(eid, packet);
            }
            S::RecipeBookSeenRecipe { recipe_id } => {
                if (0..RECIPE_INDEX.len() as i32).contains(&recipe_id) {
                    p.progress.recipes.insert(recipe_id);
                }
            }
            S::SeenAdvancements { tab } => {
                if tab.as_deref().is_none_or(|s| s == progress::ROOT) {
                    p.progress.tab = tab;
                }
                let tab = p.progress.tab.clone();
                self.send_packet(eid, C::SelectAdvancementsTab { tab });
            }
            S::BlockEntityTagQuery {
                transaction_id,
                pos: xyz,
            } => {
                let pos = pos(xyz);
                let tag = if p.op_level >= 2
                    && p.sent_chunks.contains(&ironleaf_world::chunk_position(pos))
                {
                    self.coordinator
                        .runtime()
                        .dim_runtime(dim)
                        .block_entities
                        .get(&pos)
                        .filter(|be| be.nbt_payload.len() <= 65_536)
                        .map(|be| be.nbt_payload.clone())
                } else {
                    None
                };
                self.send_packet(
                    eid,
                    C::TagQuery {
                        transaction_id,
                        tag,
                    },
                );
            }
            S::EntityTagQuery {
                transaction_id,
                entity_id,
            } => {
                let tag = if p.op_level >= 2 {
                    self.entity_tag(dim, entity_id)
                } else {
                    None
                };
                self.send_packet(
                    eid,
                    C::TagQuery {
                        transaction_id,
                        tag,
                    },
                );
            }
            S::CustomPayload { channel, data } if channel == "minecraft:brand" => {
                let mut r = Reader::new(&data);
                if let Ok(brand) = r.string_utf8(ironleaf_wire::primitive::StringLimits {
                    maximum_bytes: 256,
                    maximum_utf16_units: 128,
                }) && r.remaining().is_empty()
                    && !brand.chars().any(char::is_control)
                {
                    p.brand = Some(brand.into());
                }
            }
            S::SetCommandMinecart {
                entity_id,
                command,
                track_output,
            } => {
                if p.op_level >= 2
                    && p.instabuild
                    && !p.dead
                    && command.len() <= 4096
                    && let Some(cart) = self.coordinator.runtime().entity_snapshot(dim, entity_id)
                    && cart.type_id.name() == Some("command_block_minecart")
                    && cart
                        .position
                        .iter()
                        .zip(p.position)
                        .map(|(a, b)| (a - b).powi(2))
                        .sum::<f64>()
                        <= 64.
                    && (self.editors.carts.len() < 256
                        || self.editors.carts.contains_key(&cart.uuid))
                {
                    self.editors
                        .carts
                        .insert(cart.uuid, (command, track_output));
                }
            }
            S::SetCommandBlock { pos: xyz, .. }
            | S::SetJigsawBlock { pos: xyz, .. }
            | S::JigsawGenerate { pos: xyz, .. }
            | S::SetStructureBlock { pos: xyz, .. }
            | S::SetTestBlock { pos: xyz, .. }
            | S::TestInstanceBlockAction { pos: xyz, .. } => {
                let target = pos(xyz);
                if p.op_level >= 2
                    && p.instabuild
                    && !p.dead
                    && block_aabb_distance_sq(p.position, target) <= 64.
                    && self.edit_block(dim, target, packet).is_none()
                {
                    self.send_packet(
                        eid,
                        C::SystemChat {
                            content: NbtTextComponent::literal(
                                "Invalid or unsupported editor operation",
                            ),
                            overlay: false,
                        },
                    );
                }
            }
            // No outstanding cookie/pack requests, click registrations or debug feeds.
            S::CookieResponse { .. }
            | S::ResourcePack { .. }
            | S::CustomClickAction { .. }
            | S::DebugSubscriptionRequest { .. }
            | S::CustomPayload { .. } => {}
            _ => {}
        }
    }
    fn entity_tag(&self, dim: VanillaDimensionId, id: i32) -> Option<Vec<u8>> {
        let mut tag = Compound::new();
        let (uuid, position) = if let Some(p) = self.players.get(&id).filter(|p| p.dimension == dim)
        {
            tag.string("id", "minecraft:player")?;
            tag.header(5, "Health");
            tag.0.extend(p.health.to_be_bytes());
            (p.uuid, p.position)
        } else {
            let snap = self.coordinator.runtime().entity_snapshot(dim, id)?;
            tag.string("id", &format!("minecraft:{}", snap.type_id.name()?))?;
            if let Some((command, track)) = self.editors.carts.get(&snap.uuid) {
                tag.string("Command", command)?;
                tag.flag("TrackOutput", *track);
            }
            (snap.uuid, snap.position)
        };
        tag.header(11, "UUID");
        tag.0.extend(4i32.to_be_bytes());
        tag.0.extend(uuid);
        tag.header(9, "Pos");
        tag.0.push(6);
        tag.0.extend(3i32.to_be_bytes());
        for value in position {
            tag.0.extend(value.to_be_bytes());
        }
        Some(tag.finish())
    }

    fn edit_block(&mut self, dim: VanillaDimensionId, pos: BlockPos, packet: S) -> Option<()> {
        let rt = self.coordinator.runtime();
        let state = rt.get_block(dim, pos).ok()?;
        let name = vanilla_blocks::block_meta(vanilla_blocks::state_to_block(state)?)?.name;
        let records = &rt.dim_runtime(dim).block_entities;
        if records.len() >= 4096 && !records.contains_key(&pos) {
            return None;
        }
        let mut tag = Compound::new();
        let kind = match packet {
            S::SetCommandBlock {
                command,
                mode,
                track_output,
                conditional,
                automatic,
                ..
            } if matches!(
                name,
                "command_block" | "repeating_command_block" | "chain_command_block"
            ) =>
            {
                tag.string("Command", &command)?;
                tag.flag("TrackOutput", track_output);
                tag.flag("auto", automatic);
                tag.flag("conditionMet", false);
                let next = match mode {
                    multiplayer_packets::CommandBlockModeWire::Sequence => "chain_command_block",
                    multiplayer_packets::CommandBlockModeWire::Auto => "repeating_command_block",
                    multiplayer_packets::CommandBlockModeWire::Redstone => "command_block",
                };
                let block = vanilla_blocks::default_state_by_name(next)?;
                let block = vanilla_blocks::with_property(
                    block,
                    "facing",
                    vanilla_blocks::get_property(state, "facing")?,
                )?;
                let block = vanilla_blocks::with_property(
                    block,
                    "conditional",
                    if conditional { "true" } else { "false" },
                )?;
                self.coordinator
                    .runtime_mut()
                    .set_block(dim, pos, block)
                    .ok()?;
                "command_block"
            }
            S::SetJigsawBlock {
                name: key,
                target,
                pool,
                final_state,
                joint,
                selection_priority,
                placement_priority,
                ..
            } if name == "jigsaw" => {
                for (k, v) in [
                    ("name", key),
                    ("target", target),
                    ("pool", pool),
                    ("final_state", final_state),
                ] {
                    if v.len() > 512 {
                        return None;
                    }
                    tag.string(k, &v)?;
                }
                tag.string("joint", joint.as_str())?;
                tag.int("selection_priority", selection_priority);
                tag.int("placement_priority", placement_priority);
                name
            }
            S::JigsawGenerate {
                levels,
                keep_jigsaws,
                ..
            } if name == "jigsaw" && (0..=7).contains(&levels) => {
                let be = records.get(&pos)?;
                let root = ironleaf_nbt::views::view_exact(
                    &be.nbt_payload,
                    ironleaf_nbt::RootMode::UnnamedNetwork,
                    NbtLimits {
                        maximum_bytes: 16384,
                        maximum_depth: 8,
                        maximum_tags: 64,
                        maximum_collection_length: 64,
                        maximum_string_bytes: 2048,
                    },
                )
                .ok()?;
                use ironleaf_nbt::views::ValueView;
                let ValueView::Compound(comp) = root.value else {
                    return None;
                };
                let field = |key: &[u8]| {
                    let ValueView::String(value) = comp.find_first(key).ok()?? else {
                        return None;
                    };
                    std::str::from_utf8(value).ok()
                };
                let final_state = vanilla_blocks::default_state_by_name(field(b"final_state")?)?;
                let pool = field(b"pool")?.to_owned();
                if levels > 0 {
                    let facing = vanilla_blocks::get_property(state, "orientation")?
                        .split('_')
                        .next()?;
                    let delta = match facing {
                        "up" => [0, 1, 0],
                        "down" => [0, -1, 0],
                        "north" => [0, 0, -1],
                        "south" => [0, 0, 1],
                        "west" => [-1, 0, 0],
                        "east" => [1, 0, 0],
                        _ => return None,
                    };
                    self.load_template(dim, offset(pos, self::pos(delta)), &pool)?;
                }
                if !keep_jigsaws {
                    self.coordinator
                        .runtime_mut()
                        .set_block(dim, pos, final_state)
                        .ok()?;
                }
                self.coordinator.mark_dirty();
                self.flush_all_runtime_events();
                return Some(());
            }
            S::SetStructureBlock {
                update_type,
                mode,
                name: key,
                offset: delta,
                size,
                mirror,
                rotation,
                data,
                integrity,
                seed,
                ignore_entities,
                show_air,
                show_bounding_box,
                strict,
                ..
            } if name == "structure_block" => {
                if key.len() > 256 {
                    return None;
                }
                tag.string("name", &key)?;
                tag.string("metadata", &data)?;
                for (key, v) in ["posX", "posY", "posZ"].into_iter().zip(delta) {
                    tag.int(key, v.into());
                }
                for (key, v) in ["sizeX", "sizeY", "sizeZ"].into_iter().zip(size) {
                    tag.int(key, v.into());
                }
                tag.string("mode", &format!("{mode:?}").to_ascii_uppercase())?;
                tag.string(
                    "mirror",
                    ["NONE", "LEFT_RIGHT", "FRONT_BACK"][mirror as usize],
                )?;
                tag.string(
                    "rotation",
                    [
                        "NONE",
                        "CLOCKWISE_90",
                        "CLOCKWISE_180",
                        "COUNTERCLOCKWISE_90",
                    ][rotation as usize],
                )?;
                tag.header(5, "integrity");
                tag.0.extend(integrity.to_be_bytes());
                tag.header(4, "seed");
                tag.0.extend(seed.to_be_bytes());
                for (key, b) in [
                    ("ignoreEntities", ignore_entities),
                    ("showair", show_air),
                    ("showboundingbox", show_bounding_box),
                    ("strict", strict),
                ] {
                    tag.flag(key, b);
                }
                let origin = offset(pos, self::pos(delta.map(i32::from)));
                match update_type {
                    Update::UpdateData => {}
                    Update::SaveArea => {
                        if key.is_empty()
                            || (!self.editors.templates.contains_key(&key)
                                && self.editors.templates.len() >= 32)
                            || size.contains(&0)
                            || size.map(usize::from).into_iter().product::<usize>() > 512
                        {
                            return None;
                        }
                        let mut blocks = Vec::new();
                        for y in 0..size[1] {
                            for z in 0..size[2] {
                                for x in 0..size[0] {
                                    let relative = self::pos([x.into(), y.into(), z.into()]);
                                    let target = offset(origin, relative);
                                    if !rt
                                        .dimensions
                                        .dimension(dim)
                                        .store()
                                        .is_loaded(ironleaf_world::chunk_position(target))
                                    {
                                        return None;
                                    }
                                    blocks.push((relative, rt.get_block(dim, target).ok()?));
                                }
                            }
                        }
                        self.editors.templates.insert(key, blocks);
                    }
                    Update::LoadArea
                        if rotation as u8 == 0 && mirror as u8 == 0 && integrity == 1. =>
                    {
                        self.load_template(dim, origin, &key)?
                    }
                    _ => return None,
                }
                name
            }
            S::SetTestBlock { mode, message, .. } if name == "test_block" => {
                tag.string("mode", &format!("{mode:?}").to_ascii_lowercase())?;
                tag.string("message", &message)?;
                name
            }
            _ => return None,
        };
        let be_type = vanilla_blocks::block_entity_type_from_name(kind)?;
        let nbt = tag.finish();
        let frame = encode_multiplayer_frame(&C::BlockEntityData {
            pos: [pos.x, pos.y, pos.z],
            block_entity_type: be_type.0.into(),
            nbt: nbt.clone(),
        })
        .ok()?;
        self.coordinator
            .runtime_mut()
            .dim_runtime_mut(dim)
            .block_entities
            .insert(
                pos,
                BlockEntityRecord {
                    pos,
                    be_type,
                    nbt_payload: nbt,
                },
            );
        self.coordinator.mark_dirty();
        self.flush_all_runtime_events();
        self.push_frame_to_dim(dim, frame);
        Some(())
    }

    fn load_template(
        &mut self,
        dim: VanillaDimensionId,
        origin: BlockPos,
        key: &str,
    ) -> Option<()> {
        let blocks = self.editors.templates.get(key)?;
        let store = self.coordinator.runtime().dimensions.dimension(dim).store();
        for &(delta, _) in blocks {
            let p = offset(origin, delta);
            if !dim.geometry().contains_y(p.y)
                || !store.is_loaded(ironleaf_world::chunk_position(p))
            {
                return None;
            }
        }
        for &(delta, state) in blocks {
            self.coordinator
                .runtime_mut()
                .set_block(dim, offset(origin, delta), state)
                .ok()?;
        }
        Some(())
    }
}
