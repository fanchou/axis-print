use axis_print_engine::{fdm::Job, generate::*, render::*};
use serde_json::json;
fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "../preview".into());
    let mut gpu = Renderer::new().unwrap();
    let mut catalog = Vec::new();
    for id in 0..SAMPLE_COUNT {
        let p = preset(id);
        let code = sample(id, &p).unwrap();
        let j = Job::simulation(&code, &p).unwrap();
        let (yaw, pitch, zoom) = [
            (0.38, 0.38, 1.22),
            (0.48, 0.66, 1.37),
            (0.5, 0.4, 1.27),
            (0.2, 0.44, 1.38),
            (0.4, 0.25, 1.25),
            (0.42, 0.83, 1.49),
            (0.4, 0.17, 1.30),
            (0.42, 0.32, 1.16),
            (0.42, 0.93, 1.51),
            (0.32, 0.28, 1.23),
            (0.40, 0.67, 1.40),
            (0.32, 0.58, 1.34),
        ][id];
        let span = j.span[1] - j.span[0];
        println!(
            "{id} {} layers {} segments {} changes {:.1}s size {span:.1} warnings {} {:?}",
            j.layers.len(),
            j.steps.len(),
            j.swaps.len(),
            j.total,
            j.warn_count,
            j.warnings.first()
        );
        if let Some((line, _)) = j.warnings.first() {
            let mut zs = std::collections::BTreeMap::new();
            for step in j.steps.iter().filter(|s| s.risk) {
                *zs.entry((step.a.z * 100.).round() as i32).or_insert(0) += 1;
            }
            println!("z*100 {:?}", zs);
            println!(
                "{:?}",
                j.code.slice(line.saturating_sub(2)..(*line + 2).min(j.code.len()))
            );
        }
        let heads: Vec<_> = (0..9).filter(|&k| j.usage[k] > 0.).collect();
        catalog.push(json!({"id":id,"layers":j.layers.len(),"changes":j.swaps.len(),"time":j.total.round() as usize,"segments":j.steps.len(),"colors":heads.iter().map(|&k|p.colors[k]).collect::<Vec<_>>(),"yaw":yaw,"pitch":pitch,"zoom":zoom,"size":span.to_array().map(|x|x.round() as usize)}));
        let v = View {
            view: 4,
            yaw,
            pitch,
            zoom,
            ..Default::default()
        };
        let mut b = vec![0; 512 * 352 * 4];
        gpu.clear();
        gpu.draw(&j, j.total, &v, 512, 352, &mut b).unwrap();
        for px in b.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        std::fs::write(format!("{dir}/{id}.bgra"), b).unwrap();
    }
    std::fs::write(
        format!("{dir}/catalog.json"),
        serde_json::to_vec_pretty(&catalog).unwrap(),
    )
    .unwrap();
}
