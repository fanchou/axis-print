//! Pure-Rust zero-dependency 3MF archive & multi-color mesh loader.
//! Supports ZIP/ZIP64 Store & RFC-1951 raw Deflate, 3MF Core Specification meshes,
//! affine item/component transforms, unit conversion, Bambu/Orca/Prusa 3MF Production
//! Extension external object `.model` files (`p:path`), and multi-head color/extruder
//! extraction (`Metadata/model_settings.config`, `Metadata/project_settings.config`,
//! `<basematerials>`, and `<m:colorgroup>`).

use glam::{vec3, vec4, Mat4, Vec3};
use std::collections::HashMap;

const MAX_UNCOMPRESSED_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_TRIANGLES: usize = 1_000_000;

/// One watertight object mesh extracted from a `.3mf` archive, with per-triangle
/// tool assignments (supporting both per-object extruders and per-face `paint_color`).
pub struct ThreeMfPart {
    pub base_tool: u8,
    pub points: Vec<Vec3>,
    pub tri_tools: Vec<u8>,
}

/// Complete multi-tool mesh + discovered filament RGB palette (`0xRRGGBB`).
pub struct ThreeMfMesh {
    pub parts: Vec<ThreeMfPart>,
    pub palette: [Option<u32>; 9],
}

/// Returns `true` if `data` starts with a ZIP local file header (`PK\x03\x04`).
#[inline]
pub fn is_3mf(data: &[u8]) -> bool {
    data.len() >= 30 && &data[0..4] == b"PK\x03\x04"
}

/// Parse a `.3mf` archive into a flat single-tool triangle soup in millimeters.
pub fn parse_3mf(data: &[u8]) -> Result<Vec<Vec3>, String> {
    let mesh = parse_3mf_parts(data)?;
    let total: usize = mesh.parts.iter().map(|p| p.points.len()).sum();
    let mut out = Vec::with_capacity(total);
    for part in mesh.parts {
        out.extend(part.points);
    }
    Ok(out)
}

/// Parse a `.3mf` archive into per-tool triangle soups (tools `0..=8`) and optional RGB palette.
pub fn parse_3mf_parts(data: &[u8]) -> Result<ThreeMfMesh, String> {
    let entries = read_zip_entries(data)?;
    if entries.is_empty() {
        return Err("3MF 压缩包为空或已损坏".into());
    }

    let primary_key = find_primary_model(&entries, data)
        .ok_or_else(|| "3MF 中未找到 3D 模型定义文件 (.model)".to_string())?;

    // Optional Bambu Studio / OrcaSlicer / PrusaSlicer multi-extruder metadata.
    let mut palette: [Option<u32>; 9] = [None; 9];
    if let Some(proj_entry) = entries.get("metadata/project_settings.config") {
        if let Ok(raw) = extract_entry(data, proj_entry) {
            parse_project_settings_palette(&raw, &mut palette);
        }
    }
    let mut slicer_extruders = SlicerExtruders::default();
    if let Some(ms_entry) = entries.get("metadata/model_settings.config") {
        if let Ok(raw) = extract_entry(data, ms_entry) {
            slicer_extruders = parse_model_settings_extruders(&raw);
        }
    }

    let mut parsed_models: HashMap<String, ModelDoc> = HashMap::new();
    let main_bytes = extract_entry(data, entries.get(&primary_key).unwrap())?;
    let main_doc = parse_model_xml(&main_bytes)?;
    let unit_scale = main_doc.unit_scale;
    parsed_models.insert(primary_key.clone(), main_doc);

    let mut parts: Vec<ThreeMfPart> = Vec::new();
    let mut total_tris = 0usize;
    let mut color_to_tool: HashMap<u32, u8> = HashMap::new();
    let mut next_dynamic_tool = 0u8;

    let build_items = parsed_models[&primary_key].build.clone();
    if build_items.is_empty() {
        let obj_ids: Vec<u32> = parsed_models[&primary_key].objects.keys().copied().collect();
        for oid in obj_ids {
            let ext = slicer_extruders.for_object(oid);
            emit_object(
                &primary_key,
                oid,
                oid,
                Mat4::IDENTITY,
                unit_scale,
                ext,
                0,
                data,
                &entries,
                &slicer_extruders,
                &mut parsed_models,
                &mut parts,
                &mut total_tris,
                &mut palette,
                &mut color_to_tool,
                &mut next_dynamic_tool,
            )?;
        }
    } else {
        for item in &build_items {
            let target_model = item
                .path
                .as_deref()
                .map(normalize_zip_path)
                .unwrap_or_else(|| primary_key.clone());
            let ext = slicer_extruders.for_object(item.object_id);
            emit_object(
                &target_model,
                item.object_id,
                item.object_id,
                item.transform,
                unit_scale,
                ext,
                0,
                data,
                &entries,
                &slicer_extruders,
                &mut parsed_models,
                &mut parts,
                &mut total_tris,
                &mut palette,
                &mut color_to_tool,
                &mut next_dynamic_tool,
            )?;
        }
    }

    if parts.is_empty() {
        return Err("3MF 中未包含有效三维网格".into());
    }
    Ok(ThreeMfMesh { parts, palette })
}

fn assign_color_tool(
    rgb: u32,
    palette: &mut [Option<u32>; 9],
    color_to_tool: &mut HashMap<u32, u8>,
    next_tool: &mut u8,
) -> u8 {
    if let Some(&t) = color_to_tool.get(&rgb) {
        return t;
    }
    let t = (*next_tool).min(8);
    if (*next_tool) < 9 {
        *next_tool += 1;
    }
    color_to_tool.insert(rgb, t);
    palette[t as usize].get_or_insert(rgb);
    t
}

#[allow(clippy::too_many_arguments)]
fn emit_object(
    model_key: &str,
    root_obj_id: u32,
    object_id: u32,
    parent_tf: Mat4,
    unit_scale: f32,
    inherited_tool: Option<u8>,
    depth: usize,
    zip_data: &[u8],
    entries: &HashMap<String, ZipEntry>,
    slicer_extruders: &SlicerExtruders,
    cache: &mut HashMap<String, ModelDoc>,
    parts: &mut Vec<ThreeMfPart>,
    total_tris: &mut usize,
    palette: &mut [Option<u32>; 9],
    color_to_tool: &mut HashMap<u32, u8>,
    next_tool: &mut u8,
) -> Result<(), String> {
    if depth > 16 {
        return Err("3MF 组件嵌套层数过深".into());
    }
    if !cache.contains_key(model_key) {
        let entry = entries
            .get(model_key)
            .ok_or_else(|| format!("3MF 缺少引用的子模型文件: {model_key}"))?;
        let raw = extract_entry(zip_data, entry)?;
        let doc = parse_model_xml(&raw)?;
        cache.insert(model_key.to_owned(), doc);
    }
    let scale = cache[model_key].unit_scale;
    let obj_scale = if (scale - 1.0).abs() > 1e-6 {
        scale
    } else {
        unit_scale
    };

    // Determine explicit slicer extruder assignment for this part (if present in model_settings.config).
    let part_tool = slicer_extruders
        .for_part(root_obj_id, object_id)
        .or_else(|| slicer_extruders.for_object(object_id))
        .or(inherited_tool);

    let Some(obj) = cache[model_key].objects.get(&object_id) else {
        return Ok(());
    };
    let components = obj.components.clone();

    if !obj.triangles.is_empty() {
        let doc = &cache[model_key];
        let obj_ref = &doc.objects[&object_id];
        emit_mesh_into(
            doc,
            obj_ref,
            parent_tf,
            obj_scale,
            part_tool,
            parts,
            total_tris,
            palette,
            color_to_tool,
            next_tool,
        )?;
    }

    for comp in components {
        let next_key = comp
            .path
            .as_deref()
            .map(normalize_zip_path)
            .unwrap_or_else(|| model_key.to_owned());
        emit_object(
            &next_key,
            root_obj_id,
            comp.object_id,
            parent_tf * comp.transform,
            obj_scale,
            part_tool,
            depth + 1,
            zip_data,
            entries,
            slicer_extruders,
            cache,
            parts,
            total_tris,
            palette,
            color_to_tool,
            next_tool,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_mesh_into(
    doc: &ModelDoc,
    obj: &ObjectData,
    tf: Mat4,
    scale: f32,
    explicit_tool: Option<u8>,
    parts: &mut Vec<ThreeMfPart>,
    total_tris: &mut usize,
    palette: &mut [Option<u32>; 9],
    color_to_tool: &mut HashMap<u32, u8>,
    next_tool: &mut u8,
) -> Result<(), String> {
    if *total_tris + obj.triangles.len() > MAX_TRIANGLES {
        return Err("网格无效或超过 100 万个三角形".into());
    }
    *total_tris += obj.triangles.len();

    let flip = tf.determinant() < 0.0;
    let is_id = tf == Mat4::IDENTITY && (scale - 1.0).abs() < 1e-6;
    let n_verts = obj.vertices.len();
    let transformed: Vec<Vec3> = if is_id {
        Vec::new()
    } else {
        obj.vertices
            .iter()
            .map(|&v| tf.transform_point3(v) * scale)
            .collect()
    };
    let verts: &[Vec3] = if is_id { &obj.vertices } else { &transformed };

    // Resolve default tool for this object from explicit slicer metadata or object-level pid/pindex.
    let obj_default_tool = if let Some(t) = explicit_tool {
        t.min(8)
    } else if let (Some(pid), Some(pidx)) = (obj.pid, obj.pindex) {
        if let Some(rgb) = doc.lookup_color(pid, pidx) {
            assign_color_tool(rgb, palette, color_to_tool, next_tool)
        } else {
            0
        }
    } else {
        0
    };

    let mut points = Vec::with_capacity(obj.triangles.len() * 3);
    let mut tri_tools = Vec::with_capacity(obj.triangles.len());

    for tri in &obj.triangles {
        let (ia, ib, ic) = (tri.v[0] as usize, tri.v[1] as usize, tri.v[2] as usize);
        if ia >= n_verts || ib >= n_verts || ic >= n_verts {
            return Err("3MF 三角形顶点索引越界".into());
        }
        // Priority: per-triangle `paint_color` / `mmu_segmentation` > triangle `p1` > object default.
        let tool = if let Some(pt) = tri.paint_tool {
            pt.min(8)
        } else if let Some(t) = explicit_tool {
            t.min(8)
        } else if let Some(p1) = tri.p1 {
            let pid = tri.pid.or(obj.pid);
            if let Some(rgb) = pid.and_then(|p| doc.lookup_color(p, p1)) {
                assign_color_tool(rgb, palette, color_to_tool, next_tool)
            } else {
                obj_default_tool
            }
        } else {
            obj_default_tool
        };
        if flip {
            points.push(verts[ia]);
            points.push(verts[ic]);
            points.push(verts[ib]);
        } else {
            points.push(verts[ia]);
            points.push(verts[ib]);
            points.push(verts[ic]);
        }
        tri_tools.push(tool);
    }
    if !points.is_empty() {
        parts.push(ThreeMfPart {
            base_tool: obj_default_tool,
            points,
            tri_tools,
        });
    }
    Ok(())
}

/// Decode Bambu Studio / OrcaSlicer / PrusaSlicer `paint_color` / `mmu_segmentation`
/// right-to-left nibble subdivision tree, returning the dominant painted extruder (`0..=8`).
fn decode_paint_color(hex: &str) -> Option<u8> {
    let bytes = hex.trim().as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut nibbles = Vec::with_capacity(bytes.len());
    for &b in bytes.iter().rev() {
        let v = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => return None,
        };
        nibbles.push(v);
    }
    fn walk(nibbles: &[u8], idx: &mut usize, counts: &mut [u32; 9], weight: u32, depth: usize) {
        if *idx >= nibbles.len() || depth > 12 {
            return;
        }
        let n = nibbles[*idx];
        *idx += 1;
        let split = n & 0b11;
        if split == 0 {
            let state = n >> 2;
            let ext = match state {
                0 => return, // unpainted
                1 => 1u8,
                2 => 2u8,
                _ => {
                    if *idx >= nibbles.len() {
                        return;
                    }
                    let extra = nibbles[*idx];
                    *idx += 1;
                    3u8.saturating_add(extra)
                }
            };
            if (1..=9).contains(&ext) {
                counts[(ext - 1) as usize] = counts[(ext - 1) as usize].saturating_add(weight);
            }
        } else {
            let children = (split as usize) + 1; // 1->2, 2->3, 3->4 sub-triangles
            let child_w = (weight / children as u32).max(1);
            for _ in 0..children {
                walk(nibbles, idx, counts, child_w, depth + 1);
            }
        }
    }
    let mut counts = [0u32; 9];
    let mut idx = 0usize;
    walk(&nibbles, &mut idx, &mut counts, 4096, 0);
    counts
        .iter()
        .enumerate()
        .filter(|(_, &c)| c > 0)
        .max_by_key(|(_, &c)| c)
        .map(|(t, _)| t as u8)
}

// ============================================================================
// Bambu Studio / OrcaSlicer / PrusaSlicer Metadata Parsers
// ============================================================================

#[derive(Default)]
struct SlicerExtruders {
    object_extruder: HashMap<u32, u8>,
    part_extruder: HashMap<(u32, u32), u8>,
}

impl SlicerExtruders {
    fn for_object(&self, oid: u32) -> Option<u8> {
        self.object_extruder.get(&oid).copied()
    }
    fn for_part(&self, root_oid: u32, part_id: u32) -> Option<u8> {
        self.part_extruder.get(&(root_oid, part_id)).copied()
    }
}

fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() >= 6 {
        u32::from_str_radix(&hex[..6], 16).ok()
    } else {
        None
    }
}

fn parse_project_settings_palette(bytes: &[u8], palette: &mut [Option<u32>; 9]) {
    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) {
        if let Some(arr) = val.get("filament_colour").and_then(|v| v.as_array()) {
            for (i, item) in arr.iter().take(9).enumerate() {
                if let Some(rgb) = item.as_str().and_then(parse_hex_color) {
                    palette[i] = Some(rgb);
                }
            }
        }
    }
}

fn parse_model_settings_extruders(bytes: &[u8]) -> SlicerExtruders {
    let mut res = SlicerExtruders::default();
    let mut cur_obj: Option<u32> = None;
    let mut cur_part: Option<u32> = None;
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        let Some(rel) = bytes[i..].iter().position(|&b| b == b'<') else {
            break;
        };
        i += rel;
        if i + 1 >= len {
            break;
        }
        if bytes[i..].starts_with(b"<!--") {
            if let Some(end) = bytes[i + 4..].windows(3).position(|w| w == b"-->") {
                i += 4 + end + 3;
                continue;
            }
            break;
        }
        let Some(end_rel) = bytes[i + 1..].iter().position(|&b| b == b'>') else {
            break;
        };
        let tag = &bytes[i + 1..i + 1 + end_rel];
        i += 1 + end_rel + 1;
        if tag.is_empty() {
            continue;
        }
        if tag[0] == b'/' {
            let name = strip_ns(
                tag[1..]
                    .split(|b| b.is_ascii_whitespace())
                    .next()
                    .unwrap_or(b""),
            );
            if name == b"part" {
                cur_part = None;
            } else if name == b"object" {
                cur_obj = None;
                cur_part = None;
            }
            continue;
        }
        let self_closing = tag.last() == Some(&b'/');
        let body = if self_closing {
            &tag[..tag.len() - 1]
        } else {
            tag
        };
        let mut ne = 0;
        while ne < body.len() && !body[ne].is_ascii_whitespace() {
            ne += 1;
        }
        let name = strip_ns(&body[..ne]);
        let attrs = &body[ne..];
        match name {
            b"object" if !self_closing => {
                let mut id = None;
                for_each_attr(attrs, |k, v| {
                    if k == b"id" {
                        id = v.parse::<u32>().ok();
                    }
                });
                cur_obj = id;
                cur_part = None;
            }
            b"part" if !self_closing => {
                let mut id = None;
                for_each_attr(attrs, |k, v| {
                    if k == b"id" {
                        id = v.parse::<u32>().ok();
                    }
                });
                cur_part = id;
            }
            b"metadata" => {
                let mut key = "";
                let mut value = "";
                for_each_attr(attrs, |k, v| match k {
                    b"key" => key = v,
                    b"value" => value = v,
                    _ => {}
                });
                if key == "extruder" {
                    if let Ok(ext) = value.trim().parse::<u32>() {
                        if (1..=9).contains(&ext) {
                            let tool = (ext - 1) as u8;
                            if let (Some(oid), Some(pid)) = (cur_obj, cur_part) {
                                res.part_extruder.insert((oid, pid), tool);
                            } else if let Some(oid) = cur_obj {
                                res.object_extruder.insert(oid, tool);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    res
}

// ============================================================================
// ZIP / ZIP64 Reader (Store + RFC-1951 Raw Deflate)
// ============================================================================

#[derive(Clone)]
struct ZipEntry {
    method: u16,
    comp_size: usize,
    uncomp_size: usize,
    local_offset: usize,
}

fn normalize_zip_path(p: &str) -> String {
    p.trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

#[inline]
fn le_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn le_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn le_u64(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

fn read_zip_entries(data: &[u8]) -> Result<HashMap<String, ZipEntry>, String> {
    if data.len() < 22 {
        return Err("无效的 3MF / ZIP 文件".into());
    }
    let min_pos = data.len().saturating_sub(65557);
    let mut eocd = None;
    let mut pos = data.len() - 22;
    loop {
        if &data[pos..pos + 4] == b"PK\x05\x06" {
            let comment_len = le_u16(data, pos + 20) as usize;
            if pos + 22 + comment_len == data.len() {
                eocd = Some(pos);
                break;
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    let eocd = eocd.ok_or("3MF 缺少 ZIP 目录尾，文件可能损坏")?;
    let mut total_entries = le_u16(data, eocd + 10) as usize;
    let mut cd_size = le_u32(data, eocd + 12) as usize;
    let mut cd_offset = le_u32(data, eocd + 16) as usize;

    // Support ZIP64 EOCD (emitted by PrusaSlicer, Bambu Studio, and libzip).
    if (total_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF)
        && eocd >= 20
        && &data[eocd - 20..eocd - 16] == b"PK\x06\x07"
    {
        let z64_off = le_u64(data, eocd - 12) as usize;
        if z64_off + 56 <= data.len() && &data[z64_off..z64_off + 4] == b"PK\x06\x06" {
            if total_entries == 0xFFFF {
                total_entries = le_u64(data, z64_off + 32) as usize;
            }
            if cd_size == 0xFFFF_FFFF {
                cd_size = le_u64(data, z64_off + 40) as usize;
            }
            if cd_offset == 0xFFFF_FFFF {
                cd_offset = le_u64(data, z64_off + 48) as usize;
            }
        }
    }

    if cd_offset
        .checked_add(cd_size)
        .is_none_or(|end| end > data.len())
    {
        return Err("3MF ZIP 目录越界".into());
    }

    let mut map = HashMap::with_capacity(total_entries.min(4096));
    let mut cur = cd_offset;
    let cd_end = cd_offset + cd_size;
    while cur + 46 <= cd_end {
        if &data[cur..cur + 4] != b"PK\x01\x02" {
            break;
        }
        let method = le_u16(data, cur + 10);
        let mut comp_size = le_u32(data, cur + 20) as usize;
        let mut uncomp_size = le_u32(data, cur + 24) as usize;
        let name_len = le_u16(data, cur + 28) as usize;
        let extra_len = le_u16(data, cur + 30) as usize;
        let comment_len = le_u16(data, cur + 32) as usize;
        let mut local_offset = le_u32(data, cur + 42) as usize;
        let next = cur + 46 + name_len + extra_len + comment_len;
        if next > cd_end {
            return Err("3MF ZIP 条目截断".into());
        }
        if uncomp_size == 0xFFFF_FFFF || comp_size == 0xFFFF_FFFF || local_offset == 0xFFFF_FFFF {
            let mut ex = cur + 46 + name_len;
            let ex_end = ex + extra_len;
            while ex + 4 <= ex_end {
                let id = le_u16(data, ex);
                let sz = le_u16(data, ex + 2) as usize;
                let body = ex + 4;
                if id == 0x0001 && body + sz <= ex_end {
                    let mut p = body;
                    if uncomp_size == 0xFFFF_FFFF && p + 8 <= body + sz {
                        uncomp_size = le_u64(data, p) as usize;
                        p += 8;
                    }
                    if comp_size == 0xFFFF_FFFF && p + 8 <= body + sz {
                        comp_size = le_u64(data, p) as usize;
                        p += 8;
                    }
                    if local_offset == 0xFFFF_FFFF && p + 8 <= body + sz {
                        local_offset = le_u64(data, p) as usize;
                    }
                    break;
                }
                ex = body + sz;
            }
        }
        if let Ok(name) = std::str::from_utf8(&data[cur + 46..cur + 46 + name_len]) {
            let key = normalize_zip_path(name);
            if !key.ends_with('/') {
                map.insert(
                    key,
                    ZipEntry {
                        method,
                        comp_size,
                        uncomp_size,
                        local_offset,
                    },
                );
            }
        }
        cur = next;
    }
    Ok(map)
}

fn extract_entry(data: &[u8], entry: &ZipEntry) -> Result<Vec<u8>, String> {
    if entry.uncomp_size > MAX_UNCOMPRESSED_BYTES {
        return Err("3MF 内部模型文件过大".into());
    }
    let off = entry.local_offset;
    if off + 30 > data.len() || &data[off..off + 4] != b"PK\x03\x04" {
        return Err("3MF 本地文件头损坏".into());
    }
    let name_len = le_u16(data, off + 26) as usize;
    let extra_len = le_u16(data, off + 28) as usize;
    let start = off + 30 + name_len + extra_len;
    let end = start
        .checked_add(entry.comp_size)
        .filter(|&e| e <= data.len())
        .ok_or("3MF 条目数据越界")?;
    let payload = &data[start..end];
    match entry.method {
        0 => Ok(payload.to_vec()),
        8 => inflate_raw(payload, entry.uncomp_size),
        m => Err(format!("不支持的 3MF ZIP 压缩方式 ({m})")),
    }
}

fn find_primary_model(entries: &HashMap<String, ZipEntry>, data: &[u8]) -> Option<String> {
    if let Some(rels_entry) = entries.get("_rels/.rels") {
        if let Ok(rels_bytes) = extract_entry(data, rels_entry) {
            if let Ok(text) = std::str::from_utf8(&rels_bytes) {
                for part in text.split("Target=") {
                    if let Some(rest) = part.strip_prefix('"').or_else(|| part.strip_prefix('\'')) {
                        if let Some(end) = rest.find(['"', '\'']) {
                            let target = normalize_zip_path(&rest[..end]);
                            if target.ends_with(".model") && entries.contains_key(&target) {
                                return Some(target);
                            }
                        }
                    }
                }
            }
        }
    }
    if entries.contains_key("3d/3dmodel.model") {
        return Some("3d/3dmodel.model".into());
    }
    entries.keys().find(|k| k.ends_with(".model")).cloned()
}

// ============================================================================
// RFC 1951 Raw DEFLATE Decompressor (with 10-bit Fast Lookup Table)
// ============================================================================

const FAST_BITS: u32 = 10;
const FAST_SIZE: usize = 1 << FAST_BITS;
const FAST_MASK: u64 = (FAST_SIZE - 1) as u64;

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            bits: 0,
        }
    }
    #[inline]
    fn refill(&mut self) {
        while self.bits <= 56 && self.pos < self.data.len() {
            self.buf |= (self.data[self.pos] as u64) << self.bits;
            self.pos += 1;
            self.bits += 8;
        }
    }
    #[inline]
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        if self.bits < n {
            self.refill();
            if self.bits < n {
                return Err("3MF Deflate 数据意外结束".into());
            }
        }
        let val = (self.buf & ((1u64 << n) - 1)) as u32;
        self.buf >>= n;
        self.bits -= n;
        Ok(val)
    }
    fn align_byte(&mut self) {
        let drop = self.bits & 7;
        self.buf >>= drop;
        self.bits -= drop;
    }
    fn read_aligned_u16(&mut self) -> Result<u16, String> {
        let lo = self.read_bits(8)?;
        let hi = self.read_bits(8)?;
        Ok((lo | (hi << 8)) as u16)
    }
    fn read_aligned_bytes(&mut self, n: usize, out: &mut Vec<u8>) -> Result<(), String> {
        let buffered_bytes = (self.bits / 8) as usize;
        self.pos -= buffered_bytes;
        self.buf = 0;
        self.bits = 0;
        if self.pos + n > self.data.len() {
            return Err("3MF 非压缩块数据截断".into());
        }
        out.extend_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(())
    }
}

#[inline]
fn reverse_bits(mut v: u32, len: u32) -> u32 {
    let mut r = 0u32;
    for _ in 0..len {
        r = (r << 1) | (v & 1);
        v >>= 1;
    }
    r
}

struct HuffTable {
    fast: [u16; FAST_SIZE],
    slow: Vec<(u16, u8, u16)>,
}

impl HuffTable {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u32; 16];
        for &l in lengths {
            if l > 15 {
                return Err("3MF Huffman 码长无效".into());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for bits in 1..=15 {
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }
        let mut fast = [0u16; FAST_SIZE];
        let mut slow = Vec::new();
        for (sym, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let c = next_code[len as usize];
            next_code[len as usize] += 1;
            let rev = reverse_bits(c, len as u32);
            if len as u32 <= FAST_BITS {
                let entry = ((len as u16) << 12) | (sym as u16);
                let step = 1usize << len;
                let mut idx = rev as usize;
                while idx < FAST_SIZE {
                    fast[idx] = entry;
                    idx += step;
                }
            } else {
                slow.push((rev as u16, len, sym as u16));
            }
        }
        Ok(Self { fast, slow })
    }

    #[inline]
    fn decode(&self, r: &mut BitReader<'_>) -> Result<u16, String> {
        if r.bits < 15 {
            r.refill();
        }
        let peek = (r.buf & FAST_MASK) as usize;
        let entry = self.fast[peek];
        let len = (entry >> 12) as u32;
        if len > 0 {
            if r.bits < len {
                return Err("3MF Deflate 位流截断".into());
            }
            r.buf >>= len;
            r.bits -= len;
            return Ok(entry & 0x0FFF);
        }
        for &(rev, l, sym) in &self.slow {
            let lu = l as u32;
            if r.bits >= lu && ((r.buf & ((1u64 << lu) - 1)) as u16) == rev {
                r.buf >>= lu;
                r.bits -= lu;
                return Ok(sym);
            }
        }
        Err("3MF Deflate Huffman 码无效".into())
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn inflate_raw(input: &[u8], hint: usize) -> Result<Vec<u8>, String> {
    let mut r = BitReader::new(input);
    let mut out = Vec::with_capacity(hint.min(MAX_UNCOMPRESSED_BYTES));
    loop {
        let bfinal = r.read_bits(1)?;
        let btype = r.read_bits(2)?;
        match btype {
            0 => {
                r.align_byte();
                let len = r.read_aligned_u16()?;
                let nlen = r.read_aligned_u16()?;
                if len != !nlen {
                    return Err("3MF Deflate 非压缩块校验失败".into());
                }
                if out.len() + len as usize > MAX_UNCOMPRESSED_BYTES {
                    return Err("3MF 解压体积超出上限".into());
                }
                r.read_aligned_bytes(len as usize, &mut out)?;
            }
            1 | 2 => {
                let (lit_table, dist_table) = if btype == 1 {
                    let mut lit_lens = [0u8; 288];
                    lit_lens[0..144].fill(8);
                    lit_lens[144..256].fill(9);
                    lit_lens[256..280].fill(7);
                    lit_lens[280..288].fill(8);
                    let dist_lens = [5u8; 32];
                    (HuffTable::build(&lit_lens)?, HuffTable::build(&dist_lens)?)
                } else {
                    let hlit = r.read_bits(5)? as usize + 257;
                    let hdist = r.read_bits(5)? as usize + 1;
                    let hclen = r.read_bits(4)? as usize + 4;
                    if hlit > 286 || hdist > 32 {
                        return Err("3MF Deflate 动态表头越界".into());
                    }
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = r.read_bits(3)? as u8;
                    }
                    let cl_table = HuffTable::build(&cl_lens)?;
                    let total = hlit + hdist;
                    let mut lens = Vec::with_capacity(total);
                    while lens.len() < total {
                        let sym = cl_table.decode(&mut r)?;
                        match sym {
                            0..=15 => lens.push(sym as u8),
                            16 => {
                                let prev = *lens.last().ok_or("3MF Deflate 重复码无效")?;
                                let rep = r.read_bits(2)? as usize + 3;
                                for _ in 0..rep {
                                    lens.push(prev);
                                }
                            }
                            17 => {
                                let rep = r.read_bits(3)? as usize + 3;
                                lens.resize(lens.len() + rep, 0);
                            }
                            18 => {
                                let rep = r.read_bits(7)? as usize + 11;
                                lens.resize(lens.len() + rep, 0);
                            }
                            _ => return Err("3MF Deflate 码长符号无效".into()),
                        }
                    }
                    if lens.len() != total {
                        return Err("3MF Deflate 码长表溢出".into());
                    }
                    (
                        HuffTable::build(&lens[..hlit])?,
                        HuffTable::build(&lens[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_table.decode(&mut r)?;
                    if sym < 256 {
                        if out.len() >= MAX_UNCOMPRESSED_BYTES {
                            return Err("3MF 解压体积超出上限".into());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let li = (sym as usize).checked_sub(257).ok_or("无效长度码")?;
                        if li >= LEN_BASE.len() {
                            return Err("3MF Deflate 长度码越界".into());
                        }
                        let length =
                            LEN_BASE[li] as usize + r.read_bits(LEN_EXTRA[li] as u32)? as usize;
                        let di = dist_table.decode(&mut r)? as usize;
                        if di >= DIST_BASE.len() {
                            return Err("3MF Deflate 距离码越界".into());
                        }
                        let dist =
                            DIST_BASE[di] as usize + r.read_bits(DIST_EXTRA[di] as u32)? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("3MF Deflate 回溯距离越界".into());
                        }
                        if out.len() + length > MAX_UNCOMPRESSED_BYTES {
                            return Err("3MF 解压体积超出上限".into());
                        }
                        let start = out.len() - dist;
                        if dist >= length {
                            out.extend_from_within(start..start + length);
                        } else {
                            out.reserve(length);
                            for k in 0..length {
                                let b = out[start + k];
                                out.push(b);
                            }
                        }
                    }
                }
            }
            _ => return Err("3MF Deflate 块类型无效".into()),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}

// ============================================================================
// Fast Streaming 3MF `.model` XML Parser (with Materials & Color Groups)
// ============================================================================

#[derive(Clone)]
struct ComponentRef {
    path: Option<String>,
    object_id: u32,
    transform: Mat4,
}

#[derive(Clone, Copy)]
struct TriRef {
    v: [u32; 3],
    pid: Option<u32>,
    p1: Option<u32>,
    paint_tool: Option<u8>,
}

#[derive(Default)]
struct ObjectData {
    pid: Option<u32>,
    pindex: Option<u32>,
    vertices: Vec<Vec3>,
    triangles: Vec<TriRef>,
    components: Vec<ComponentRef>,
}

struct ModelDoc {
    unit_scale: f32,
    color_groups: HashMap<u32, Vec<Option<u32>>>,
    objects: HashMap<u32, ObjectData>,
    build: Vec<ComponentRef>,
}

impl ModelDoc {
    fn lookup_color(&self, pid: u32, pindex: u32) -> Option<u32> {
        self.color_groups
            .get(&pid)
            .and_then(|v| v.get(pindex as usize))
            .copied()
            .flatten()
    }
}

fn parse_3mf_transform(s: &str) -> Result<Mat4, String> {
    let mut m = [0.0f32; 12];
    let mut n = 0usize;
    for tok in s.split_whitespace() {
        if n >= 12 {
            return Err("3MF transform 矩阵参数过多".into());
        }
        m[n] = tok.parse::<f32>().map_err(|_| "3MF transform 数值无效")?;
        n += 1;
    }
    if n != 12 {
        return Err("3MF transform 矩阵参数不足 12 个".into());
    }
    Ok(Mat4::from_cols(
        vec4(m[0], m[1], m[2], 0.0),
        vec4(m[3], m[4], m[5], 0.0),
        vec4(m[6], m[7], m[8], 0.0),
        vec4(m[9], m[10], m[11], 1.0),
    ))
}

#[inline]
fn strip_ns(name: &[u8]) -> &[u8] {
    if let Some(colon) = name.iter().rposition(|&b| b == b':') {
        &name[colon + 1..]
    } else {
        name
    }
}

fn for_each_attr<'a>(mut s: &'a [u8], mut f: impl FnMut(&'a [u8], &'a str)) {
    while !s.is_empty() {
        while let Some(&b) = s.first() {
            if b.is_ascii_whitespace() || b == b'/' {
                s = &s[1..];
            } else {
                break;
            }
        }
        if s.is_empty() {
            break;
        }
        let mut i = 0;
        while i < s.len() && !s[i].is_ascii_whitespace() && s[i] != b'=' && s[i] != b'/' {
            i += 1;
        }
        let key = strip_ns(&s[..i]);
        s = &s[i..];
        while s.first().is_some_and(|b| b.is_ascii_whitespace()) {
            s = &s[1..];
        }
        if s.first() != Some(&b'=') {
            continue;
        }
        s = &s[1..];
        while s.first().is_some_and(|b| b.is_ascii_whitespace()) {
            s = &s[1..];
        }
        let Some(&quote) = s.first().filter(|&&b| b == b'"' || b == b'\'') else {
            break;
        };
        s = &s[1..];
        let Some(end) = s.iter().position(|&b| b == quote) else {
            break;
        };
        if let Ok(val) = std::str::from_utf8(&s[..end]) {
            f(key, val);
        }
        s = &s[end + 1..];
    }
}

fn parse_model_xml(bytes: &[u8]) -> Result<ModelDoc, String> {
    let mut unit_scale = 1.0f32;
    let mut color_groups: HashMap<u32, Vec<Option<u32>>> = HashMap::new();
    let mut cur_group_id: Option<u32> = None;
    let mut objects: HashMap<u32, ObjectData> = HashMap::new();
    let mut build: Vec<ComponentRef> = Vec::new();
    let mut cur_obj_id: Option<u32> = None;
    let mut cur_obj: Option<ObjectData> = None;
    let mut in_build = false;

    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        let Some(rel) = bytes[i..].iter().position(|&b| b == b'<') else {
            break;
        };
        i += rel;
        if i + 1 >= len {
            break;
        }
        if bytes[i..].starts_with(b"<!--") {
            if let Some(end) = bytes[i + 4..].windows(3).position(|w| w == b"-->") {
                i += 4 + end + 3;
                continue;
            } else {
                break;
            }
        }
        if bytes[i + 1] == b'?' || bytes[i + 1] == b'!' {
            if let Some(end) = bytes[i + 2..].iter().position(|&b| b == b'>') {
                i += 2 + end + 1;
                continue;
            } else {
                break;
            }
        }
        let Some(end_rel) = bytes[i + 1..].iter().position(|&b| b == b'>') else {
            break;
        };
        let tag = &bytes[i + 1..i + 1 + end_rel];
        i += 1 + end_rel + 1;

        if tag.is_empty() {
            continue;
        }
        if tag[0] == b'/' {
            let name = strip_ns(
                tag[1..]
                    .split(|b| b.is_ascii_whitespace())
                    .next()
                    .unwrap_or(b""),
            );
            if name == b"object" {
                if let (Some(id), Some(obj)) = (cur_obj_id.take(), cur_obj.take()) {
                    objects.insert(id, obj);
                }
            } else if name == b"build" {
                in_build = false;
            } else if name == b"basematerials" || name == b"colorgroup" {
                cur_group_id = None;
            }
            continue;
        }

        let self_closing = tag.last() == Some(&b'/');
        let tag_body = if self_closing {
            &tag[..tag.len() - 1]
        } else {
            tag
        };
        let mut name_end = 0;
        while name_end < tag_body.len() && !tag_body[name_end].is_ascii_whitespace() {
            name_end += 1;
        }
        let name = strip_ns(&tag_body[..name_end]);
        let attrs = &tag_body[name_end..];

        match name {
            b"vertex" => {
                if let Some(obj) = cur_obj.as_mut() {
                    let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
                    let mut mask = 0u8;
                    for_each_attr(attrs, |k, v| match k {
                        b"x" => {
                            if let Ok(f) = v.parse::<f32>() {
                                x = f;
                                mask |= 1;
                            }
                        }
                        b"y" => {
                            if let Ok(f) = v.parse::<f32>() {
                                y = f;
                                mask |= 2;
                            }
                        }
                        b"z" => {
                            if let Ok(f) = v.parse::<f32>() {
                                z = f;
                                mask |= 4;
                            }
                        }
                        _ => {}
                    });
                    if mask == 7 {
                        obj.vertices.push(vec3(x, y, z));
                    }
                }
            }
            b"triangle" => {
                if let Some(obj) = cur_obj.as_mut() {
                    let (mut v1, mut v2, mut v3) = (0u32, 0u32, 0u32);
                    let mut pid = None;
                    let mut p1 = None;
                    let mut paint_tool = None;
                    let mut mask = 0u8;
                    for_each_attr(attrs, |k, v| match k {
                        b"v1" => {
                            if let Ok(n) = v.parse::<u32>() {
                                v1 = n;
                                mask |= 1;
                            }
                        }
                        b"v2" => {
                            if let Ok(n) = v.parse::<u32>() {
                                v2 = n;
                                mask |= 2;
                            }
                        }
                        b"v3" => {
                            if let Ok(n) = v.parse::<u32>() {
                                v3 = n;
                                mask |= 4;
                            }
                        }
                        b"pid" => pid = v.parse::<u32>().ok(),
                        b"p1" => p1 = v.parse::<u32>().ok(),
                        b"paint_color" | b"mmu_segmentation" => {
                            paint_tool = decode_paint_color(v);
                        }
                        _ => {}
                    });
                    if mask == 7 {
                        obj.triangles.push(TriRef {
                            v: [v1, v2, v3],
                            pid,
                            p1,
                            paint_tool,
                        });
                    }
                }
            }
            b"basematerials" | b"colorgroup" => {
                if !self_closing {
                    let mut id = None;
                    for_each_attr(attrs, |k, v| {
                        if k == b"id" {
                            id = v.parse::<u32>().ok();
                        }
                    });
                    cur_group_id = id;
                    if let Some(gid) = id {
                        color_groups.entry(gid).or_default();
                    }
                }
            }
            b"base" | b"color" => {
                if let Some(gid) = cur_group_id {
                    let mut rgb = None;
                    for_each_attr(attrs, |k, v| {
                        if k == b"displaycolor" || k == b"color" {
                            rgb = parse_hex_color(v);
                        }
                    });
                    color_groups.entry(gid).or_default().push(rgb);
                }
            }
            b"object" => {
                let mut id = None;
                let mut pid = None;
                let mut pindex = None;
                for_each_attr(attrs, |k, v| match k {
                    b"id" => id = v.parse::<u32>().ok(),
                    b"pid" => pid = v.parse::<u32>().ok(),
                    b"pindex" => pindex = v.parse::<u32>().ok(),
                    _ => {}
                });
                if !self_closing {
                    cur_obj_id = id;
                    cur_obj = id.map(|_| ObjectData {
                        pid,
                        pindex,
                        ..Default::default()
                    });
                }
            }
            b"component" => {
                if let Some(obj) = cur_obj.as_mut() {
                    let mut oid = None;
                    let mut path = None;
                    let mut tf_str = None;
                    for_each_attr(attrs, |k, v| match k {
                        b"objectid" => oid = v.parse::<u32>().ok(),
                        b"path" => path = Some(v.to_owned()),
                        b"transform" => tf_str = Some(v.to_owned()),
                        _ => {}
                    });
                    if let Some(object_id) = oid {
                        let transform = match tf_str {
                            Some(s) => parse_3mf_transform(&s)?,
                            None => Mat4::IDENTITY,
                        };
                        obj.components.push(ComponentRef {
                            path,
                            object_id,
                            transform,
                        });
                    }
                }
            }
            b"build" => {
                if !self_closing {
                    in_build = true;
                }
            }
            b"item" if in_build => {
                let mut oid = None;
                let mut path = None;
                let mut tf_str = None;
                for_each_attr(attrs, |k, v| match k {
                    b"objectid" => oid = v.parse::<u32>().ok(),
                    b"path" => path = Some(v.to_owned()),
                    b"transform" => tf_str = Some(v.to_owned()),
                    _ => {}
                });
                if let Some(object_id) = oid {
                    let transform = match tf_str {
                        Some(s) => parse_3mf_transform(&s)?,
                        None => Mat4::IDENTITY,
                    };
                    build.push(ComponentRef {
                        path,
                        object_id,
                        transform,
                    });
                }
            }
            b"model" => {
                for_each_attr(attrs, |k, v| {
                    if k == b"unit" {
                        unit_scale = match v.to_ascii_lowercase().as_str() {
                            "micron" => 0.001,
                            "millimeter" => 1.0,
                            "centimeter" => 10.0,
                            "inch" => 25.4,
                            "foot" => 304.8,
                            "meter" => 1000.0,
                            _ => 1.0,
                        };
                    }
                });
            }
            _ => {}
        }
    }
    Ok(ModelDoc {
        unit_scale,
        color_groups,
        objects,
        build,
    })
}
