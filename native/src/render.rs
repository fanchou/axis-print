use crate::{fdm::Job, machine};
use bytemuck::{cast_slice, Pod, Zeroable};
use glam::{vec3, Mat4, Vec3};
use rayon::prelude::*;
use serde::Deserialize;
use std::ops::Range;
use wgpu::{self as g, util::DeviceExt};

#[derive(Deserialize)]
#[serde(default)]
pub struct View {
    pub view: usize,
    pub surface: u8,
    pub finish: u8,
    pub pixels: f32,
    pub fast: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub dx: f32,
    pub dy: f32,
    pub door: bool,
    pub ams: bool,
    pub rack_open: bool,
    pub rack_inside: bool,
    #[serde(skip)]
    pub alarm_slot: Option<usize>,
    pub single: bool,
    pub color: usize,
    pub trails: bool,
    pub playing: bool,
    pub dry: [u32; 2],
}
impl Default for View {
    fn default() -> Self {
        Self {
            view: 0,
            surface: 1,
            finish: 0,
            pixels: 0.,
            fast: false,
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            dx: 0.,
            dy: 0.,
            door: false,
            ams: true,
            rack_open: false,
            rack_inside: false,
            alarm_slot: None,
            single: false,
            color: 0,
            trails: false,
            playing: false,
            dry: [0; 2],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Item {
    a: [f32; 4],
    b: [f32; 4],
    col: [f32; 4],
}
impl Item {
    #[cfg(test)]
    pub(crate) fn top_bound(&self) -> f32 {
        self.a[2].max(self.b[2]) + 0.5 * self.a[3].max(self.b[3])
    }
    #[inline]
    pub fn new(a: Vec3, b: Vec3, w: f32, h: f32, c: u32, k: f32) -> Self {
        Self {
            a: a.extend(w).to_array(),
            b: b.extend(h).to_array(),
            col: [
                ((c >> 16) & 255) as f32 / 255.,
                ((c >> 8) & 255) as f32 / 255.,
                (c & 255) as f32 / 255.,
                k,
            ],
        }
    }
}

/// Cache-line-aligned (64-byte) instance record for deposited/travel path segments.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PathItem {
    a: [f32; 4],
    b: [f32; 4],
    col: [u8; 4],
    step_id: f32,
    axis: [u32; 2],
    foot: [u32; 2],
    delta: [u32; 2],
}

#[inline]
fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = bits & 0x007f_ffff;
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (1 - exp);
        return sign | (((m + 0x1000) >> 13) as u16);
    } else if exp >= 31 {
        return sign | 0x7c00;
    }
    let rounded = ((exp as u32) << 10) + ((mant + 0x1000) >> 13);
    sign | (rounded.min(0x7c00) as u16)
}

#[inline]
fn pack_f16x2(a: f32, b: f32) -> u32 {
    (f32_to_f16(a) as u32) | ((f32_to_f16(b) as u32) << 16)
}

struct MeshRanges {
    bevel_box: Range<u32>,
    plain_box: Range<u32>,
    tube: Range<u32>,
    path_main: Range<u32>,
    path_capless: Range<u32>,
    path_shadow: Range<u32>,
}

fn push_oriented_tri(
    verts: &[[f32; 6]],
    idx: &mut Vec<u16>,
    i0: u16,
    i1: u16,
    i2: u16,
    flip: bool,
    hint_n: Option<Vec3>,
) {
    let v0 = verts[i0 as usize];
    let v1 = verts[i1 as usize];
    let v2 = verts[i2 as usize];
    let p0 = vec3(v0[0], v0[1], v0[2]);
    let p1 = vec3(v1[0], v1[1], v1[2]);
    let p2 = vec3(v2[0], v2[1], v2[2]);
    let n = hint_n.unwrap_or_else(|| {
        vec3(
            v0[3] + v1[3] + v2[3],
            v0[4] + v1[4] + v2[4],
            v0[5] + v1[5] + v2[5],
        )
    });
    let cross = (p1 - p0).cross(p2 - p0);
    let ccw = cross.dot(n) >= 0.;
    if ccw != flip {
        idx.extend_from_slice(&[i0, i1, i2]);
    } else {
        idx.extend_from_slice(&[i0, i2, i1]);
    }
}

fn push_quad(
    verts: &mut Vec<[f32; 6]>,
    idx: &mut Vec<u16>,
    v: [[f32; 6]; 4],
    flip: bool,
    hint_n: Option<Vec3>,
) {
    let base = verts.len() as u16;
    verts.extend_from_slice(&v);
    push_oriented_tri(verts, idx, base, base + 1, base + 2, flip, hint_n);
    push_oriented_tri(verts, idx, base, base + 2, base + 3, flip, hint_n);
}

fn primitives() -> (Vec<[f32; 6]>, Vec<u16>, MeshRanges) {
    let mut v: Vec<[f32; 6]> = Vec::new();
    let mut idx: Vec<u16> = Vec::new();
    let vert = |p: Vec3, n: Vec3| [p.x, p.y, p.z, n.x, n.y, n.z];

    // 1. Rounded box (N=3 bevels, indexed, local CCW => world CCW).
    let bevel_start = idx.len() as u32;
    for a in [Vec3::X, Vec3::Y, Vec3::Z] {
        let b = vec3(a.z, a.x, a.y);
        let c = a.cross(b);
        for s in [-1., 1.] {
            let n = a * s;
            push_quad(
                &mut v,
                &mut idx,
                [
                    vert(n - b - c, n),
                    vert(n + b - c, n),
                    vert(n + b + c, n),
                    vert(n - b + c, n),
                ],
                false,
                Some(n),
            );
            for t in [-1., 1.] {
                let p = a * s + b * t;
                const N: i32 = 3;
                let arc = |i: i32, j: i32, u: f32| {
                    (a * s * ((N - i - j) as f32) + b * t * i as f32 + c * u * j as f32).normalize()
                };
                // Edge bevel strip: share vertices along the arc!
                let strip_base = v.len() as u16;
                for i in 0..=N {
                    let ni = arc(i, 0, 0.);
                    v.push(vert(p - c, ni));
                    v.push(vert(p + c, ni));
                }
                for i in 0..N as u16 {
                    let i0 = strip_base + i * 2;
                    let i1 = i0 + 1;
                    let i2 = i0 + 3;
                    let i3 = i0 + 2;
                    // For degenerate p positions (r=0 offset in local space), orient using normal space p + 0.1*n.
                    let n_mid = (arc(i as i32, 0, 0.) + arc(i as i32 + 1, 0, 0.)).normalize();
                    let test_p = |id: u16| {
                        let w = v[id as usize];
                        vec3(w[0] + w[3] * 0.2, w[1] + w[4] * 0.2, w[2] + w[5] * 0.2)
                    };
                    let ccw = (test_p(i1) - test_p(i0))
                        .cross(test_p(i2) - test_p(i0))
                        .dot(n_mid)
                        >= 0.;
                    if ccw {
                        idx.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
                    } else {
                        idx.extend_from_slice(&[i0, i2, i1, i0, i3, i2]);
                    }
                }
                if a == Vec3::X {
                    for u in [-1., 1.] {
                        let corner_p = p + c * u;
                        let mut grid = [[0u16; (N + 1) as usize]; (N + 1) as usize];
                        for i in 0..=N {
                            for j in 0..=(N - i) {
                                grid[i as usize][j as usize] = v.len() as u16;
                                v.push(vert(corner_p, arc(i, j, u)));
                            }
                        }
                        let push_corner_tri =
                            |verts: &[[f32; 6]],
                             indices: &mut Vec<u16>,
                             ia: u16,
                             ib: u16,
                             ic: u16| {
                                let na = vec3(
                                    verts[ia as usize][3],
                                    verts[ia as usize][4],
                                    verts[ia as usize][5],
                                );
                                let nb = vec3(
                                    verts[ib as usize][3],
                                    verts[ib as usize][4],
                                    verts[ib as usize][5],
                                );
                                let nc = vec3(
                                    verts[ic as usize][3],
                                    verts[ic as usize][4],
                                    verts[ic as usize][5],
                                );
                                let ccw = (nb - na).cross(nc - na).dot(na + nb + nc) >= 0.;
                                if ccw {
                                    indices.extend_from_slice(&[ia, ib, ic]);
                                } else {
                                    indices.extend_from_slice(&[ia, ic, ib]);
                                }
                            };
                        for i in 0..N as usize {
                            for j in 0..(N as usize - i) {
                                push_corner_tri(
                                    &v,
                                    &mut idx,
                                    grid[i][j],
                                    grid[i + 1][j],
                                    grid[i][j + 1],
                                );
                                if i + j + 1 < N as usize {
                                    push_corner_tri(
                                        &v,
                                        &mut idx,
                                        grid[i + 1][j],
                                        grid[i + 1][j + 1],
                                        grid[i][j + 1],
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let bevel_box = bevel_start..idx.len() as u32;

    // 2. Plain sharp box (24 verts, 36 indices, local CCW => world CCW).
    let plain_start = idx.len() as u32;
    for a in [Vec3::X, Vec3::Y, Vec3::Z] {
        let b = vec3(a.z, a.x, a.y);
        let c = a.cross(b);
        for s in [-1., 1.] {
            let n = a * s;
            push_quad(
                &mut v,
                &mut idx,
                [
                    vert(n - b - c, n),
                    vert(n + b - c, n),
                    vert(n + b + c, n),
                    vert(n - b + c, n),
                ],
                false,
                Some(n),
            );
        }
    }
    let plain_box = plain_start..idx.len() as u32;

    // 3. Cylinder/tube (count=32, indexed, local CW => world CCW via det=-1).
    let tube_start = idx.len() as u32;
    {
        const COUNT: usize = 32;
        let side_base = v.len() as u16;
        for i in 0..COUNT {
            let a = std::f32::consts::TAU * i as f32 / COUNT as f32;
            let dir = vec3(a.cos(), a.sin(), 0.);
            v.push(vert(dir, dir));
            v.push(vert(dir + Vec3::Z, dir));
        }
        for i in 0..COUNT {
            let next = (i + 1) % COUNT;
            let i0 = side_base + (i * 2) as u16;
            let i1 = side_base + (next * 2) as u16;
            let i2 = i1 + 1;
            let i3 = i0 + 1;
            push_oriented_tri(&v, &mut idx, i0, i1, i2, true, None);
            push_oriented_tri(&v, &mut idx, i0, i2, i3, true, None);
        }
        for z in [0., 1.] {
            let n = Vec3::Z * (z * 2. - 1.);
            let center_i = v.len() as u16;
            v.push(vert(Vec3::Z * z, n));
            let ring_base = v.len() as u16;
            for i in 0..COUNT {
                let a = std::f32::consts::TAU * i as f32 / COUNT as f32;
                v.push(vert(vec3(a.cos(), a.sin(), z), n));
            }
            for i in 0..COUNT {
                let next = (i + 1) % COUNT;
                push_oriented_tri(
                    &v,
                    &mut idx,
                    center_i,
                    ring_base + i as u16,
                    ring_base + next as u16,
                    true,
                    Some(n),
                );
            }
        }
    }
    let tube = tube_start..idx.len() as u32;

    // 4. Swept path main (24 verts, 36 indices, local CW => world CCW via det=-1).
    // Place X and Y faces first (24 indices = capless!) and Z end-caps last (12 indices).
    let path_main_start = idx.len() as u32;
    for a in [Vec3::X, Vec3::Y, Vec3::Z] {
        let b = vec3(a.z, a.x, a.y);
        let c = a.cross(b);
        for s in [-1., 1.] {
            let n = a * s;
            let mk = |dx: f32, dy: f32| {
                let mut p = n + b * dx + c * dy;
                p.z = (p.z + 1.) * 0.5;
                vert(p, n)
            };
            push_quad(
                &mut v,
                &mut idx,
                [mk(-1., -1.), mk(1., -1.), mk(1., 1.), mk(-1., 1.)],
                true,
                Some(n),
            );
        }
    }
    let path_capless = path_main_start..(path_main_start + 24);
    let path_main = path_main_start..idx.len() as u32;

    // 5. Swept path shadow (8 unique vertices, 24 side/top/bottom indices => 4.5x fewer VS & 33% fewer tris!).
    let path_shadow_start = idx.len() as u32;
    {
        let base = v.len() as u16;
        for iz in 0..2 {
            for iy in 0..2 {
                for ix in 0..2 {
                    let p = vec3(ix as f32 * 2. - 1., iy as f32 * 2. - 1., iz as f32);
                    v.push(vert(p, Vec3::ZERO));
                }
            }
        }
        let cid = |ix: u16, iy: u16, iz: u16| base + ix + iy * 2 + iz * 4;
        let faces: [([u16; 4], Vec3); 4] = [
            (
                [cid(0, 0, 0), cid(0, 1, 0), cid(0, 1, 1), cid(0, 0, 1)],
                -Vec3::X,
            ),
            (
                [cid(1, 0, 0), cid(1, 0, 1), cid(1, 1, 1), cid(1, 1, 0)],
                Vec3::X,
            ),
            (
                [cid(0, 0, 0), cid(0, 0, 1), cid(1, 0, 1), cid(1, 0, 0)],
                -Vec3::Y,
            ),
            (
                [cid(0, 1, 0), cid(1, 1, 0), cid(1, 1, 1), cid(0, 1, 1)],
                Vec3::Y,
            ),
        ];
        for (q, n) in faces {
            push_oriented_tri(&v, &mut idx, q[0], q[1], q[2], true, Some(n));
            push_oriented_tri(&v, &mut idx, q[0], q[2], q[3], true, Some(n));
        }
    }
    let path_shadow = path_shadow_start..idx.len() as u32;

    (
        v,
        idx,
        MeshRanges {
            bevel_box,
            plain_box,
            tube,
            path_main,
            path_capless,
            path_shadow,
        },
    )
}

fn tex(d: &g::Device, w: u32, h: u32, n: u32, depth: bool, extra: g::TextureUsages) -> g::Texture {
    d.create_texture(&g::TextureDescriptor {
        label: None,
        size: g::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: n,
        dimension: g::TextureDimension::D2,
        format: if depth {
            g::TextureFormat::Depth32Float
        } else {
            g::TextureFormat::Rgba8Unorm
        },
        usage: g::TextureUsages::RENDER_ATTACHMENT | extra,
        view_formats: &[],
    })
}

#[derive(PartialEq, Eq)]
struct ShadowKey {
    job_gen: u64,
    paths_gen: u64,
    surface: u8,
    light: [u32; 16],
    t_bits: u64,
    view: usize,
    single: bool,
    door: bool,
    ams: bool,
    rack_open: bool,
    rack_inside: bool,
    alarm_slot: Option<usize>,
    dry: [u32; 2],
    fast: bool,
    low: u32,
    high: u32,
}

struct Targets {
    w: u32,
    h: u32,
    bgra: bool,
    depth: g::TextureView,
    ms: g::TextureView,
    scene: g::TextureView,
    light: g::TextureView,
    post: [g::BindGroup; 2],
    out: g::Texture,
    out_view: g::TextureView,
    staging: g::Buffer,
}

pub struct Renderer {
    d: g::Device,
    q: g::Queue,
    // 0: obj depth, 1: obj main opaque, 2: obj glass, 3: path depth, 4: path main
    pipe: [g::RenderPipeline; 7],
    surface_buf: Option<(g::Buffer, u32)>,
    bind_depth: g::BindGroup,
    bind_main: g::BindGroup,
    // 0: contact (R8), 1: resolve RGBA8 (CPU readback), 2: resolve BGRA8 (DXGI GPU surface)
    post: [g::RenderPipeline; 3],
    shadow: g::TextureView,
    uniform: g::Buffer,
    heights: g::Buffer,
    vertices: g::Buffer,
    indices: g::Buffer,
    ranges: MeshRanges,
    walls: Option<Vec<crate::walls::Wall>>,
    paths: Option<(usize, bool, g::Buffer, Vec<u32>)>,
    objs_buf: Option<(g::Buffer, u64)>,
    objs_scratch: Vec<Item>,
    targets: Option<Targets>,
    shadow_key: Option<ShadowKey>,
    tip_cam: Option<(u64, f64, Vec3)>,
    job_gen: u64,
    paths_gen: u64,
    #[cfg(target_os = "windows")]
    d3d12_disabled: bool,
    #[cfg(target_os = "macos")]
    metal_disabled: bool,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[inline]
unsafe fn com_raw_ptr<T>(r: &T) -> *mut std::ffi::c_void {
    debug_assert_eq!(
        std::mem::size_of::<T>(),
        std::mem::size_of::<*mut std::ffi::c_void>()
    );
    *(r as *const T as *const *mut std::ffi::c_void)
}

fn acquire_adapter() -> Option<g::Adapter> {
    // On Windows prefer DX12 for native DXGI/D3D11On12 zero-readback interop;
    // on macOS prefer Metal for native IOSurface zero-readback interop.
    #[cfg(target_os = "windows")]
    let order = [g::Backends::DX12, g::Backends::VULKAN, g::Backends::all()];
    #[cfg(target_os = "macos")]
    let order = [g::Backends::METAL, g::Backends::all()];
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let order = [g::Backends::VULKAN, g::Backends::all()];
    for backends in order {
        let instance = g::Instance::new(&g::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        if let Some(adapter) =
            pollster::block_on(instance.request_adapter(&g::RequestAdapterOptions {
                power_preference: g::PowerPreference::HighPerformance,
                ..Default::default()
            }))
        {
            return Some(adapter);
        }
    }
    None
}

impl Renderer {
    pub fn new() -> Option<Self> {
        let adapter = acquire_adapter()?;
        let (d, q) = pollster::block_on(adapter.request_device(&Default::default(), None)).ok()?;
        let shader = d.create_shader_module(g::include_wgsl!("print.wgsl"));

        let depth_bgl = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("depth_bgl"),
            entries: &[g::BindGroupLayoutEntry {
                binding: 0,
                visibility: g::ShaderStages::VERTEX,
                ty: g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let main_bgl = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("main_bgl"),
            entries: &[
                g::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: g::ShaderStages::VERTEX_FRAGMENT,
                    ty: g::BindingType::Buffer {
                        ty: g::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                g::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Texture {
                        sample_type: g::TextureSampleType::Depth,
                        view_dimension: g::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                g::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Sampler(g::SamplerBindingType::Comparison),
                    count: None,
                },
                g::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Buffer {
                        ty: g::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let depth_layout = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&depth_bgl],
            push_constant_ranges: &[],
        });
        let main_layout = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&main_bgl],
            push_constant_ranges: &[],
        });

        let vert_layout = g::VertexBufferLayout {
            array_stride: 24,
            step_mode: g::VertexStepMode::Vertex,
            attributes: &g::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        };
        let mesh_layout = g::VertexBufferLayout {
            array_stride: 32,
            step_mode: g::VertexStepMode::Vertex,
            attributes: &g::vertex_attr_array![0=>Float32x3,1=>Float32x3,5=>Float32x2],
        };
        let obj_inst_layout = g::VertexBufferLayout {
            array_stride: std::mem::size_of::<Item>() as u64,
            step_mode: g::VertexStepMode::Instance,
            attributes: &g::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4],
        };
        let path_inst_layout = g::VertexBufferLayout {
            array_stride: std::mem::size_of::<PathItem>() as u64,
            step_mode: g::VertexStepMode::Instance,
            attributes: &g::vertex_attr_array![
                2 => Float32x4,
                3 => Float32x4,
                4 => Unorm8x4,
                5 => Float32,
                6 => Uint32x2,
                7 => Uint32x2,
                8 => Uint32x2
            ],
        };

        let make_pipe = |is_path: bool, mode: usize| {
            let mesh = mode >= 3;
            let mode = if mesh { mode - 3 } else { mode };
            // mode: 0 = depth, 1 = opaque main, 2 = glass main
            let entry = match (is_path, mode) {
                (false, 0) => "depth_obj",
                (false, _) => "vs_obj",
                (true, 0) => "depth_path",
                (true, _) => "vs_path",
            };
            let entry = if mesh {
                if mode == 0 {
                    "depth_mesh"
                } else {
                    "vs_mesh"
                }
            } else {
                entry
            };
            let inst_layout = if is_path {
                path_inst_layout.clone()
            } else {
                obj_inst_layout.clone()
            };
            let color_targets = [Some(g::ColorTargetState {
                format: g::TextureFormat::Rgba8Unorm,
                blend: if mode == 2 {
                    Some(g::BlendState::ALPHA_BLENDING)
                } else {
                    None
                },
                write_mask: g::ColorWrites::ALL,
            })];
            d.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: None,
                layout: Some(if mode == 0 {
                    &depth_layout
                } else {
                    &main_layout
                }),
                vertex: g::VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers: &[
                        if mesh {
                            mesh_layout.clone()
                        } else {
                            vert_layout.clone()
                        },
                        inst_layout,
                    ],
                },
                primitive: g::PrimitiveState {
                    cull_mode: if mode == 2 || mesh {
                        None
                    } else {
                        Some(g::Face::Back)
                    },
                    ..Default::default()
                },
                fragment: if mode == 0 {
                    None
                } else {
                    Some(g::FragmentState {
                        module: &shader,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &color_targets,
                    })
                },
                depth_stencil: Some(g::DepthStencilState {
                    format: g::TextureFormat::Depth32Float,
                    depth_write_enabled: mode != 2,
                    depth_compare: if mode == 0 {
                        g::CompareFunction::Less
                    } else {
                        g::CompareFunction::Greater
                    },
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: g::MultisampleState {
                    count: if mode == 0 { 1 } else { 4 },
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
        };

        let pipe = [
            make_pipe(false, 0),
            make_pipe(false, 1),
            make_pipe(false, 2),
            make_pipe(true, 0),
            make_pipe(true, 1),
            make_pipe(false, 3),
            make_pipe(false, 4),
        ];

        let contact = d.create_shader_module(g::include_wgsl!("contact.wgsl"));
        let post = std::array::from_fn(|i| {
            let format = match i {
                0 => g::TextureFormat::R8Unorm,
                1 => g::TextureFormat::Rgba8Unorm,
                _ => g::TextureFormat::Bgra8Unorm,
            };
            d.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some("contact light"),
                layout: None,
                vertex: g::VertexState {
                    module: &contact,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                fragment: Some(g::FragmentState {
                    module: &contact,
                    entry_point: Some(if i == 0 { "contact" } else { "fs" }),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        });
        let shadow = tex(&d, 2048, 2048, 1, true, g::TextureUsages::TEXTURE_BINDING)
            .create_view(&Default::default());
        let sampler = d.create_sampler(&g::SamplerDescriptor {
            compare: Some(g::CompareFunction::LessEqual),
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = d.create_buffer(&g::BufferDescriptor {
            label: None,
            size: 192,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heights = d.create_buffer(&g::BufferDescriptor {
            label: Some("layer schedule"),
            size: 5440 * 4,
            usage: g::BufferUsages::STORAGE | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_depth = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &depth_bgl,
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let bind_main = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &main_bgl,
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::TextureView(&shadow),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: g::BindingResource::Sampler(&sampler),
                },
                g::BindGroupEntry {
                    binding: 3,
                    resource: heights.as_entire_binding(),
                },
            ],
        });
        let (v, idx, ranges) = primitives();
        let vertices = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: None,
            contents: cast_slice(&v),
            usage: g::BufferUsages::VERTEX,
        });
        let indices = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: None,
            contents: cast_slice(&idx),
            usage: g::BufferUsages::INDEX,
        });
        Some(Self {
            d,
            q,
            pipe,
            bind_depth,
            bind_main,
            post,
            shadow,
            uniform,
            heights,
            vertices,
            indices,
            ranges,
            surface_buf: None,
            walls: None,
            paths: None,
            objs_buf: None,
            objs_scratch: Vec::with_capacity(4096),
            targets: None,
            shadow_key: None,
            tip_cam: None,
            job_gen: 1,
            paths_gen: 1,
            #[cfg(target_os = "windows")]
            d3d12_disabled: false,
            #[cfg(target_os = "macos")]
            metal_disabled: false,
        })
    }
    pub fn clear_colors(&mut self) {
        self.paths = None;
        self.shadow_key = None;
        self.paths_gen = self.paths_gen.wrapping_add(1);
    }
    pub fn clear(&mut self) {
        self.walls = None;
        self.surface_buf = None;
        self.paths = None;
        self.shadow_key = None;
        self.tip_cam = None;
        self.job_gen = self.job_gen.wrapping_add(1);
        self.paths_gen = self.paths_gen.wrapping_add(1);
    }

    fn ensure_paths(&mut self, j: &Job, v: &View) {
        if self
            .paths
            .as_ref()
            .is_some_and(|a| a.0 == v.color && a.1 == v.trails)
        {
            return;
        }
        let walls = self.walls.get_or_insert_with(|| crate::walls::build(j));
        let steps = &j.steps;
        let n = steps.len();
        let color_mode = v.color;
        let show_trails = v.trails;
        let max_z = j.span[1].z.max(1.);

        // Mark visible steps & build prefix-sum offsets, then pack 64-byte PathItems in parallel!
        let mut offsets = Vec::with_capacity(n + 1);
        offsets.push(0u32);
        let mut count = 0u32;
        for (i, s) in steps.iter().enumerate() {
            let show = s.volume > 0.
                || show_trails && s.mode == "空移"
                || color_mode == 4 && s.risk
                || color_mode == 8 && j.metrics.get(i).is_some_and(|m| m[2] > 0.);
            if show {
                count += 1;
            }
            offsets.push(count);
        }
        let mut items = vec![PathItem::zeroed(); count as usize];
        let build_item = |i: usize| -> PathItem {
            let s = &steps[i];
            let metrics = j.metrics.get(i).copied().unwrap_or_default();
            let width = if s.volume > 0. { s.width } else { 0.3 };
            let color = if color_mode == 8 {
                if s.volume > 0. {
                    0x49596a
                } else {
                    ramp(metrics[2] / 100.)
                }
            } else if color_mode == 5 {
                if s.support {
                    0x14dabb
                } else {
                    0x8d9aaa
                }
            } else if color_mode == 4 {
                if s.risk {
                    0xff3c23
                } else {
                    0x7799b4
                }
            } else if s.volume == 0. {
                0x3787de
            } else {
                match color_mode {
                    6 => ramp(metrics[0] / 250.),
                    7 => ramp(metrics[1] / 100.),
                    1 => ramp(s.speed / 300.),
                    2 => ramp(s.b.z / max_z),
                    3 => ramp(s.volume * s.speed / s.a.distance(s.b) / 40.),
                    _ => j.colors[s.tool],
                }
            };
            let overlay = color_mode == 8 && s.volume == 0.;
            let center = vec3(165., 160., if overlay { -0.24 } else { 0. });
            let a = s.a - center;
            let b = s.b - center;
            let mut h = if s.volume > 0. { s.height } else { 0.2 };
            let w_wall = &walls[i];
            let ax = w_wall.axis;
            if s.support && s.volume > 0. && (ax[0] != 0. || ax[1] != 0.) {
                h = -h;
            }
            let lxy = w_wall.lower_xy;
            let la = w_wall.lower_axis;
            let guide = j
                .surface
                .as_ref()
                .map(|m| m.normals[i])
                .filter(|n| n[0].length_squared() > 0.5 && n[1].length_squared() > 0.5);
            let mut item = PathItem {
                a: [a.x, a.y, a.z, width],
                b: [b.x, b.y, b.z, h],
                col: [
                    ((color >> 16) & 255) as u8,
                    ((color >> 8) & 255) as u8,
                    (color & 255) as u8,
                    (if w_wall.matched_below { 1 } else { 0 })
                        | (if w_wall.matched_above { 2 } else { 0 }),
                ],
                step_id: i as f32 + 10.,
                axis: [pack_f16x2(ax[0], ax[1]), pack_f16x2(ax[2], ax[3])],
                foot: [pack_f16x2(la[0], la[1]), pack_f16x2(la[2], la[3])],
                delta: [
                    pack_f16x2(lxy[0] - a.x, lxy[1] - a.y),
                    pack_f16x2(lxy[2] - b.x, lxy[3] - b.y),
                ],
            };
            // Mesh paths never bend the lower vertices. Reuse that payload for
            // the two interpolated section normals, keeping 64 B per instance.
            if let Some([a, b]) = guide {
                item.col[3] = 4;
                item.foot = [pack_f16x2(a.x, a.y), pack_f16x2(b.x, b.y)];
                item.delta = [pack_f16x2(a.z, b.z), 0];
            }
            item
        };

        if n >= 8192 {
            let items_ptr = items.as_mut_ptr() as usize;
            let num_chunks = rayon::current_num_threads().clamp(1, 32);
            let chunk = n.div_ceil(num_chunks);
            (0..num_chunks).into_par_iter().for_each(|ci| {
                let lo = ci * chunk;
                let hi = (lo + chunk).min(n);
                let dst = items_ptr as *mut PathItem;
                for i in lo..hi {
                    let o0 = offsets[i];
                    if offsets[i + 1] != o0 {
                        // SAFETY: visible indices map to unique offsets `o0`.
                        unsafe {
                            *dst.add(o0 as usize) = build_item(i);
                        }
                    }
                }
            });
        } else {
            for i in 0..n {
                let o0 = offsets[i];
                if offsets[i + 1] != o0 {
                    items[o0 as usize] = build_item(i);
                }
            }
        }

        let buf = self.d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: None,
            contents: cast_slice(&items),
            usage: g::BufferUsages::VERTEX,
        });
        self.paths = Some((v.color, v.trails, buf, offsets));
        self.shadow_key = None;
        self.paths_gen = self.paths_gen.wrapping_add(1);
    }

    fn render_passes(
        &mut self,
        j: &Job,
        t: f64,
        v: &View,
        w: u32,
        h: u32,
        bgra: bool,
    ) -> Result<g::CommandEncoder, String> {
        let mode = if v.view == 4
            && v.color == 0
            && !v.trails
            && !v.single
            && t >= j.total
            && j.surface.is_some()
            && (v.surface == 2 || !j.blocked && !j.incomplete)
        {
            v.surface.min(2)
        } else {
            0
        };
        if mode != 0 && self.surface_buf.is_none() {
            let m = j.surface.as_ref().unwrap();
            let b = self.d.create_buffer_init(&g::util::BufferInitDescriptor {
                label: Some("smooth mesh"),
                contents: cast_slice(&m.vertices),
                usage: g::BufferUsages::VERTEX,
            });
            self.surface_buf = Some((b, m.vertices.len() as u32));
            debug_assert!(m.levels.len() <= 5440);
            self.q.write_buffer(&self.heights, 0, cast_slice(&m.levels));
        }
        self.ensure_paths(j, v);
        let (_, _, paths, offsets) = self.paths.as_ref().unwrap();
        let (i, f, pos, _) = j.at(t);
        let step = j.steps[i];
        let (low, high) = if v.single && step.layer > 0 {
            let layer_start = j.layers[step.layer - 1];
            let low = offsets[layer_start];
            // When positioned right at the start of a layer (e.g. via layer stepper or gotoLayer),
            // render the complete cross-section of that layer instead of a single invisible dot.
            let high = if i == layer_start {
                let layer_end = if step.layer < j.layers.len() {
                    j.layers[step.layer]
                } else {
                    j.steps.len()
                };
                offsets[layer_end]
            } else {
                offsets[i + 1]
            };
            (low, high)
        } else {
            (0, offsets[i + 1])
        };
        let tip = vec3(pos.x - 165., pos.y - 160., 0.);
        let cam_tip = if v.view == 2 {
            if !v.playing {
                self.tip_cam = Some((self.job_gen, t, tip));
                tip
            } else {
                match self.tip_cam {
                    Some((gen, last_t, prev)) if gen == self.job_gen => {
                        let dt_sim = (t - last_t).abs();
                        if dt_sim <= 1e-6 {
                            prev
                        } else {
                            // At high playback speeds (e.g. 16x-512x), track a sliding
                            // time-window centroid so rapid circular/zigzag extrusion never
                            // shakes the nozzle camera; at <=2x follow the nozzle smoothly 1:1.
                            let win = if dt_sim > 0.08 {
                                (dt_sim * 6.0).clamp(0.5, 8.0)
                            } else {
                                0.0
                            };
                            let goal = if win > 0.0 {
                                const SAMPLES: usize = 12;
                                let mut sum = Vec3::ZERO;
                                for k in 0..SAMPLES {
                                    let ts = (t - win * (k as f64) / (SAMPLES as f64)).max(0.0);
                                    let (_, _, p, _) = j.at(ts);
                                    sum += vec3(p.x - 165., p.y - 160., 0.);
                                }
                                sum / SAMPLES as f32
                            } else {
                                tip
                            };
                            let alpha = if dt_sim > 0.08 { 0.08 } else { 0.24 };
                            let next = prev.lerp(goal, alpha);
                            self.tip_cam = Some((self.job_gen, t, next));
                            next
                        }
                    }
                    _ => {
                        self.tip_cam = Some((self.job_gen, t, tip));
                        tip
                    }
                }
            }
        } else {
            self.tip_cam = None;
            tip
        };
        let (mut target, size) = match v.view {
            1 => (
                vec3(0., 0., if v.ams { 79. } else { -105. }),
                if v.ams { 1245. } else { 820. },
            ),
            2 => (cam_tip - Vec3::Z * 5., 108.),
            3 => (vec3(0., 0., -pos.z), 440.),
            4 => (
                (j.span[0] + j.span[1]) * 0.5 - vec3(165., 160., pos.z),
                ((j.span[1] - j.span[0]).max_element() * 1.6).max(18.),
            ),
            5 if v.rack_inside => (vec3(0., -205., 84.), 245.),
            5 if v.rack_open => (vec3(0., -165., 63.), 252.),
            5 => (vec3(0., -208., 158.), 377.),
            6 => (vec3(0., 0., 423.), 820.),
            _ => {
                let extra = (j.span[1].z - 155.).clamp(0., 170.);
                (vec3(0., -42., 55. - extra * 0.46), 609. + extra * 1.24)
            }
        };
        let aspect = w as f32 / h as f32;
        let size = size / v.zoom.clamp(0.15, 20.)
            * (if v.view == 5 && (v.rack_open || v.rack_inside) {
                (1.96 / aspect).max(1.)
            } else if v.view == 5 {
                (1.42 / aspect).max(1.)
            } else {
                1. / aspect.min(1.)
            });
        let (s, c) = v.yaw.sin_cos();
        let (sn, cs) = v.pitch.sin_cos();
        let dir = vec3(s * cs, -c * cs, sn);
        let right = vec3(c, s, 0.);
        target += size * (right * v.dx + dir.cross(right) * v.dy);
        let travel = match v.view {
            1 => 2.35,
            2 => 5.,
            3 => 5.,
            4 => 3.4,
            5 => 3.,
            6 => 2.15,
            _ => 4.,
        };
        let optical = (v.zoom / travel).max(1.) * if v.view == 0 { 1.8 } else { 1. };
        let eye = target + dir * size * 1.95 * optical;
        let fovy = 2. * ((0.251_f32).tan() / optical).atan();
        let vp = Mat4::perspective_infinite_reverse_rh(fovy, aspect, 0.5)
            * Mat4::look_at_rh(eye, target, Vec3::Z);
        let l = if v.view == 1 || v.view == 6 {
            760.
        } else {
            330.
        };
        let light = Mat4::orthographic_rh(-l, l, -l, l, 1., 4000.)
            * Mat4::look_at_rh(target + vec3(-720., -960., 1500.), target, Vec3::Z);
        let light_cols = light.to_cols_array();
        let mut uniform_data = [0f32; 48];
        uniform_data[0..16].copy_from_slice(&vp.to_cols_array());
        uniform_data[16..32].copy_from_slice(&light_cols);
        uniform_data[32..36].copy_from_slice(
            &eye.extend(v.view as f32 + if v.fast { 16. } else { 0. })
                .to_array(),
        );
        uniform_data[36..40].copy_from_slice(&[
            i as f32,
            f,
            pos.z,
            (if v.pixels > 0. { v.pixels } else { h as f32 }) * optical,
        ]);
        uniform_data[40..44].copy_from_slice(
            &tip.extend(if v.single || j.surface.is_some() {
                0.
            } else {
                1.
            })
            .to_array(),
        );
        uniform_data[44..48].copy_from_slice(&[
            v.finish.min(3) as f32,
            j.surface.as_ref().map_or(0., |m| m.levels.len() as f32),
            if v.single || v.color != 0 { 0. } else { 1. },
            j.surface.as_ref().map_or(0., |m| m.bead_radius),
        ]);
        self.q
            .write_buffer(&self.uniform, 0, cast_slice(&uniform_data));

        // Build machine mesh and partition small-radius boxes to sharp 24-vert boxes.
        let mesh = machine::build(j, t, v);
        self.objs_scratch.clear();
        // Beveled boxes first, then plain sharp boxes, then tubes, then glass.
        for &item in &mesh.boxes {
            if item.a[3] < -0.45 {
                self.objs_scratch.push(item);
            }
        }
        let bevel_end = self.objs_scratch.len() as u32;
        for &item in &mesh.boxes {
            if item.a[3] >= -0.45 {
                self.objs_scratch.push(item);
            }
        }
        let boxes_end = self.objs_scratch.len() as u32;
        self.objs_scratch.extend_from_slice(&mesh.tubes);
        let solid_end = self.objs_scratch.len() as u32;
        self.objs_scratch.extend_from_slice(&mesh.glass);
        let all_end = self.objs_scratch.len() as u32;
        if mode != 0 {
            let offset = if mode == 1 {
                j.applied[0]
            } else {
                glam::Vec2::ZERO
            };
            self.objs_scratch.push(Item::new(
                offset.extend(-pos.z),
                Vec3::ZERO,
                0.,
                0.,
                j.colors[0],
                if mode == 1 { 11. } else { 10. },
            ));
        }

        let objs_bytes = cast_slice(&self.objs_scratch);
        let need_size = (objs_bytes.len() as u64).max(64);
        if self
            .objs_buf
            .as_ref()
            .is_none_or(|(_, cap)| *cap < need_size)
        {
            let cap = need_size.next_power_of_two().max(65536);
            let buf = self.d.create_buffer(&g::BufferDescriptor {
                label: None,
                size: cap,
                usage: g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.objs_buf = Some((buf, cap));
        }
        let objs = &self.objs_buf.as_ref().unwrap().0;
        if !objs_bytes.is_empty() {
            self.q.write_buffer(objs, 0, objs_bytes);
        }

        let d = &self.d;
        if self
            .targets
            .as_ref()
            .is_none_or(|a| a.w != w || a.h != h || a.bgra != bgra)
        {
            self.targets = None;
            let empty = g::TextureUsages::empty();
            let sampled = g::TextureUsages::TEXTURE_BINDING;
            let depth = tex(d, w, h, 4, true, sampled).create_view(&Default::default());
            let scene = tex(d, w, h, 1, false, sampled).create_view(&Default::default());
            let light_tex = d
                .create_texture(&g::TextureDescriptor {
                    label: Some("local visibility"),
                    size: g::Extent3d {
                        width: w.div_ceil(2),
                        height: h.div_ceil(2),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: g::TextureDimension::D2,
                    format: g::TextureFormat::R8Unorm,
                    usage: g::TextureUsages::RENDER_ATTACHMENT | sampled,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            let post = std::array::from_fn(|idx| {
                let entries = [
                    g::BindGroupEntry {
                        binding: 1,
                        resource: g::BindingResource::TextureView(&depth),
                    },
                    g::BindGroupEntry {
                        binding: 0,
                        resource: g::BindingResource::TextureView(&scene),
                    },
                    g::BindGroupEntry {
                        binding: 2,
                        resource: g::BindingResource::TextureView(&light_tex),
                    },
                ];
                let pipe_idx = if idx == 0 {
                    0
                } else if bgra {
                    2
                } else {
                    1
                };
                d.create_bind_group(&g::BindGroupDescriptor {
                    label: None,
                    layout: &self.post[pipe_idx].get_bind_group_layout(0),
                    entries: &entries[..1 + 2 * idx],
                })
            });
            let out_tex = d.create_texture(&g::TextureDescriptor {
                label: Some("frame_out"),
                size: g::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: if bgra {
                    g::TextureFormat::Bgra8Unorm
                } else {
                    g::TextureFormat::Rgba8Unorm
                },
                usage: g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let out_view = out_tex.create_view(&Default::default());
            let staging_size = if bgra { 64 } else { (w * h * 4) as u64 };
            self.targets = Some(Targets {
                w,
                h,
                bgra,
                depth,
                scene,
                light: light_tex,
                post,
                ms: tex(d, w, h, 4, false, empty).create_view(&Default::default()),
                out: out_tex,
                out_view,
                staging: d.create_buffer(&g::BufferDescriptor {
                    label: None,
                    size: staging_size,
                    usage: g::BufferUsages::MAP_READ | g::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            });
        }

        let skey = ShadowKey {
            job_gen: self.job_gen,
            paths_gen: self.paths_gen,
            surface: mode,
            light: light_cols.map(f32::to_bits),
            t_bits: t.to_bits(),
            view: v.view,
            single: v.single,
            door: v.door,
            ams: v.ams,
            rack_open: v.rack_open,
            rack_inside: v.rack_inside,
            alarm_slot: v.alarm_slot,
            dry: v.dry,
            fast: v.fast,
            low,
            high,
        };
        let need_shadow = self.shadow_key.as_ref() != Some(&skey);
        if need_shadow {
            self.shadow_key = Some(skey);
        }

        let a = self.targets.as_ref().unwrap();
        let mut enc = d.create_command_encoder(&Default::default());

        // Pass 0: Shadow Map (skipped completely when cached during orbit/zoom!).
        if need_shadow {
            let mut pass = enc.begin_render_pass(&g::RenderPassDescriptor {
                label: None,
                color_attachments: &[],
                depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                    view: &self.shadow,
                    depth_ops: Some(g::Operations {
                        load: g::LoadOp::Clear(1.),
                        store: g::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), g::IndexFormat::Uint16);
            if solid_end > 0 {
                pass.set_pipeline(&self.pipe[0]);
                pass.set_bind_group(0, &self.bind_depth, &[]);
                pass.set_vertex_buffer(1, objs.slice(..));
                if bevel_end > 0 {
                    pass.draw_indexed(self.ranges.bevel_box.clone(), 0, 0..bevel_end);
                }
                if boxes_end > bevel_end {
                    pass.draw_indexed(self.ranges.plain_box.clone(), 0, bevel_end..boxes_end);
                }
                if solid_end > boxes_end {
                    pass.draw_indexed(self.ranges.tube.clone(), 0, boxes_end..solid_end);
                }
            }
            if mode != 0 {
                let (vb, count) = self.surface_buf.as_ref().unwrap();
                pass.set_pipeline(&self.pipe[5]);
                pass.set_bind_group(0, &self.bind_depth, &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_vertex_buffer(1, objs.slice(..));
                pass.draw(0..*count, all_end..all_end + 1);
                pass.set_vertex_buffer(0, self.vertices.slice(..));
            } else if low < high && v.view < 5 {
                pass.set_pipeline(&self.pipe[3]);
                pass.set_bind_group(0, &self.bind_depth, &[]);
                pass.set_vertex_buffer(1, paths.slice(..));
                pass.draw_indexed(self.ranges.path_shadow.clone(), 0, low..high);
            }
        }

        // Pass 1: Main 4x MSAA Scene Pass.
        {
            let colors = [Some(g::RenderPassColorAttachment {
                view: &a.ms,
                resolve_target: Some(&a.scene),
                ops: g::Operations {
                    load: g::LoadOp::Clear(g::Color {
                        r: 0.072,
                        g: 0.087,
                        b: 0.11,
                        a: 1.,
                    }),
                    store: g::StoreOp::Discard,
                },
            })];
            let mut pass = enc.begin_render_pass(&g::RenderPassDescriptor {
                label: None,
                color_attachments: &colors,
                depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                    view: &a.depth,
                    depth_ops: Some(g::Operations {
                        load: g::LoadOp::Clear(0.),
                        store: g::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), g::IndexFormat::Uint16);
            if solid_end > 0 {
                pass.set_pipeline(&self.pipe[1]);
                pass.set_bind_group(0, &self.bind_main, &[]);
                pass.set_vertex_buffer(1, objs.slice(..));
                if bevel_end > 0 {
                    pass.draw_indexed(self.ranges.bevel_box.clone(), 0, 0..bevel_end);
                }
                if boxes_end > bevel_end {
                    pass.draw_indexed(self.ranges.plain_box.clone(), 0, bevel_end..boxes_end);
                }
                if solid_end > boxes_end {
                    pass.draw_indexed(self.ranges.tube.clone(), 0, boxes_end..solid_end);
                }
            }
            if mode != 0 {
                let (vb, count) = self.surface_buf.as_ref().unwrap();
                pass.set_pipeline(&self.pipe[6]);
                pass.set_bind_group(0, &self.bind_main, &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_vertex_buffer(1, objs.slice(..));
                pass.draw(0..*count, all_end..all_end + 1);
                pass.set_vertex_buffer(0, self.vertices.slice(..));
            } else if low < high && v.view < 5 {
                pass.set_pipeline(&self.pipe[4]);
                pass.set_bind_group(0, &self.bind_main, &[]);
                pass.set_vertex_buffer(1, paths.slice(..));
                if high > low + 1 {
                    pass.draw_indexed(self.ranges.path_capless.clone(), 0, low..high - 1);
                }
                pass.draw_indexed(self.ranges.path_main.clone(), 0, high - 1..high);
            }
            if all_end > solid_end {
                pass.set_pipeline(&self.pipe[2]);
                pass.set_bind_group(0, &self.bind_main, &[]);
                pass.set_vertex_buffer(1, objs.slice(..));
                pass.draw_indexed(self.ranges.bevel_box.clone(), 0, solid_end..all_end);
            }
        }

        // Pass 2 & 3: Screen-space contact shadow + cross-bilateral resolve.
        for (idx, view) in [&a.light, &a.out_view].into_iter().enumerate() {
            let mut pass = enc.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("contact and resolve"),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color::WHITE),
                        store: g::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let pipe_idx = if idx == 0 {
                0
            } else if bgra {
                2
            } else {
                1
            };
            pass.set_pipeline(&self.post[pipe_idx]);
            pass.set_bind_group(0, &a.post[idx], &[]);
            pass.draw(0..3, 0..1);
        }
        Ok(enc)
    }

    pub fn draw(
        &mut self,
        j: &Job,
        t: f64,
        v: &View,
        w: u32,
        h: u32,
        out: &mut [u8],
    ) -> Result<(), String> {
        let mut enc = self.render_passes(j, t, v, w, h, false)?;
        let a = self.targets.as_ref().unwrap();
        enc.copy_texture_to_buffer(
            a.out.as_image_copy(),
            g::TexelCopyBufferInfo {
                buffer: &a.staging,
                layout: g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
            },
            a.out.size(),
        );
        self.q.submit([enc.finish()]);
        let slice = a.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        slice.map_async(g::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        // Direct GPU fence wait (wakes in microseconds instead of sleeping on Windows timer tick).
        self.d.poll(g::Maintain::Wait);
        match rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                self.targets = None;
                return Err(format!("GPU 回读失败 {e}"));
            }
            Err(_) => {
                self.targets = None;
                return Err("GPU 回读超时，请重载任务".into());
            }
        }
        out.copy_from_slice(&slice.get_mapped_range());
        a.staging.unmap();
        Ok(())
    }

    #[cfg(target_os = "windows")]
    pub fn draw_d3d12<F>(
        &mut self,
        j: &Job,
        t: f64,
        v: &View,
        w: u32,
        h: u32,
        present: F,
    ) -> Result<bool, String>
    where
        F: FnOnce(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void) -> bool,
    {
        if self.d3d12_disabled {
            return Ok(false);
        }
        let Some((raw_dev, raw_queue)) = (unsafe {
            self.d.as_hal::<g::hal::api::Dx12, _, _>(|dev| {
                dev.map(|d| (com_raw_ptr(d.raw_device()), com_raw_ptr(d.raw_queue())))
            })
        }) else {
            self.d3d12_disabled = true;
            return Ok(false);
        };
        let enc = self.render_passes(j, t, v, w, h, true)?;
        let sub = self.q.submit([enc.finish()]);
        // Wait for wgpu render passes to finish before D3D11On12 copies the
        // completed offscreen target into the persistent DXGI shared surface.
        self.d.poll(g::Maintain::WaitForSubmissionIndex(sub));
        let raw_res = unsafe {
            self.targets
                .as_ref()
                .unwrap()
                .out
                .as_hal::<g::hal::api::Dx12, _, _>(|tex| tex.map(|t| com_raw_ptr(t.raw_resource())))
        };
        if let Some(res) = raw_res {
            if present(raw_dev, raw_queue, res) {
                return Ok(true);
            }
        }
        self.d3d12_disabled = true;
        Ok(false)
    }

    #[cfg(target_os = "macos")]
    pub fn draw_metal<F>(
        &mut self,
        j: &Job,
        t: f64,
        v: &View,
        w: u32,
        h: u32,
        present: F,
    ) -> Result<bool, String>
    where
        F: FnOnce(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void) -> bool,
    {
        if self.metal_disabled {
            return Ok(false);
        }
        let Some(raw_dev) = (unsafe {
            self.d.as_hal::<g::hal::api::Metal, _, _>(|dev| {
                dev.map(|d| {
                    let guard = d.raw_device().lock();
                    com_raw_ptr(&*guard)
                })
            })
        }) else {
            self.metal_disabled = true;
            return Ok(false);
        };
        let enc = self.render_passes(j, t, v, w, h, true)?;
        let sub = self.q.submit([enc.finish()]);
        self.d.poll(g::Maintain::WaitForSubmissionIndex(sub));
        let raw_tex = unsafe {
            self.targets
                .as_ref()
                .unwrap()
                .out
                .as_hal::<g::hal::api::Metal, _, _>(|tex| tex.map(|t| com_raw_ptr(t.raw_handle())))
        };
        if let Some(tex) = raw_tex {
            if present(raw_dev, std::ptr::null_mut(), tex) {
                return Ok(true);
            }
        }
        self.metal_disabled = true;
        Ok(false)
    }
}

#[inline]
fn ramp(t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    ((255. * t) as u32) * 65536
        + ((220. - 160. * (2. * t - 1.).abs()) as u32) * 256
        + (255. * (1. - t)) as u32
}
