//! Export built-in demonstrations with the same engine API the UI uses.
//! Pass an empty output directory. Existing files are never replaced.
use axis_print_engine::{print_create, print_destroy, print_free, print_request};
use serde_json::{json, Value};
use std::{
    ffi::{CStr, CString},
    path::PathBuf,
};
fn main() {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("provide destination directory"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let engine = print_create();
    let call = |q: Value| unsafe {
        let request = CString::new(q.to_string()).unwrap();
        let result = print_request(engine, request.as_ptr(), std::ptr::null_mut());
        let data: Value = serde_json::from_slice(CStr::from_ptr(result).to_bytes()).unwrap();
        print_free(result);
        assert!(data.get("error").is_none(), "{data}");
        data
    };
    let mut files = vec![];
    for (i, (file, name)) in [
        ("impeller", "离心叶轮"),
        ("beacon", "海岸灯塔"),
        ("lattice", "交织灯罩"),
        ("planetary", "人字齿行星轮组"),
        ("rotunda", "穹顶回廊"),
        ("terrain", "九色山脊沙盘"),
        ("honeycomb", "九色蜂巢收纳盒"),
    ]
    .iter()
    .enumerate()
    {
        let id = i + 5;
        let path = dir.join(format!("{file}.aprint"));
        assert!(!path.exists(), "{} exists", path.display());
        let info = call(json!({"op":"load","name":name,"source":{"id":id},"fraction":1.0}));
        assert_eq!(info["count"], 0);
        let mut stock = ["PLA"; 9];
        if info["profile"]["nine"] == false {
            stock[7] = "TPU 75A";
        }
        let extra = json!({"cycleVersion":2,"stock":stock,"grams":vec![1000;9],"dry":[0,0]});
        assert_eq!(
            call(
                json!({"op":"save","path":path,"kind":"project","time":info["total"],"extra":extra})
            )["saved"],
            true
        );
        files.push((path, info));
    }
    for (path, info) in files {
        let r = call(json!({"op":"load","open":path}));
        for field in [
            "name",
            "profile",
            "total",
            "usage",
            "layers",
            "changes",
            "segments",
            "initialStats",
        ] {
            assert_eq!(r[field], info[field], "{} {field}", path.display());
        }
        assert_eq!(r["initialStats"]["cycle"]["kind"], "done");
        println!(
            "verified {} {} layers, {} swaps",
            path.display(),
            r["layers"],
            r["changes"].as_array().unwrap().len()
        );
    }
    unsafe {
        print_destroy(engine);
    }
}
