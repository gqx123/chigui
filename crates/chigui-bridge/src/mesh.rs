//! Triangle mesh container and GLB / STL / OBJ readers.
//! Meshes are converted to chigui's coordinate convention: Z-up, millimetres.

use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub verts: Vec<[f64; 3]>,
    pub tris: Vec<[usize; 3]>,
}

/// Load .glb/.stl/.obj into Z-up millimetre meshes.
pub fn load_mesh_file(path: &Path) -> Result<Vec<Mesh>, String> {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "glb" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            read_glb(&bytes, true)
        }
        "stl" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            read_stl(&bytes)
        }
        "obj" => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            read_obj(&text)
        }
        other => Err(format!("unsupported mesh format '.{other}' (supported: .glb .stl .obj)")),
    }
}

// ---------------------------------------------------------------------------
// GLB
// ---------------------------------------------------------------------------

fn rd_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn rd_f32(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[derive(Clone, Copy)]
struct Mat4([f64; 16]);

impl Mat4 {
    fn identity() -> Mat4 {
        Mat4([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0])
    }
    fn mul(&self, o: &Mat4) -> Mat4 {
        let a = &self.0;
        let b = &o.0;
        let mut r = [0.0; 16];
        for c in 0..4 {
            for row in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += a[k * 4 + row] * b[c * 4 + k];
                }
                r[c * 4 + row] = s;
            }
        }
        Mat4(r)
    }
    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let m = &self.0;
        let x = m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12];
        let y = m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13];
        let z = m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14];
        let w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
        if w.abs() > 1e-12 && (w - 1.0).abs() > 1e-12 {
            [x / w, y / w, z / w]
        } else {
            [x, y, z]
        }
    }
    fn from_trs(node: &serde_json::Value) -> Mat4 {
        if let Some(arr) = node.get("matrix").and_then(|v| v.as_array()) {
            if arr.len() == 16 {
                let mut m = [0.0; 16];
                for (i, v) in arr.iter().enumerate() {
                    m[i] = v.as_f64().unwrap_or(0.0);
                }
                // glTF matrices are column-major: already matches our layout.
                return Mat4(m);
            }
        }
        let tr = node
            .get("translation")
            .and_then(|v| v.as_array())
            .map(|a| [a.first().and_then(|x| x.as_f64()).unwrap_or(0.0), a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0), a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0)])
            .unwrap_or([0.0, 0.0, 0.0]);
        let sc = node
            .get("scale")
            .and_then(|v| v.as_array())
            .map(|a| [a.first().and_then(|x| x.as_f64()).unwrap_or(1.0), a.get(1).and_then(|x| x.as_f64()).unwrap_or(1.0), a.get(2).and_then(|x| x.as_f64()).unwrap_or(1.0)])
            .unwrap_or([1.0, 1.0, 1.0]);
        let q = node
            .get("rotation")
            .and_then(|v| v.as_array())
            .map(|a| [a.first().and_then(|x| x.as_f64()).unwrap_or(0.0), a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0), a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0), a.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0)])
            .unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
        let rot = [
            1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w), 0.0,
            2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w), 0.0,
            2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y), 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        let s = Mat4([sc[0], 0.0, 0.0, 0.0, 0.0, sc[1], 0.0, 0.0, 0.0, 0.0, sc[2], 0.0, 0.0, 0.0, 0.0, 1.0]);
        let r = Mat4(rot);
        let t = Mat4([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, tr[0], tr[1], tr[2], 1.0]);
        t.mul(&r).mul(&s)
    }
}

/// Parse a GLB. glTF is Y-up metres; convert to Z-up millimetres when `gltf_yup` is true.
pub fn read_glb(bytes: &[u8], gltf_yup: bool) -> Result<Vec<Mesh>, String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("not a GLB file (bad magic)".into());
    }
    let mut off = 12usize;
    let mut json: Option<serde_json::Value> = None;
    let mut bin: &[u8] = &[];
    while off + 8 <= bytes.len() {
        let len = rd_u32(bytes, off) as usize;
        let kind = rd_u32(bytes, off + 4);
        let start = off + 8;
        let end = start.checked_add(len).ok_or("GLB chunk length overflow")?;
        if end > bytes.len() {
            break;
        }
        if kind == 0x4E4F534A {
            json = Some(serde_json::from_slice(&bytes[start..end]).map_err(|e| format!("GLB JSON: {e}"))?);
        } else if kind == 0x004E4942 {
            bin = &bytes[start..end];
        }
        off = end;
    }
    let json = json.ok_or("GLB has no JSON chunk")?;
    let empty = Vec::new();
    let nodes = json.get("nodes").and_then(|v| v.as_array()).unwrap_or(&empty);
    let meshes = json.get("meshes").and_then(|v| v.as_array()).unwrap_or(&empty);
    let accessors = json.get("accessors").and_then(|v| v.as_array()).unwrap_or(&empty);
    let views = json.get("bufferViews").and_then(|v| v.as_array()).unwrap_or(&empty);
    let scene_nodes: Vec<usize> = json
        .get("scenes")
        .and_then(|s| s.as_array())
        .and_then(|s| s.first())
        .and_then(|s| s.get("nodes"))
        .and_then(|n| n.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as usize)).collect())
        .unwrap_or_default();

    let read_accessor = |idx: usize| -> Result<Vec<f64>, String> {
        let acc = accessors.get(idx).ok_or_else(|| format!("bad accessor {idx}"))?;
        if acc.get("sparse").is_some() {
            return Err("sparse accessors are not supported".into());
        }
        let view = views
            .get(acc.get("bufferView").and_then(|v| v.as_u64()).unwrap_or(0) as usize)
            .ok_or_else(|| format!("bad bufferView for accessor {idx}"))?;
        let base = (view.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0)
            + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0)) as usize;
        let stride = view.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let ctype = acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(5126);
        let ty = acc.get("type").and_then(|v| v.as_str()).unwrap_or("SCALAR");
        let ncomp = match ty {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return Err(format!("unsupported accessor type {ty}")),
        };
        let csize = match ctype {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(format!("unsupported componentType {ctype}")),
        };
        let elem = ncomp * csize;
        let step = if stride == 0 { elem } else { stride };
        let mut out = Vec::with_capacity(count * ncomp);
        for i in 0..count {
            let p = base + i * step;
            if p + elem > bin.len() {
                return Err("GLB accessor exceeds BIN chunk".into());
            }
            for c in 0..ncomp {
                let q = p + c * csize;
                let v = match ctype {
                    5126 => rd_f32(bin, q) as f64,
                    5125 => rd_u32(bin, q) as f64,
                    5123 => u16::from_le_bytes([bin[q], bin[q + 1]]) as f64,
                    5121 => bin[q] as f64,
                    5122 => i16::from_le_bytes([bin[q], bin[q + 1]]) as f64,
                    5120 => bin[q] as i8 as f64,
                    _ => 0.0,
                };
                out.push(v);
            }
        }
        Ok(out)
    };

    let mut out: Vec<Mesh> = Vec::new();
    fn walk(
        idx: usize,
        parent: &Mat4,
        nodes: &[serde_json::Value],
        meshes: &[serde_json::Value],
        read_accessor: &dyn Fn(usize) -> Result<Vec<f64>, String>,
        out: &mut Vec<Mesh>,
        gltf_yup: bool,
        depth: usize,
    ) {
        if depth > 32 {
            return;
        }
        let Some(node) = nodes.get(idx) else { return };
        let local = Mat4::from_trs(node);
        let world = parent.mul(&local);
        if let Some(mi) = node.get("mesh").and_then(|v| v.as_u64()) {
            if let Some(mesh) = meshes.get(mi as usize) {
                let base_name = node
                    .get("name")
                    .and_then(|n| n.as_str())
                    .or_else(|| mesh.get("name").and_then(|n| n.as_str()))
                    .unwrap_or("part")
                    .to_string();
                if let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) {
                    for (pi, prim) in prims.iter().enumerate() {
                        let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                        if mode != 4 {
                            continue;
                        }
                        let Some(pos_idx) = prim.get("attributes").and_then(|a| a.get("POSITION")).and_then(|v| v.as_u64()) else {
                            continue;
                        };
                        let Ok(pos) = read_accessor(pos_idx as usize) else { continue };
                        let mut verts = Vec::with_capacity(pos.len() / 3);
                        for c in pos.chunks_exact(3) {
                            let p = world.apply([c[0], c[1], c[2]]);
                            let (x, y, z) = if gltf_yup {
                                // glTF Y-up (metres) -> Z-up millimetres
                                (p[0] * 1000.0, -p[2] * 1000.0, p[1] * 1000.0)
                            } else {
                                (p[0], p[1], p[2])
                            };
                            verts.push([x, y, z]);
                        }
                        let indices: Vec<usize> = if let Some(ii) = prim.get("indices").and_then(|v| v.as_u64()) {
                            read_accessor(ii as usize).unwrap_or_default().into_iter().map(|v| v as usize).collect()
                        } else {
                            (0..verts.len()).collect()
                        };
                        let mut tris = Vec::new();
                        for t in indices.chunks_exact(3) {
                            if t[0] < verts.len() && t[1] < verts.len() && t[2] < verts.len() {
                                tris.push([t[0], t[1], t[2]]);
                            }
                        }
                        if !tris.is_empty() {
                            let name = if prims.len() > 1 { format!("{base_name}_{pi}") } else { base_name.clone() };
                            out.push(Mesh { name, verts, tris });
                        }
                    }
                }
            }
        }
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for ch in children {
                if let Some(ci) = ch.as_u64() {
                    walk(ci as usize, &world, nodes, meshes, read_accessor, out, gltf_yup, depth + 1);
                }
            }
        }
    }

    for n in scene_nodes {
        walk(n, &Mat4::identity(), nodes, meshes, &read_accessor, &mut out, gltf_yup, 0);
    }
    if out.is_empty() && !nodes.is_empty() {
        // Some exporters omit the scene node list.
        for i in 0..nodes.len() {
            walk(i, &Mat4::identity(), nodes, meshes, &read_accessor, &mut out, gltf_yup, 0);
        }
    }
    if out.is_empty() {
        return Err("GLB contains no triangle meshes".into());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// STL
// ---------------------------------------------------------------------------

pub fn read_stl(bytes: &[u8]) -> Result<Vec<Mesh>, String> {
    if bytes.len() >= 84 {
        let n = rd_u32(bytes, 80) as usize;
        if 84usize.saturating_add(n.saturating_mul(50)) == bytes.len() && n > 0 {
            let mut mesh = Mesh { name: "stl".into(), ..Default::default() };
            let mut off = 84usize;
            for _ in 0..n {
                off += 12; // normal
                let i0 = mesh.verts.len();
                for _ in 0..3 {
                    mesh.verts.push([
                        rd_f32(bytes, off) as f64,
                        rd_f32(bytes, off + 4) as f64,
                        rd_f32(bytes, off + 8) as f64,
                    ]);
                    off += 12;
                }
                off += 2;
                mesh.tris.push([i0, i0 + 1, i0 + 2]);
            }
            return Ok(vec![mesh]);
        }
    }
    // ASCII STL
    let text = String::from_utf8_lossy(bytes);
    let mut mesh = Mesh { name: "stl".into(), ..Default::default() };
    let mut cur: Vec<usize> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("vertex ") {
            let nums: Vec<f64> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if nums.len() >= 3 {
                mesh.verts.push([nums[0], nums[1], nums[2]]);
                cur.push(mesh.verts.len() - 1);
            }
        } else if l.starts_with("endfacet") {
            if cur.len() == 3 {
                mesh.tris.push([cur[0], cur[1], cur[2]]);
            }
            cur.clear();
        }
    }
    if mesh.tris.is_empty() {
        return Err("not a valid STL file".into());
    }
    Ok(vec![mesh])
}

// ---------------------------------------------------------------------------
// OBJ
// ---------------------------------------------------------------------------

pub fn read_obj(text: &str) -> Result<Vec<Mesh>, String> {
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("v ") {
            let nums: Vec<f64> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if nums.len() >= 3 {
                verts.push([nums[0], nums[1], nums[2]]);
            }
        } else if let Some(rest) = l.strip_prefix("f ") {
            let idx: Vec<usize> = rest
                .split_whitespace()
                .filter_map(|tok| tok.split('/').next().and_then(|s| s.parse::<i64>().ok()))
                .map(|v| if v < 0 { (verts.len() as i64 + v) as usize } else { (v - 1) as usize })
                .filter(|&v| v < verts.len())
                .collect();
            if idx.len() >= 3 {
                for k in 1..idx.len() - 1 {
                    tris.push([idx[0], idx[k], idx[k + 1]]);
                }
            }
        }
    }
    if tris.is_empty() {
        return Err("OBJ contains no faces".into());
    }
    Ok(vec![Mesh { name: "obj".into(), verts, tris }])
}