//! Rules the shipped data keeps.

use std::fs;

/// Wherever a tier offers several accounts, it offers them in the order `data/order.toml`
/// declares, and every account it offers is declared there.
#[test]
fn candidates_follow_the_declared_order() {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
    let order: toml::Table = fs::read_to_string(format!("{data}/order.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let order: Vec<&str> = order["account_order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    let mut seen = 0;
    for entry in fs::read_dir(format!("{data}/kinds")).unwrap() {
        let path = entry.unwrap().path();
        let file: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
        for tier in file["tiers"].as_array().unwrap() {
            let ranks: Vec<usize> = tier["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| {
                    let account = c["account"].as_str().unwrap();
                    order.iter().position(|a| *a == account).unwrap()
                })
                .collect();
            seen += ranks.len();
            assert!(ranks.is_sorted(), "{}: {ranks:?}", path.display());
        }
    }
    assert!(seen > 0);
}
