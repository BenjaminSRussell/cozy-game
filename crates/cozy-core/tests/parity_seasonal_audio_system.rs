mod sys_common;
use cozy_core::rng::Rng;
use cozy_core::seasonal_audio_system::*;
use serde_json::{Value, json};
use sys_common::*;

fn season(s: &str) -> BgmSeason {
    canonical_season(s)
}

fn f32s(v: &[f32]) -> Value {
    json!(v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>())
}

fn fp(v: &Value) -> Option<Vec<StructureFootprint>> {
    let a = v.as_array()?;
    let pair = |o: &Value| {
        if o.is_null() {
            None
        } else {
            Some((o["x"].as_f64().unwrap(), o["y"].as_f64().unwrap()))
        }
    };
    Some(
        a.iter()
            .map(|b| StructureFootprint {
                position: pair(&b["position"]).unwrap(),
                dimensions: pair(&b["dimensions"]),
                size: pair(&b["size"]),
            })
            .collect(),
    )
}

#[test]
fn seasonal_audio_matches_ts() {
    let golden = load_golden("seasonal_audio_system");
    // --- pure helpers
    let out = &golden[0]["output"];
    let seasons = ["spring", "Summer", " fall ", "winter", "monsoon", ""];
    let got: Vec<Value> = seasons.iter().map(|s| json!(season(s).as_str())).collect();
    assert_eq!(Value::Array(got), out["seasons"]);
    let hours = [
        -1.0,
        0.0,
        1.99,
        2.0,
        8.0,
        19.99,
        20.0,
        23.5,
        24.0,
        30.0,
        f64::NAN,
    ];
    let got: Vec<Value> = hours.iter().map(|h| json!(is_cricket_hour(*h))).collect();
    assert_eq!(Value::Array(got), out["cricket"]);
    let weather = ["rain", "rainy", "storm", "flood", "sunny", "Rain", ""];
    let got: Vec<Value> = weather.iter().map(|w| json!(is_rainy_weather(w))).collect();
    assert_eq!(Value::Array(got), out["rainy"]);
    // indoors cases mirror the gen (positions + footprints are in the golden-independent table below)
    let fo =
        |p: (f64, f64), b: Option<Value>| is_player_indoors(p, b.as_ref().and_then(fp).as_deref());
    let cases = [
        (
            (1.5, 1.5),
            Some(json!([{"position": {"x": 1, "y": 1}, "dimensions": {"x": 2, "y": 2}}])),
        ),
        (
            (3.5, 1.5),
            Some(json!([{"position": {"x": 1, "y": 1}, "size": {"x": 2, "y": 2}}])),
        ),
        ((1.2, 1.2), Some(json!([{"position": {"x": 1, "y": 1}}]))),
        ((2.2, 1.2), Some(json!([{"position": {"x": 1, "y": 1}}]))),
        ((0.0, 0.0), None),
        (
            (-0.5, 0.0),
            Some(json!([{"position": {"x": -1, "y": 0}, "dimensions": {"x": 0.2, "y": 0}}])),
        ),
    ];
    let got: Vec<Value> = cases.into_iter().map(|(p, b)| json!(fo(p, b))).collect();
    assert_eq!(Value::Array(got), out["indoors"]);
    for b in out["bgm"].as_array().unwrap() {
        let mut d = vec![0.0f32; 1000];
        render_bgm(
            &mut d,
            b["rate"].as_f64().unwrap(),
            season(b["season"].as_str().unwrap()),
        );
        assert_close(&f32s(&d), &b["data"], 1e-6, "bgm");
    }
    // --- system scenarios: regenerate every recorded buffer, in order, from one seeded stream
    for (ci, case) in golden.iter().enumerate().skip(1) {
        let mut rng = Rng::new(case["input"]["seed"].as_u64().unwrap() as u32);
        let mut draw = || rng.next_f64();
        let steps = case["input"]["steps"].as_array().unwrap();
        // Music season follows the update sequence; derive it from the golden bgm kind order instead.
        let mut cur = String::new();
        let mut music_seasons = Vec::new();
        for s in steps {
            if let Some(x) = s["season"].as_str()
                && x != cur
            {
                cur = x.to_string();
                music_seasons.push(cur.clone());
            }
        }
        let mut mi = 0;
        for (bi, buf) in case["output"].as_array().unwrap().iter().enumerate() {
            let n = buf["data"].as_array().unwrap().len();
            let mut d = vec![0.0f32; n];
            match buf["kind"].as_str().unwrap() {
                "startMusic" => {
                    render_bgm(&mut d, 800.0, season(&music_seasons[mi]));
                    mi += 1;
                }
                "startRain" => render_rain(&mut d, &mut draw),
                "startWind" => render_wind(&mut d, &mut draw),
                "startCrickets" => render_crickets(&mut d, 800.0),
                "maybeThunder" => render_thunder(&mut d, 800.0, &mut draw),
                k => panic!("kind {k}"),
            }
            assert_close(
                &f32s(&d),
                &buf["data"],
                1e-6,
                &format!("case {ci} buf {bi}"),
            );
        }
    }
}
