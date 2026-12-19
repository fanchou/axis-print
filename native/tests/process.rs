use axis_print_engine::{
    fdm::Job,
    generate::{slice, Profile},
};
use serde_json::json;

fn part(stl: &[u8], support: bool, retract: f32) -> Job {
    let p = Profile {
        height: 0.2,
        support,
        retract,
        ..Default::default()
    };
    let mut j = Job::simulation(&slice(stl, &p).unwrap(), &p).unwrap();
    j.assess(&json!(["PLA"]));
    j
}

#[test]
fn support_changes_real_paths_and_retraction_conserves_volume() {
    for bytes in [
        include_bytes!("../../examples/bridge.stl").as_slice(),
        include_bytes!("../../examples/cantilever.stl").as_slice(),
        include_bytes!("../../examples/four-post.stl").as_slice(),
    ] {
        let original = part(bytes, false, 0.);
        let supported = part(bytes, true, 0.);
        let retract = part(bytes, true, 0.8);
        assert!(original.warn_count > 0);
        assert_eq!(supported.warn_count, 0);
        assert!(!supported.blocked && !retract.blocked);
        let volume = supported.quality["support"][0].as_f64().unwrap();
        assert!(volume > 0. && (supported.usage[0] - original.usage[0] - volume).abs() < 1e-4);
        assert_eq!(supported.usage, retract.usage);
        assert!(retract.total > supported.total && supported.total > original.total);
        assert!(
            retract.quality["peaks"][2].as_f64().unwrap()
                < supported.quality["peaks"][2].as_f64().unwrap()
        );
        let reload = Job::simulation(&retract.code.join("\n"), &Profile::default()).unwrap();
        assert_eq!(reload.usage, retract.usage);
        assert_eq!(
            reload
                .steps
                .iter()
                .filter(|s| s.support && s.volume > 0.)
                .count() as u64,
            retract.quality["supportSegments"].as_u64().unwrap()
        );
    }
}
#[test]
fn bed_only_no_support_under_solid() {
    let wall = include_bytes!("../../examples/straight-wall.stl");
    assert_eq!(part(wall, true, 0.).code, part(wall, false, 0.).code);
    let j = part(include_bytes!("../../examples/bridge.stl"), true, 0.);
    for s in j.steps.iter().filter(|s| s.support && s.volume > 0.) {
        assert!(s.b.z <= 21.81 && s.a.x > 143. && s.b.x < 187. && s.a.x < 187. && s.b.x > 143.);
    }
}
#[test]
fn fan_and_stock_update_metrics_without_changing_geometry() {
    let model = |fan| {
        let mut j=Job::simulation(&format!("M109 S220\nM83\nM106 S{fan}\nG0 X35 Y50 Z0.2\nG1 X80 E1 F1500\nG0 X200\nG1 X250 E2"),&Profile::default()).unwrap();
        j.assess(&json!(["PLA"]));
        j
    };
    let mut j = model(255);
    let off = model(0);
    assert_eq!(off.usage, j.usage);
    assert!(off.quality["peaks"][0].as_f64().unwrap() > j.quality["peaks"][0].as_f64().unwrap());
    let before = j.quality.clone();
    let t = j.total;
    j.assess(&json!(["ABS"]));
    assert_eq!(t, j.total);
    assert_eq!(j.usage, off.usage);
    assert_eq!(j.quality["outside"], 2);
    assert_eq!(before["outside"], 0);
    assert!(before["peaks"][1].as_f64().unwrap() < j.quality["peaks"][1].as_f64().unwrap());
}

// Rectangular shells with consistent winding. Each pair of rings is a wall.
fn shell_mesh(sealed: bool, wall: f32) -> Vec<u8> {
    let mut bytes = vec![0u8; 84];
    let mut panel = |a: [f32; 3], b, c, d| {
        for tri in [[a, b, c], [a, c, d]] {
            bytes.extend([0; 12]);
            for value in tri.into_iter().flatten() {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend([0; 2]);
        }
    };
    let ring = |s: f32, z: f32| [[-s, -s, z], [s, -s, z], [s, s, z], [-s, s, z]];
    let a = ring(14., 0.);
    let b = ring(14., 8.);
    let c = ring(14. - wall, if sealed { 1. } else { 0. });
    let d = ring(14. - wall, if sealed { 7. } else { 8. });
    for k in 0..4 {
        let t = (k + 1) % 4;
        panel(a[k], a[t], b[t], b[k]);
        panel(c[t], c[k], d[k], d[t]);
        if !sealed {
            panel(a[t], a[k], c[k], c[t]);
            panel(b[k], b[t], d[t], d[k]);
        }
    }
    if sealed {
        for [a, b, c, d] in [a, b, c, d].into_iter().enumerate().map(|(k, mut r)| {
            if k == 0 || k == 3 {
                r.reverse();
            }
            r
        }) {
            panel(a, b, c, d);
        }
    }
    let n = ((bytes.len() - 84) / 50) as u32;
    bytes[80..84].copy_from_slice(&n.to_le_bytes());
    bytes
}

#[test]
fn through_hole_and_thin_wall_stay_open() {
    for width in [0.8, 4.] {
        let mesh = shell_mesh(false, width);
        let j = part(&mesh, true, 0.8);
        assert_eq!(j.layers.len(), 40);
        assert_eq!(j.quality["supportSegments"], 0);
        assert_eq!(j.warn_count, 0);
        for s in j.steps.iter().filter(|s| s.volume > 0.) {
            // Both endpoints must be on the same side of the square opening.
            let lim = 14. - width - 0.001;
            assert!(
                s.a.x.min(s.b.x) >= 165. + lim
                    || s.a.x.max(s.b.x) <= 165. - lim
                    || s.a.y.min(s.b.y) >= 160. + lim
                    || s.a.y.max(s.b.y) <= 160. - lim
            );
        }
    }
}

#[test]
fn internal_ceiling_remains_unsupported_and_reported() {
    let mesh = shell_mesh(true, 3.);
    let base = part(&mesh, false, 0.);
    let j = part(&mesh, true, 0.);
    assert_eq!(j.quality["supportSegments"], 0);
    assert_eq!(base.code, j.code);
    assert!(j.warn_count > 0 && !j.blocked);
}

fn encode_stl(tris: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut bytes = vec![0u8; 84];
    bytes[80..84].copy_from_slice(&(tris.len() as u32).to_le_bytes());
    for tri in tris {
        bytes.extend([0u8; 12]);
        for v in tri.iter().flatten() {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend([0u8; 2]);
    }
    bytes
}

fn push_box(tris: &mut Vec<[[f32; 3]; 3]>, lo: [f32; 3], hi: [f32; 3]) {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    let faces = [
        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]],
        [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
    ];
    for [a, b, c, d] in faces {
        tris.push([a, b, c]);
        tris.push([a, c, d]);
    }
}

#[test]
fn cad_slivers_and_pinched_edges_slice_cleanly() {
    // Box with duplicate-vertex needle triangles (as exported by CAD fillets/seams).
    let mut tris = Vec::new();
    push_box(&mut tris, [0., 0., 0.], [16., 16., 6.]);
    tris.push([[0., 0., 0.], [0., 0., 0.], [16., 0., 0.]]);
    tris.push([[16., 16., 6.], [16., 16., 6.], [0., 16., 6.]]);
    let j_sliver = part(&encode_stl(&tris), true, 0.8);
    assert_eq!(j_sliver.layers.len(), 30);
    assert_eq!(j_sliver.warn_count, 0);
    assert!(!j_sliver.blocked);

    // Two solid boxes meeting along a shared vertical edge (balanced degree-4 CAD edge).
    let mut pinched = Vec::new();
    push_box(&mut pinched, [0., 0., 0.], [10., 10., 6.]);
    push_box(&mut pinched, [10., 10., 0.], [20., 20., 6.]);
    let j_pinched = part(&encode_stl(&pinched), true, 0.8);
    assert_eq!(j_pinched.layers.len(), 30);
    assert_eq!(j_pinched.warn_count, 0);
    assert!(!j_pinched.blocked);
}

#[test]
fn intermediate_plateau_gets_solid_top_skin() {
    // Stepped block: wide base [0..24]x[0..24]x[0..4] + upper tower [0..10]x[0..24]x[4..10].
    // Construct as a single watertight manifold mesh (no overlapping coplanar internal walls).
    let mut tris = Vec::new();
    let mut quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
        tris.push([a, b, c]);
        tris.push([a, c, d]);
    };
    let (x0, xm, x1) = (0., 10., 24.);
    let (y0, y1) = (0., 24.);
    let (z0, zm, z1) = (0., 4., 10.);
    // Bottom face (split at xm for conforming vertices)
    quad([x0, y0, z0], [x0, y1, z0], [xm, y1, z0], [xm, y0, z0]);
    quad([xm, y0, z0], [xm, y1, z0], [x1, y1, z0], [x1, y0, z0]);
    // Intermediate plateau top at zm ([xm..x1]) and upper tower top at z1 ([x0..xm])
    quad([xm, y0, zm], [x1, y0, zm], [x1, y1, zm], [xm, y1, zm]);
    quad([x0, y0, z1], [xm, y0, z1], [xm, y1, z1], [x0, y1, z1]);
    // Outer X faces
    quad([x0, y1, z0], [x0, y0, z0], [x0, y0, zm], [x0, y1, zm]);
    quad([x0, y1, zm], [x0, y0, zm], [x0, y0, z1], [x0, y1, z1]);
    quad([x1, y0, z0], [x1, y1, z0], [x1, y1, zm], [x1, y0, zm]);
    quad([xm, y0, zm], [xm, y1, zm], [xm, y1, z1], [xm, y0, z1]);
    // Y=y0 front faces (3 conforming quads)
    quad([x0, y0, z0], [xm, y0, z0], [xm, y0, zm], [x0, y0, zm]);
    quad([xm, y0, z0], [x1, y0, z0], [x1, y0, zm], [xm, y0, zm]);
    quad([x0, y0, zm], [xm, y0, zm], [xm, y0, z1], [x0, y0, z1]);
    // Y=y1 back faces (3 conforming quads)
    quad([xm, y1, z0], [x0, y1, z0], [x0, y1, zm], [xm, y1, zm]);
    quad([x1, y1, z0], [xm, y1, z0], [xm, y1, zm], [x1, y1, zm]);
    quad([xm, y1, zm], [x0, y1, zm], [x0, y1, z1], [xm, y1, z1]);

    let j = part(&encode_stl(&tris), false, 0.);
    assert_eq!(j.layers.len(), 50);
    assert!(!j.blocked && j.warn_count == 0);
    let count_extrudes = |layer_idx: usize| -> usize {
        let start = j.layers[layer_idx];
        let end = if layer_idx + 1 < j.layers.len() {
            j.layers[layer_idx + 1]
        } else {
            j.steps.len()
        };
        j.steps[start..end].iter().filter(|s| s.volume > 0.).count()
    };
    let sparse_interior = count_extrudes(10);
    let plateau_top_skin = count_extrudes(19);
    // Intermediate horizontal plateau must receive dense solid top skin (far more extrusions
    // than a sparse 15% interior layer of the exact same footprint).
    assert!(
        plateau_top_skin > sparse_interior * 2,
        "expected dense top skin on intermediate plateau: plateau={plateau_top_skin}, interior={sparse_interior}"
    );
}

#[test]
fn collinear_contour_edges_merge_cleanly() {
    // Subdivide a 20x20x4 mm box's vertical walls into 8 segments per side.
    let mut tris = Vec::new();
    let n = 8usize;
    let s = 20.0f32;
    let h = 4.0f32;
    let pt = |k: usize| k as f32 * (s / n as f32);
    let mut quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
        tris.push([a, b, c]);
        tris.push([a, c, d]);
    };
    for i in 0..n {
        let (u0, u1) = (pt(i), pt(i + 1));
        quad([u0, 0., 0.], [u1, 0., 0.], [u1, 0., h], [u0, 0., h]);
        quad([s, u0, 0.], [s, u1, 0.], [s, u1, h], [s, u0, h]);
        quad([u1, s, 0.], [u0, s, 0.], [u0, s, h], [u1, s, h]);
        quad([0., u1, 0.], [0., u0, 0.], [0., u0, h], [0., u1, h]);
        for k in 0..n {
            let (v0, v1) = (pt(k), pt(k + 1));
            quad([u0, v0, 0.], [u0, v1, 0.], [u1, v1, 0.], [u1, v0, 0.]);
            quad([u0, v0, h], [u1, v0, h], [u1, v1, h], [u0, v1, h]);
        }
    }
    let p = Profile {
        height: 0.2,
        fill: 0.,
        ..Default::default()
    };
    let j = Job::simulation(&slice(&encode_stl(&tris), &p).unwrap(), &p).unwrap();
    // Middle layer (no top/bottom skin, 0% fill) should have ~4 merged contour segments,
    // not 32 unmerged subdivisions.
    let start = j.layers[10];
    let end = j.layers[11];
    let segs = j.steps[start..end].iter().filter(|s| s.volume > 0.).count();
    assert_eq!(segs, 4, "expected 4 merged perimeter walls, got {segs}");
}

#[test]
fn ffi_stl_open_rebuild_save_reopen_round_trip() {
    use axis_print_engine::{print_create, print_destroy, print_free, print_request};
    use std::ffi::{CStr, CString};

    let dir = std::env::temp_dir().join(format!(
        "axis-stl-ffi-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let stl_path = dir.join("box.stl");
    let aprint_path = dir.join("box.aprint");
    let mut tris = Vec::new();
    push_box(&mut tris, [0., 0., 0.], [18., 18., 6.]);
    std::fs::write(&stl_path, encode_stl(&tris)).unwrap();

    unsafe {
        let call = |eng: *mut axis_print_engine::Engine, req: serde_json::Value| -> serde_json::Value {
            let s = CString::new(req.to_string()).unwrap();
            let raw = print_request(eng, s.as_ptr(), std::ptr::null_mut());
            let txt = CStr::from_ptr(raw).to_str().unwrap().to_owned();
            print_free(raw);
            serde_json::from_str(&txt).unwrap()
        };

        let e1 = print_create();
        let info1 = call(
            e1,
            json!({"op": "load", "open": stl_path.to_str().unwrap(), "name": "box.stl"}),
        );
        assert!(info1["error"].is_null(), "{info1}");
        assert_eq!(info1["isStl"], true);
        let snap = info1["snapshot"].as_u64().unwrap();

        let e2 = print_create();
        let info2 = call(
            e2,
            json!({
                "op": "load",
                "snapshot": snap,
                "name": "box.stl",
                "rebuild": true,
                "profile": {"height": 0.2, "support": true, "retract": 0.8},
            }),
        );
        assert!(info2["error"].is_null(), "{info2}");
        assert_eq!(info2["isStl"], true);

        let saved = call(
            e2,
            json!({"op": "save", "path": aprint_path.to_str().unwrap(), "time": 0.0}),
        );
        assert_eq!(saved["saved"], true, "{saved}");

        let e3 = print_create();
        let info3 = call(
            e3,
            json!({"op": "load", "open": aprint_path.to_str().unwrap()}),
        );
        assert!(info3["error"].is_null(), "{info3}");
        assert_eq!(info3["isStl"], true);
        assert_eq!(info3["steps"], info2["steps"]);

        print_destroy(e3);
        print_destroy(e2);
        print_destroy(e1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn make_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut cd = Vec::new();
    for &(name, data) in entries {
        let local_off = buf.len() as u32;
        let nb = name.as_bytes();
        let sz = data.len() as u32;
        // Local file header (method 0 = Store)
        buf.extend_from_slice(b"PK\x03\x04");
        buf.extend_from_slice(&20u16.to_le_bytes()); // version
        buf.extend_from_slice(&0u16.to_le_bytes()); // flags
        buf.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        buf.extend_from_slice(&0u32.to_le_bytes()); // time/date
        buf.extend_from_slice(&0u32.to_le_bytes()); // crc
        buf.extend_from_slice(&sz.to_le_bytes());
        buf.extend_from_slice(&sz.to_le_bytes());
        buf.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(nb);
        buf.extend_from_slice(data);

        // Central directory header
        cd.extend_from_slice(b"PK\x01\x02");
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&sz.to_le_bytes());
        cd.extend_from_slice(&sz.to_le_bytes());
        cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&local_off.to_le_bytes());
        cd.extend_from_slice(nb);
    }
    let cd_off = buf.len() as u32;
    let cd_sz = cd.len() as u32;
    buf.extend_from_slice(&cd);
    // EOCD
    buf.extend_from_slice(b"PK\x05\x06");
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    buf.extend_from_slice(&cd_sz.to_le_bytes());
    buf.extend_from_slice(&cd_off.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf
}

#[test]
fn native_3mf_core_and_production_extension_slice_and_ffi() {
    use axis_print_engine::{print_create, print_destroy, print_free, print_request};
    use std::ffi::{CStr, CString};

    // External sub-model (Bambu/Prusa 3MF Production Extension style) containing a 16x16x6 box.
    let part_model = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model">
      <mesh>
        <vertices>
          <vertex x="0" y="0" z="0"/>
          <vertex x="16" y="0" z="0"/>
          <vertex x="16" y="16" z="0"/>
          <vertex x="0" y="16" z="0"/>
          <vertex x="0" y="0" z="6"/>
          <vertex x="16" y="0" z="6"/>
          <vertex x="16" y="16" z="6"/>
          <vertex x="0" y="16" z="6"/>
        </vertices>
        <triangles>
          <triangle v1="0" v2="3" v3="2"/><triangle v1="0" v2="2" v3="1"/>
          <triangle v1="4" v2="5" v3="6"/><triangle v1="4" v2="6" v3="7"/>
          <triangle v1="0" v2="1" v3="5"/><triangle v1="0" v2="5" v3="4"/>
          <triangle v1="1" v2="2" v3="6"/><triangle v1="1" v2="6" v3="5"/>
          <triangle v1="2" v2="3" v3="7"/><triangle v1="2" v2="7" v3="6"/>
          <triangle v1="3" v2="0" v3="4"/><triangle v1="3" v2="4" v3="7"/>
        </triangles>
      </mesh>
    </object>
  </resources>
</model>"#;

    // Primary model instantiates the external part twice via p:path + affine translation.
    let main_model = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"
       xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <resources>
    <object id="2" type="model">
      <components>
        <component p:path="/3D/Objects/part_1.model" objectid="1" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>
        <component p:path="/3D/Objects/part_1.model" objectid="1" transform="1 0 0 0 1 0 0 0 1 24 0 0"/>
      </components>
    </object>
  </resources>
  <build>
    <item objectid="2"/>
  </build>
</model>"#;

    let tmf_bytes = make_stored_zip(&[
        ("3D/3dmodel.model", main_model.as_bytes()),
        ("3D/Objects/part_1.model", part_model.as_bytes()),
    ]);
    let j = part(&tmf_bytes, true, 0.8);
    assert_eq!(j.layers.len(), 30);
    assert_eq!(j.warn_count, 0);
    assert!(!j.blocked);
    let span = j.span[1] - j.span[0];
    assert!((span.x - 40.0).abs() < 0.2, "expected 40mm combined X span, got {}", span.x);
    assert!((span.y - 16.0).abs() < 0.2, "expected 16mm Y span, got {}", span.y);

    // Full FFI open `.3mf` -> rebuild -> save `.aprint` -> reopen `.aprint`
    let dir = std::env::temp_dir().join(format!(
        "axis-3mf-ffi-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let tmf_path = dir.join("twin_box.3mf");
    let aprint_path = dir.join("twin_box.aprint");
    std::fs::write(&tmf_path, &tmf_bytes).unwrap();
    unsafe {
        let call = |eng: *mut axis_print_engine::Engine, req: serde_json::Value| -> serde_json::Value {
            let s = CString::new(req.to_string()).unwrap();
            let raw = print_request(eng, s.as_ptr(), std::ptr::null_mut());
            let txt = CStr::from_ptr(raw).to_str().unwrap().to_owned();
            print_free(raw);
            serde_json::from_str(&txt).unwrap()
        };
        let e1 = print_create();
        let info1 = call(
            e1,
            json!({"op": "load", "open": tmf_path.to_str().unwrap(), "name": "twin_box.3mf"}),
        );
        assert!(info1["error"].is_null(), "{info1}");
        assert_eq!(info1["isStl"], true);
        let saved = call(
            e1,
            json!({"op": "save", "path": aprint_path.to_str().unwrap(), "time": 0.0}),
        );
        assert_eq!(saved["saved"], true, "{saved}");
        let e2 = print_create();
        let info2 = call(
            e2,
            json!({"op": "load", "open": aprint_path.to_str().unwrap()}),
        );
        assert!(info2["error"].is_null(), "{info2}");
        assert_eq!(info2["isStl"], true);
        assert_eq!(info2["segments"], info1["segments"]);
        print_destroy(e2);
        print_destroy(e1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn multicolor_3mf_maps_to_multiple_heads_and_swaps() {
    use axis_print_engine::{print_create, print_destroy, print_free, print_request};
    use std::ffi::{CStr, CString};

    let main_model = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model"><mesh><vertices>
      <vertex x="0" y="0" z="0"/><vertex x="12" y="0" z="0"/><vertex x="12" y="12" z="0"/><vertex x="0" y="12" z="0"/>
      <vertex x="0" y="0" z="2"/><vertex x="12" y="0" z="2"/><vertex x="12" y="12" z="2"/><vertex x="0" y="12" z="2"/>
    </vertices><triangles>
      <triangle v1="0" v2="3" v3="2"/><triangle v1="0" v2="2" v3="1"/>
      <triangle v1="4" v2="5" v3="6"/><triangle v1="4" v2="6" v3="7"/>
      <triangle v1="0" v2="1" v3="5"/><triangle v1="0" v2="5" v3="4"/>
      <triangle v1="1" v2="2" v3="6"/><triangle v1="1" v2="6" v3="5"/>
      <triangle v1="2" v2="3" v3="7"/><triangle v1="2" v2="7" v3="6"/>
      <triangle v1="3" v2="0" v3="4"/><triangle v1="3" v2="4" v3="7"/>
    </triangles></mesh></object>
    <object id="2" type="model"><mesh><vertices>
      <vertex x="20" y="0" z="0"/><vertex x="32" y="0" z="0"/><vertex x="32" y="12" z="0"/><vertex x="20" y="12" z="0"/>
      <vertex x="20" y="0" z="2"/><vertex x="32" y="0" z="2"/><vertex x="32" y="12" z="2"/><vertex x="20" y="12" z="2"/>
    </vertices><triangles>
      <triangle v1="0" v2="3" v3="2"/><triangle v1="0" v2="2" v3="1"/>
      <triangle v1="4" v2="5" v3="6"/><triangle v1="4" v2="6" v3="7"/>
      <triangle v1="0" v2="1" v3="5"/><triangle v1="0" v2="5" v3="4"/>
      <triangle v1="1" v2="2" v3="6"/><triangle v1="1" v2="6" v3="5"/>
      <triangle v1="2" v2="3" v3="7"/><triangle v1="2" v2="7" v3="6"/>
      <triangle v1="3" v2="0" v3="4"/><triangle v1="3" v2="4" v3="7"/>
    </triangles></mesh></object>
    <object id="3" type="model"><mesh><vertices>
      <vertex x="40" y="0" z="0"/><vertex x="52" y="0" z="0"/><vertex x="52" y="12" z="0"/><vertex x="40" y="12" z="0"/>
      <vertex x="40" y="0" z="2"/><vertex x="52" y="0" z="2"/><vertex x="52" y="12" z="2"/><vertex x="40" y="12" z="2"/>
    </vertices><triangles>
      <triangle v1="0" v2="3" v3="2"/><triangle v1="0" v2="2" v3="1"/>
      <triangle v1="4" v2="5" v3="6"/><triangle v1="4" v2="6" v3="7"/>
      <triangle v1="0" v2="1" v3="5"/><triangle v1="0" v2="5" v3="4"/>
      <triangle v1="1" v2="2" v3="6"/><triangle v1="1" v2="6" v3="5"/>
      <triangle v1="2" v2="3" v3="7"/><triangle v1="2" v2="7" v3="6"/>
      <triangle v1="3" v2="0" v3="4"/><triangle v1="3" v2="4" v3="7"/>
    </triangles></mesh></object>
  </resources>
  <build><item objectid="1"/><item objectid="2"/><item objectid="3"/></build>
</model>"#;
    let model_settings = r#"<config>
  <object id="1"><metadata key="extruder" value="1"/></object>
  <object id="2"><metadata key="extruder" value="2"/></object>
  <object id="3"><metadata key="extruder" value="3"/></object>
</config>"#;
    let project_settings = r##"{"filament_colour":["#E63946","#2A9D8F","#457B9D"]}"##;

    let bytes = make_stored_zip(&[
        ("3D/3dmodel.model", main_model.as_bytes()),
        ("Metadata/model_settings.config", model_settings.as_bytes()),
        (
            "Metadata/project_settings.config",
            project_settings.as_bytes(),
        ),
    ]);

    let j = part(&bytes, false, 0.8);
    assert!(!j.blocked && j.warn_count == 0);
    assert!(j.usage[0] > 0. && j.usage[1] > 0. && j.usage[2] > 0.);
    assert!(!j.swaps.is_empty(), "expected multi-head tool swaps");

    // Verify FFI open auto-populates the 3MF filament palette onto profile.colors.
    let dir = std::env::temp_dir().join(format!("axis-3mf-mc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tri_color.3mf");
    std::fs::write(&path, &bytes).unwrap();
    unsafe {
        let e = print_create();
        let req = CString::new(
            json!({"op": "load", "open": path.to_str().unwrap(), "name": "tri_color.3mf"})
                .to_string(),
        )
        .unwrap();
        let raw = print_request(e, req.as_ptr(), std::ptr::null_mut());
        let info: serde_json::Value =
            serde_json::from_str(CStr::from_ptr(raw).to_str().unwrap()).unwrap();
        print_free(raw);
        print_destroy(e);
        assert!(info["error"].is_null(), "{info}");
        assert_eq!(info["profile"]["colors"][0], 0xE63946);
        assert_eq!(info["profile"]["colors"][1], 0x2A9D8F);
        assert_eq!(info["profile"]["colors"][2], 0x457B9D);
        assert!(!info["changes"].as_array().unwrap().is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn multi_wall_scale_rotation_and_global_support() {
    // 1. Multi-wall concentric shells (3 walls vs 1 wall at 0% fill)
    let mut box_tris = Vec::new();
    push_box(&mut box_tris, [0., 0., 0.], [20., 20., 4.]);
    let box_stl = encode_stl(&box_tris);
    let p1 = Profile {
        height: 0.2,
        fill: 0.,
        walls: 1,
        ..Default::default()
    };
    let p3 = Profile { walls: 3, ..p1.clone() };
    let j1 = Job::simulation(&slice(&box_stl, &p1).unwrap(), &p1).unwrap();
    let j3 = Job::simulation(&slice(&box_stl, &p3).unwrap(), &p3).unwrap();
    let segs_layer10 = |j: &Job| {
        j.steps[j.layers[10]..j.layers[11]]
            .iter()
            .filter(|s| s.volume > 0.)
            .count()
    };
    assert_eq!(segs_layer10(&j1), 4);
    assert_eq!(segs_layer10(&j3), 12, "3 walls should emit 3 concentric 4-edge loops");

    // 2. Model rotation (X +90 deg) & uniform scale (0.5x) with auto bed drop
    let mut rect_tris = Vec::new();
    push_box(&mut rect_tris, [0., 0., 0.], [20., 10., 6.]);
    let rect_stl = encode_stl(&rect_tris);
    let p_xform = Profile {
        height: 0.2,
        scale: 0.5,
        rot: [90., 0., 0.],
        ..Default::default()
    };
    let jx = Job::simulation(&slice(&rect_stl, &p_xform).unwrap(), &p_xform).unwrap();
    let sp = jx.span[1] - jx.span[0];
    // Original 20x10x6 -> rotated X 90 deg -> 20x6x10 -> scaled 0.5 -> 10x3x5 mm
    assert!((sp.x - 10.0).abs() < 0.2, "span.x={}", sp.x);
    assert!((sp.y - 3.0).abs() < 0.2, "span.y={}", sp.y);
    assert!((sp.z - 5.0).abs() < 0.25, "span.z={}", sp.z);

    // 3. Global on-model support (support_mode = 1) supports internal ceiling above solid floor
    let sealed = shell_mesh(true, 3.);
    let p_global = Profile {
        height: 0.2,
        support: true,
        support_mode: 1,
        retract: 0.8,
        ..Default::default()
    };
    let mut jg = Job::simulation(&slice(&sealed, &p_global).unwrap(), &p_global).unwrap();
    jg.assess(&json!(["PLA"]));
    assert!(
        jg.quality["supportSegments"].as_u64().unwrap() > 0,
        "global support should build internal support columns under sealed ceiling"
    );
    assert!(!jg.blocked);
}

#[test]
fn paint_color_3mf_dedicated_support_tool_and_prime_tower() {
    // Single watertight 16x16x4 mm box with Bambu/Prusa `paint_color` on side faces:
    // "8" -> Extruder 2 (T1), "0C" -> Extruder 3 (T2), unpainted -> T0.
    let painted_model = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model"><mesh><vertices>
      <vertex x="0" y="0" z="0"/><vertex x="16" y="0" z="0"/><vertex x="16" y="16" z="0"/><vertex x="0" y="16" z="0"/>
      <vertex x="0" y="0" z="4"/><vertex x="16" y="0" z="4"/><vertex x="16" y="16" z="4"/><vertex x="0" y="16" z="4"/>
    </vertices><triangles>
      <triangle v1="0" v2="3" v3="2"/><triangle v1="0" v2="2" v3="1"/>
      <triangle v1="4" v2="5" v3="6"/><triangle v1="4" v2="6" v3="7"/>
      <triangle v1="0" v2="1" v3="5" paint_color="8"/><triangle v1="0" v2="5" v3="4" paint_color="8"/>
      <triangle v1="1" v2="2" v3="6" paint_color="0C"/><triangle v1="1" v2="6" v3="5" paint_color="0C"/>
      <triangle v1="2" v2="3" v3="7"/><triangle v1="2" v2="7" v3="6"/>
      <triangle v1="3" v2="0" v3="4"/><triangle v1="3" v2="4" v3="7"/>
    </triangles></mesh></object>
  </resources>
  <build><item objectid="1"/></build>
</model>"#;
    let bytes = make_stored_zip(&[("3D/3dmodel.model", painted_model.as_bytes())]);
    let p_tower = Profile {
        height: 0.2,
        prime_tower: true,
        retract: 0.8,
        ..Default::default()
    };
    let mut j = Job::simulation(&slice(&bytes, &p_tower).unwrap(), &p_tower).unwrap();
    j.assess(&json!(["PLA", "PLA", "PLA"]));
    assert!(!j.blocked && j.warn_count == 0);
    assert!(j.usage[0] > 0. && j.usage[1] > 0. && j.usage[2] > 0., "expected T0, T1, T2 usage: {:?}", j.usage);
    assert!(!j.swaps.is_empty());
    // Prime tower placed in clear bed corner extends span well past the 16mm box.
    assert!((j.span[1] - j.span[0]).x > 60.0, "expected prime tower in corner, span={:?}", j.span);

    // Dedicated support tool (T2) on bridge.stl
    let p_sup2 = Profile {
        height: 0.2,
        support: true,
        support_tool: 2,
        retract: 0.8,
        ..Default::default()
    };
    let mut js = Job::simulation(
        &slice(include_bytes!("../../examples/bridge.stl"), &p_sup2).unwrap(),
        &p_sup2,
    )
    .unwrap();
    js.assess(&json!(["PLA", "PLA", "PVA"]));
    assert!(!js.blocked && js.usage[0] > 0. && js.usage[2] > 0.);
    assert!(js.steps.iter().any(|s| s.support && s.volume > 0. && s.tool == 2));
}

#[test]
fn infill_patterns_and_bridge_cooling() {
    let mut box_tris = Vec::new();
    push_box(&mut box_tris, [0., 0., 0.], [24., 24., 6.]);
    let box_stl = encode_stl(&box_tris);
    let mut counts = [0usize; 4];
    for pat in 0..4u8 {
        let p = Profile {
            height: 0.2,
            fill: 20.,
            infill_pattern: pat,
            ..Default::default()
        };
        let mut j = Job::simulation(&slice(&box_stl, &p).unwrap(), &p).unwrap();
        j.assess(&json!(["PLA"]));
        assert!(!j.blocked && j.warn_count == 0, "pattern {pat} failed");
        counts[pat as usize] = j.steps[j.layers[10]..j.layers[11]]
            .iter()
            .filter(|s| s.volume > 0.)
            .count();
        assert!(counts[pat as usize] > 4, "pattern {pat} emitted no infill");
    }
    assert!(counts[1] > counts[0], "Grid should emit more infill lines than Lines: {:?}", counts);

    // Bridge adaptive slowdown + 100% fan cooling on bridge.stl
    let p_br = Profile {
        height: 0.2,
        fan: 60.,
        bridge_cool: true,
        ..Default::default()
    };
    let jb = Job::simulation(
        &slice(include_bytes!("../../examples/bridge.stl"), &p_br).unwrap(),
        &p_br,
    )
    .unwrap();
    let has_cooled_bridge = jb
        .steps
        .iter()
        .any(|s| s.volume > 0. && s.fan >= 99.5 && s.speed <= 45.01);
    assert!(has_cooled_bridge, "expected bridge segments slowed to <=45 mm/s with 100% fan");
}

#[test]
fn mirror_multi_model_plate_auto_arrange_and_export() {
    use axis_print_engine::{print_create, print_destroy, print_free, print_request};
    use std::ffi::{CStr, CString};

    // 1. Mirror X preserves watertight topology and produces valid print
    let mut tris = Vec::new();
    push_box(&mut tris, [0., 0., 0.], [16., 12., 4.]);
    let stl = encode_stl(&tris);
    let p_mir = Profile {
        height: 0.2,
        mirror_x: true,
        ..Default::default()
    };
    let jm = Job::simulation(&slice(&stl, &p_mir).unwrap(), &p_mir).unwrap();
    assert!(!jm.blocked && jm.layers.len() == 20);

    // 2. Multi-model plate append + auto-arrange + set_tool + annotated G-code + animation export
    let dir = std::env::temp_dir().join(format!(
        "axis-plate-v2-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let p1 = dir.join("part_a.stl");
    let p2 = dir.join("part_b.stl");
    let gcode_out = dir.join("plate.gcode");
    let vid_out = dir.join("anim.mp4");
    std::fs::write(&p1, &stl).unwrap();
    std::fs::write(&p2, &stl).unwrap();

    unsafe {
        let call = |eng: *mut axis_print_engine::Engine, req: serde_json::Value| -> serde_json::Value {
            let s = CString::new(req.to_string()).unwrap();
            let raw = print_request(eng, s.as_ptr(), std::ptr::null_mut());
            let txt = CStr::from_ptr(raw).to_str().unwrap().to_owned();
            print_free(raw);
            serde_json::from_str(&txt).unwrap()
        };
        let e1 = print_create();
        let i1 = call(e1, json!({"op": "load", "open": p1.to_str().unwrap(), "name": "part_a.stl"}));
        assert!(i1["error"].is_null(), "{i1}");
        let snap = i1["snapshot"].as_u64().unwrap();

        let e2 = print_create();
        let i2 = call(
            e2,
            json!({
                "op": "load",
                "snapshot": snap,
                "baseName": "part_a.stl",
                "append": p2.to_str().unwrap(),
                "appendName": "part_b.stl",
            }),
        );
        assert!(i2["error"].is_null(), "{i2}");
        assert_eq!(i2["plate"].as_array().unwrap().len(), 2);
        let usage = i2["usage"].as_array().unwrap();
        assert!(usage[0].as_f64().unwrap() > 0. && usage[1].as_f64().unwrap() > 0.);
        assert!(!i2["changes"].as_array().unwrap().is_empty());

        // Annotated G-code export
        let sv = call(
            e2,
            json!({"op": "save", "kind": "code", "path": gcode_out.to_str().unwrap(), "time": 0.0}),
        );
        assert_eq!(sv["saved"], true, "{sv}");
        let gtxt = std::fs::read_to_string(&gcode_out).unwrap();
        assert!(gtxt.starts_with("; Generated by AXIS PRINT 2.0"));

        // Animation export (12 frames at 320x240)
        let ev = call(
            e2,
            json!({
                "op": "export_video",
                "path": vid_out.to_str().unwrap(),
                "w": 320,
                "h": 240,
                "frames": 12,
                "fps": 24,
            }),
        );
        assert_eq!(ev["saved"], true, "{ev}");

        print_destroy(e2);
        print_destroy(e1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
