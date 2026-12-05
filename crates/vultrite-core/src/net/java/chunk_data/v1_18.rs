use super::util::write_compound_nbt;
use crate::net::java::anti_xray::CompiledAntiXray;
use rustc_hash::FxHashSet;
use std::io::Write;
use vultrite_data::{Block, BlockStateId};
use vultrite_protocol::codec::bit_set::BitSet;
use vultrite_protocol::codec::var_int::VarInt;
use vultrite_protocol::ser::NetworkWriteExt;
use vultrite_protocol::ser::WritingError;
use vultrite_util::math::position::{BlockPos, get_local_cord};
use vultrite_util::math::{vector2::Vector2, vector3::Vector3};
use vultrite_util::version::JavaMinecraftVersion;
use vultrite_world::chunk::ChunkData;
use vultrite_world::chunk::format::LightContainer;
use vultrite_world::chunk::palette::{BlockPalette, NetworkPalette};
use vultrite_world::level::Level;

fn section_block_at(
    sections: &[BlockPalette],
    min_y: i32,
    x: usize,
    y: i32,
    z: usize,
) -> Option<BlockStateId> {
    let relative_y = usize::try_from(y - min_y).ok()?;
    sections
        .get(relative_y / 16)
        .map(|section| section.get(x, relative_y % 16, z))
}

struct ChunkBorders {
    min_y: i32,
    /// East, west, south and north, in rows of 16 blocks.
    sides: [Vec<Option<BlockStateId>>; 4],
}

impl ChunkBorders {
    fn read(chunk: &ChunkData, cfg: &CompiledAntiXray, level: &Level) -> Self {
        let min_y = cfg.min_y.max(chunk.section.min_y);
        let max_y = cfg.max_y.min(chunk.section.min_y + chunk.section.count as i32 * 16 - 1);
        let offsets = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let sides = std::array::from_fn(|side| {
            let (dx, dz) = offsets[side];
            let neighbor = Vector2::new(chunk.x + dx, chunk.z + dz);
            level
                .read_chunk_sync(&neighbor, |chunk| {
                    let sections = chunk.section.block_sections.read().ok()?;
                    let mut blocks = Vec::new();
                    for y in min_y..=max_y {
                        for offset in 0..16 {
                            let (x, z) = match side {
                                0 => (0, offset),
                                1 => (15, offset),
                                2 => (offset, 0),
                                _ => (offset, 15),
                            };
                            blocks.push(section_block_at(&sections, chunk.section.min_y, x, y, z));
                        }
                    }
                    Some(blocks)
                })
                .flatten()
                .unwrap_or_default()
        });
        Self { min_y, sides }
    }

    fn get(&self, x: i32, y: i32, z: i32) -> Option<BlockStateId> {
        let (side, offset) = match (x, z) {
            (16, 0..=15) => (0, z),
            (-1, 0..=15) => (1, z),
            (0..=15, 16) => (2, x),
            (0..=15, -1) => (3, x),
            _ => return None,
        };
        let row = usize::try_from(y - self.min_y).ok()?;
        self.sides[side]
            .get(row * 16 + offset as usize)
            .copied()
            .flatten()
    }
}

/// Serializes chunk data for Minecraft 1.18+ through 26.2+.
pub fn write_chunk_data(
    chunk: &ChunkData,
    write: impl Write,
    version: &JavaMinecraftVersion,
) -> Result<(), WritingError> {
    write_chunk_data_with_anti_xray(chunk, write, version, None, None)
}

/// Serializes chunk data for Minecraft 1.18+ through 26.2+, optionally applying
/// Paper-style Anti-Xray obfuscation on outgoing underground sections without
/// mutating the underlying world chunk.
#[expect(clippy::too_many_lines)]
pub fn write_chunk_data_with_anti_xray(
    chunk: &ChunkData,
    mut write: impl Write,
    version: &JavaMinecraftVersion,
    anti_xray_cfg: Option<&CompiledAntiXray>,
    level: Option<&Level>,
) -> Result<(), WritingError> {
    write.write_i32_be(chunk.x)?;
    write.write_i32_be(chunk.z)?;

    let heightmaps = chunk
        .heightmap
        .lock()
        .map_err(|_| WritingError::Message("heightmap lock poisoned".into()))?;
    if version >= &JavaMinecraftVersion::V_1_21_5 {
        write.write_var_int(&VarInt(3))?; // Map size

        let mut write_heightmap = |index: i32, data: &[i64]| -> Result<(), WritingError> {
            write.write_var_int(&VarInt(index))?;
            write.write_var_int(&VarInt(data.len() as i32))?;
            for val in data {
                write.write_i64_be(*val)?;
            }
            Ok(())
        };

        write_heightmap(1, heightmaps.world_surface.as_deref().unwrap_or(&[0; 37]))?;
        write_heightmap(4, heightmaps.motion_blocking.as_deref().unwrap_or(&[0; 37]))?;
        write_heightmap(
            5,
            heightmaps
                .motion_blocking_no_leaves
                .as_deref()
                .unwrap_or(&[0; 37]),
        )?;
    } else {
        let mut comp = vultrite_nbt::compound::NbtCompound::new();
        if let Some(ref ws) = heightmaps.world_surface {
            comp.put(
                "WORLD_SURFACE",
                vultrite_nbt::tag::NbtTag::LongArray(ws.to_vec()),
            );
        }
        if let Some(ref mb) = heightmaps.motion_blocking {
            comp.put(
                "MOTION_BLOCKING",
                vultrite_nbt::tag::NbtTag::LongArray(mb.to_vec()),
            );
        }
        if let Some(ref mbnl) = heightmaps.motion_blocking_no_leaves {
            comp.put(
                "MOTION_BLOCKING_NO_LEAVES",
                vultrite_nbt::tag::NbtTag::LongArray(mbnl.to_vec()),
            );
        }
        write_compound_nbt(&mut write, &comp, *version)?;
    }
    drop(heightmaps);

    let anti_xray_cfg = anti_xray_cfg.filter(|cfg| cfg.enabled);
    // Snapshot adjacent faces before locking the chunk being encoded.
    let borders = anti_xray_cfg
        .zip(level)
        .map(|(cfg, level)| ChunkBorders::read(chunk, cfg, level));
    let mut concealed_block_entities = FxHashSet::default();
    {
        let mut blocks_and_biomes_buf = Vec::new();
        let block_sections = chunk
            .section
            .block_sections
            .read()
            .map_err(|_| WritingError::Message("block_sections read lock poisoned".into()))?;
        let biome_sections = chunk
            .section
            .biome_sections
            .read()
            .map_err(|_| WritingError::Message("biome_sections read lock poisoned".into()))?;

        let mut zero_bytes_count = 0;

        let min_y = chunk.section.min_y;
        let base_x = chunk.x * 16;
        let base_z = chunk.z * 16;
        let block_at = |x: i32, y, z: i32| {
            let lx = x - base_x;
            let lz = z - base_z;
            if (0..16).contains(&lx) && (0..16).contains(&lz) {
                section_block_at(&block_sections, min_y, lx as usize, y, lz as usize)
            } else {
                borders.as_ref()?.get(lx, y, lz)
            }
        };

        for (sec_idx, (block_palette, biome_palette)) in
            block_sections.iter().zip(biome_sections.iter()).enumerate()
        {
            let section_y = min_y + (sec_idx as i32) * 16;
            let mut obfuscated = None;
            if let Some(cfg) = anti_xray_cfg
                && section_y + 15 >= cfg.min_y
                && section_y <= cfg.max_y
                && block_palette.contains_matching(|state| {
                    cfg.can_obfuscate(Block::from_state_id(state).id, section_y.max(cfg.min_y))
                })
            {
                for y in section_y.max(cfg.min_y)..=(section_y + 15).min(cfg.max_y) {
                    let ly = (y - section_y) as usize;
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let state = block_palette.get(lx, ly, lz);
                            let id = Block::from_state_id(state).id;
                            let x = base_x + lx as i32;
                            let z = base_z + lz as i32;
                            if let Some(replacement) = cfg.obfuscate_block(id, x, y, z, &block_at)
                                && replacement != state
                            {
                                obfuscated
                                    .get_or_insert_with(|| block_palette.clone())
                                    .set(lx, ly, lz, replacement);
                                if cfg.is_hidden(id) {
                                    concealed_block_entities.insert(BlockPos(Vector3::new(x, y, z)));
                                }
                            }
                        }
                    }
                }
            }
            let block_palette = obfuscated.as_ref().unwrap_or(block_palette);
            blocks_and_biomes_buf.write_i16_be(block_palette.non_air_block_count() as i16)?;
            if version >= &JavaMinecraftVersion::V_26_1 {
                blocks_and_biomes_buf.write_i16_be(block_palette.liquid_block_count() as i16)?;
            }
            let block_network = block_palette.convert_network();
            blocks_and_biomes_buf.write_u8(block_network.bits_per_entry)?;

            match block_network.palette {
                NetworkPalette::Single(registry_id) => {
                    blocks_and_biomes_buf.write_var_int(&registry_id.into())?;
                }
                NetworkPalette::Indirect(palette) => {
                    blocks_and_biomes_buf.write_var_int(&palette.len().try_into().map_err(
                        |_| {
                            WritingError::Message(format!(
                                "{} is not representable as a VarInt!",
                                palette.len()
                            ))
                        },
                    )?)?;
                    for registry_id in palette {
                        blocks_and_biomes_buf.write_var_int(&registry_id.into())?;
                    }
                }
                NetworkPalette::Direct => {}
            }

            if version <= &JavaMinecraftVersion::V_1_21_4 {
                blocks_and_biomes_buf.write_list(&block_network.packed_data, |buf, &packed| {
                    buf.write_i64_be(packed)
                })?;
            } else {
                for packed in &block_network.packed_data {
                    blocks_and_biomes_buf.write_i64_be(*packed)?;
                }
            }

            let biome_network = biome_palette.convert_network();
            blocks_and_biomes_buf.write_u8(biome_network.bits_per_entry)?;

            match biome_network.palette {
                NetworkPalette::Single(registry_id) => {
                    blocks_and_biomes_buf.write_var_int(&registry_id.into())?;
                }
                NetworkPalette::Indirect(palette) => {
                    blocks_and_biomes_buf.write_var_int(&palette.len().try_into().map_err(
                        |_| {
                            WritingError::Message(format!(
                                "{} is not representable as a VarInt!",
                                palette.len()
                            ))
                        },
                    )?)?;
                    for registry_id in palette {
                        blocks_and_biomes_buf.write_var_int(&registry_id.into())?;
                    }
                }
                NetworkPalette::Direct => {}
            }

            if version <= &JavaMinecraftVersion::V_1_21_4 {
                blocks_and_biomes_buf.write_list(&biome_network.packed_data, |buf, &packed| {
                    buf.write_i64_be(packed)
                })?;
            } else {
                for packed in &biome_network.packed_data {
                    blocks_and_biomes_buf.write_i64_be(*packed)?;
                }
            }

            if version == &JavaMinecraftVersion::V_1_21_5 {
                let block_storage_len = block_network.packed_data.len() as i32;
                let biome_storage_len = biome_network.packed_data.len() as i32;
                zero_bytes_count += VarInt(block_storage_len).written_size()
                    + VarInt(biome_storage_len).written_size();
            }
        }

        if version == &JavaMinecraftVersion::V_1_21_5 && zero_bytes_count > 0 {
            blocks_and_biomes_buf.resize(blocks_and_biomes_buf.len() + zero_bytes_count, 0);
        }

        write.write_var_int(&blocks_and_biomes_buf.len().try_into().map_err(|_| {
            WritingError::Message(format!(
                "{} is not representable as a VarInt!",
                blocks_and_biomes_buf.len()
            ))
        })?)?;
        write.write_slice(&blocks_and_biomes_buf)?;
    };

    let block_entities = chunk
        .pending_block_entities
        .lock()
        .map_err(|_| WritingError::Message("block_entities lock poisoned".into()))?;
    let visible_block_entities = block_entities
        .iter()
        .filter(|(pos, _)| !concealed_block_entities.contains(*pos));
    write.write_var_int(&VarInt(visible_block_entities.clone().count() as i32))?;
    for (pos, nbt) in visible_block_entities {
        let local_xz = ((get_local_cord(pos.0.x) & 0xF) << 4) | (get_local_cord(pos.0.z) & 0xF);

        write.write_u8(local_xz as u8)?;
        write.write_i16_be(pos.0.y as i16)?;

        let id = nbt.get_string("id").map_or(0, |id_str| {
            let name = id_str.split(':').next_back().unwrap_or(id_str);
            vultrite_data::block_properties::BLOCK_ENTITY_TYPES
                .iter()
                .position(|&n| n == name)
                .unwrap_or(0)
        });
        write.write_var_int(&VarInt(id as i32))?;

        let mut client_nbt = nbt.clone();
        client_nbt.child_tags.remove("id");
        client_nbt.child_tags.remove("x");
        client_nbt.child_tags.remove("y");
        client_nbt.child_tags.remove("z");
        client_nbt.child_tags.remove("LootTable");
        client_nbt.child_tags.remove("LootTableSeed");
        client_nbt.child_tags.remove("VultriteCustomData");
        client_nbt.child_tags.remove("BukkitValues");
        write_compound_nbt(&mut write, &client_nbt, *version)?;
    }

    {
        // Light masks include sections from -1 (below world) to num_sections (above world)
        // This means we need to account for 2 extra sections in the bitset
        let light_engine = chunk
            .light_engine
            .lock()
            .map_err(|_| WritingError::Message("light_engine lock poisoned".into()))?;
        let num_sections = light_engine.sky_light.len();

        let mut sky_light_empty_mask = 0u64;
        let mut block_light_empty_mask = 0u64;
        let mut sky_light_mask = 0u64;
        let mut block_light_mask = 0u64;

        // Bit 0 represents the section below the world (always empty)
        sky_light_empty_mask |= 1 << 0;
        block_light_empty_mask |= 1 << 0;

        // Bits 1..=num_sections represent the actual world sections
        for section_index in 0..num_sections {
            let bit_index = section_index + 1; // Offset by 1 for the below-world section

            if let LightContainer::Full(_) = &light_engine.sky_light[section_index] {
                sky_light_mask |= 1 << bit_index;
            } else {
                sky_light_empty_mask |= 1 << bit_index;
            }

            if let LightContainer::Full(_) = &light_engine.block_light[section_index] {
                block_light_mask |= 1 << bit_index;
            } else {
                block_light_empty_mask |= 1 << bit_index;
            }
        }

        // Bit num_sections+1 represents the section above the world (always empty)
        sky_light_empty_mask |= 1 << (num_sections + 1);
        block_light_empty_mask |= 1 << (num_sections + 1);

        // Trust edges (1.18 - 1.19.4; removed in 1.20)
        if version < &JavaMinecraftVersion::V_1_20 {
            write.write_bool(true)?;
        }

        // Write Sky Light Mask
        BitSet(Box::new([sky_light_mask as i64])).encode_with_version(&mut write, version)?;
        // Write Block Light Mask
        BitSet(Box::new([block_light_mask as i64])).encode_with_version(&mut write, version)?;
        // Write Empty Sky Light Mask
        BitSet(Box::new([sky_light_empty_mask as i64])).encode_with_version(&mut write, version)?;
        // Write Empty Block Light Mask
        BitSet(Box::new([block_light_empty_mask as i64]))
            .encode_with_version(&mut write, version)?;

        let light_data_size: VarInt = VarInt(LightContainer::ARRAY_SIZE as i32);

        // Write Sky Light arrays
        write.write_var_int(&VarInt(sky_light_mask.count_ones() as i32))?;
        for section_index in 0..num_sections {
            if let LightContainer::Full(data) = &light_engine.sky_light[section_index] {
                write.write_var_int(&light_data_size)?;
                write.write_slice(data.as_ref())?;
            }
        }

        // Write Block Light arrays
        write.write_var_int(&VarInt(block_light_mask.count_ones() as i32))?;
        for section_index in 0..num_sections {
            if let LightContainer::Full(data) = &light_engine.block_light[section_index] {
                write.write_var_int(&light_data_size)?;
                write.write_slice(data.as_ref())?;
            }
        }
    }

    Ok(())
}
