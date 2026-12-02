//! Eval fixtures (NAR-1): cards with known good and bad model outputs, many taken from what
//! the small models wrote in the LLM bench spike. The validator must accept every good output
//! and reject every bad one for the expected reason.
//!
//! Fixture files live in `tests/fixtures/*.json`. Each entry has a `name`, a `card` (a
//! serialised `NarrationCard`), and `good` and `bad` lists. An output is either
//! `{"title", "body"}` (sent through the validator as the model's JSON) or `{"raw"}` (the raw
//! backend text). A bad output also has `expect`, the `Rejection::code` it must get.

use narrator::NarrationCard;
use narrator::validate::parse_and_check;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Output {
    title: Option<String>,
    body: Option<String>,
    raw: Option<String>,
    expect: Option<String>,
}

impl Output {
    fn raw(&self) -> String {
        if let Some(r) = &self.raw {
            return r.clone();
        }
        let mut obj = serde_json::Map::new();
        if let Some(t) = &self.title {
            obj.insert("title".into(), t.clone().into());
        }
        obj.insert("body".into(), self.body.clone().unwrap_or_default().into());
        serde_json::Value::Object(obj).to_string()
    }
}

#[derive(Deserialize)]
struct Fixture {
    name: String,
    card: NarrationCard,
    good: Vec<Output>,
    bad: Vec<Output>,
}

fn load() -> Vec<Fixture> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("fixtures dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
        .iter()
        .flat_map(|p| {
            let src = std::fs::read_to_string(p).expect("read fixture");
            serde_json::from_str::<Vec<Fixture>>(&src)
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        })
        .collect()
}

#[test]
fn fixtures_are_classified_correctly() {
    let fixtures = load();
    assert!(
        fixtures.len() >= 30,
        "need 30 cards, have {}",
        fixtures.len()
    );
    let mut failures = Vec::new();
    let (mut goods, mut bads) = (0, 0);
    for f in &fixtures {
        assert!(
            !f.good.is_empty() && !f.bad.is_empty(),
            "{}: needs good and bad",
            f.name
        );
        for (i, o) in f.good.iter().enumerate() {
            goods += 1;
            if let Err(r) = parse_and_check(&f.card, &o.raw()) {
                failures.push(format!("{} good[{i}] rejected: {r:?}", f.name));
            }
        }
        for (i, o) in f.bad.iter().enumerate() {
            bads += 1;
            let want = o.expect.as_deref().expect("bad output needs expect");
            match parse_and_check(&f.card, &o.raw()) {
                Ok(_) => failures.push(format!("{} bad[{i}] accepted (want {want})", f.name)),
                Err(r) if r.code() != want => failures.push(format!(
                    "{} bad[{i}] rejected as {r:?}, want {want}",
                    f.name
                )),
                Err(_) => {}
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} outputs misclassified:\n{}",
        failures.len(),
        goods + bads,
        failures.join("\n")
    );
}
