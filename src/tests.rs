use crate::{D, model::*, storage};

#[test]
fn saving_same_named_order_replaces_file() {
    let path = std::path::PathBuf::from("target").join(format!(
        "cnc-overwrite-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let mut order = example();
    order.fields.insert("title".into(), "Заказ".into());
    let first = storage::save_order(&path, order.clone()).unwrap();
    order.fields.insert("title".into(), " заказ ".into());
    order.fields.insert("rate".into(), "1100".into());
    let second = storage::save_order(&path, order.clone()).unwrap();
    assert_eq!(first.path, second.path);
    let (_, history, errors) = storage::load(&path);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].order, order);
    std::fs::remove_file(&second.path).unwrap();
    assert!(storage::load(&path).1.is_empty());
    std::fs::remove_dir_all(path).unwrap();
}
fn example() -> Order {
    let tiers = vec![
        Preset {
            name: "0".into(),
            value: "1".into(),
            ..Default::default()
        },
        Preset {
            name: "40".into(),
            value: "0.95".into(),
            ..Default::default()
        },
    ];
    let mut o = Order::blank([tiers.clone(), tiers], vec![]);
    o.fields.insert("min".into(), "0".into());
    o.fields.insert("material".into(), "МДФ".into());

    for (k, v) in [
        ("qty", "10"),
        ("price", "8000"),
        ("x", "450"),
        ("y", "600"),
        ("prep", "300"),
        ("finish", "10"),
        ("tax", "6"),
    ] {
        o.fields.insert(k.into(), v.into());
    }
    o.tools.push(Fields::from([
        ("name".into(), "Фреза".into()),
        ("price".into(), "450".into()),
        ("minutes".into(), "40".into()),
    ]));
    o
}

#[test]
fn tool_time_and_material_modes() {
    let mut o = example();

    let base = o.calculate().unwrap();
    assert_eq!(base.machine, D::from(600));
    assert_eq!(base.material, D::from(960));
    o.customer_material = true;
    let customer = o.calculate().unwrap();
    assert_eq!(customer.material, base.material);
    assert_eq!(base.current().cost - customer.current().cost, D::from(960));
    o.customer_material = false;
    o.whole_sheet = true;
    o.fields.insert("x".into(), "".into());
    o.fields.insert("y".into(), "".into());
    let whole = o.calculate().unwrap();
    assert_eq!(whole.material, D::from(8000));
    assert_eq!(whole.current().percent, D::from(100));
    assert_eq!(
        whole.quotes[0].cost
            - (whole.current().cost - D::from(8000) - D::from(300)) / D::from(10)
            - D::from(300),
        D::from(8000)
    );
}
#[test]
fn cost_and_tiers() {
    let r = example().calculate().unwrap();
    let q = r.current();
    assert_eq!(r.material, D::from(960));
    assert_eq!(r.machine, D::from(600));
    assert_eq!(r.wear, D::from(25));
    assert_eq!(q.cost, D::from(1985));
    assert_eq!(q.total, D::from(2720));
    assert_eq!(q.profit, D::new(5718, 1));
    assert_eq!(q.percent, D::from(12));
    assert_eq!(
        r.quotes.iter().map(|q| q.qty).collect::<Vec<_>>(),
        [1, 10, 83]
    );
    assert_eq!(r.quotes[0].cost, D::new(4685, 1));
    assert_eq!(r.quotes[0].total, D::from(648));
    assert_eq!(r.quotes[2].mult, D::new(95, 2));
    assert!(r.quotes[2].percent <= D::from(100));
}
#[test]
fn individual_tools() {
    let mut o = example();
    o.tools.push(Fields::from([
        ("name".into(), "Вторая".into()),
        ("minutes".into(), "20".into()),
        ("price".into(), "900".into()),
    ]));
    assert_eq!(o.calculate().unwrap().wear, D::from(50));
    o.tools[1].insert("minutes".into(), "-1".into());
    assert!(o.calculate().is_err());
}
#[test]
fn validation() {
    for (k, v) in [
        ("x", "0"),
        ("qty", "1.5"),
        ("y", "1501"),
        ("tax", "100"),
        ("price", "NaN"),
        ("life", "0"),
        ("rate", "10+"),
        ("x", ""),
        ("sx", "10000000000"),
    ] {
        let mut o = example();
        o.fields.insert(k.into(), v.into());
        assert!(o.calculate().is_err(), "{k} {v}");
    }
    let mut o = example();
    o.tiers[0][1].name = "0,0".into();
    assert!(o.calculate().is_err());
    o.tiers[0].clear();
    assert!(o.calculate().is_err());
}
#[test]
fn minimum_rounds_up() {
    let mut o = example();
    o.fields.insert("min".into(), "4001".into());
    let r = o.calculate().unwrap();
    assert_eq!(r.current().total, D::from(5320));
    assert!(r.current().minimum);
}
#[test]
fn full_sheet_and_rotation() {
    let mut o = example();
    o.fields.insert("sx".into(), "600".into());
    o.fields.insert("sy".into(), "450".into());
    let r = o.calculate().unwrap();
    assert_eq!(r.capacity, D::from(10));
    assert_eq!(r.current().percent, D::from(100));
    assert_eq!(r.quotes.len(), 2);
}
#[test]
fn catalog_and_order_roundtrip() {
    let path = std::path::PathBuf::from("target").join(format!(
        "cnc-test-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (mut tables, history, errors) = storage::load(&path);
    assert!(history.is_empty() && errors.is_empty(), "{errors:?}");
    let mut o = example();
    o.tiers = [tables[5].clone(), tables[6].clone()];
    o.plywood = tables[7].clone();
    storage::save_order(&path, o.clone()).unwrap();
    tables[7][0].value = "26".into();
    storage::save_catalog(&path, 7, tables[7].clone()).unwrap();
    tables[5][0].value = "1,2".into();
    storage::save_catalog(&path, 5, tables[5].clone()).unwrap();
    std::fs::write(path.join("orders-v2/broken.toml"), "bad[").unwrap();
    let (loaded, history, errors) = storage::load(&path);
    assert_eq!(history.len(), 1);
    assert_eq!(errors.len(), 1);
    assert_eq!(history[0].order, o);
    assert_eq!(loaded, tables);
    for material in &tables[0] {
        for qty in ["1", "10", "50"] {
            o.fields.insert("life".into(), material.value.clone());
            o.fields.insert("material".into(), material.name.clone());
            o.fields.insert("qty".into(), qty.into());
            let r = o.calculate().unwrap();
            for q in &r.quotes {
                assert_eq!(q.unit * D::from(q.qty), q.total);
                assert!(q.profit >= D::ZERO && q.percent <= D::from(100));
            }
        }
    }
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn length_pricing() {
    let mut o = example();
    o.by_length = true;
    o.tools.clear();
    for (k, v) in [
        ("length", "2,5"),
        ("cut_rate", "60"),
        ("depth", "2"),
        ("rate", ""),
        ("life", ""),
    ] {
        o.fields.insert(k.into(), v.into());
    }
    let report = o.calculate().unwrap();
    o.tiers[1][1].name = "7,5".into();
    assert_eq!(o.calculate().unwrap().current().mult, D::new(95, 2));
    let cut = report.cut.as_ref().unwrap();
    assert_eq!(cut.passes, D::from(3));
    assert_eq!(cut.cost, D::from(450));
    assert_eq!(report.current().cost, report.material + D::from(850));
    o.customer_material = true;
    let report = o.calculate().unwrap();
    assert_eq!(report.quotes[0].cost, D::from(355));
    assert_eq!(report.current().cost, D::from(850));
    o.fields.insert("depth".into(), "2.5".into());
    assert_eq!(o.calculate().unwrap().cut.unwrap().passes, D::from(2));
    assert_eq!(o.calculate().unwrap().current().mult, D::ONE);
    o.fields.insert("depth".into(), "0".into());
    assert!(o.calculate().is_err());
}

#[test]
fn workload_controls_markup() {
    let mut o = example();
    o.fields.insert("qty".into(), "100".into());
    o.tools[0].insert("minutes".into(), "5".into());
    assert_eq!(o.calculate().unwrap().current().mult, D::ONE);
    o.tools[0].insert("minutes".into(), "300".into());
    let report = o.calculate().unwrap();
    assert_eq!(report.current().mult, D::new(95, 2));
    assert_eq!(report.quotes[1].qty, 14);
    assert_eq!(report.quotes[1].mult, D::new(95, 2));
}

#[test]
fn several_thresholds_crossed_by_one_part_use_the_highest() {
    let mut order = example();
    order.tiers[0][1].name = "3,9".into();
    order.tiers[0].insert(
        0,
        Preset {
            name: "4".into(),
            value: "0.8".into(),
            ..Default::default()
        },
    );
    let report = order.calculate().unwrap();
    assert_eq!(report.quotes[0].qty, 1);
    assert_eq!(report.quotes[0].mult, D::new(8, 1));
    assert_eq!(report.quotes.len(), 3);
}

#[test]
fn excessive_cut_workload_returns_an_error_without_overflowing() {
    let mut order = example();
    order.by_length = true;
    for (key, value) in [
        ("x", "1"),
        ("y", "1"),
        ("sz", "1000000000"),
        ("length", "1000000000"),
        ("depth", "0.000001"),
        ("cut_rate", "0.000001"),
    ] {
        order.fields.insert(key.into(), value.into());
    }
    assert_eq!(
        order.calculate().unwrap_err(),
        "Слишком большие значения для расчёта"
    );
}

fn plywood_order() -> Order {
    let path = std::path::PathBuf::from("target").join(format!(
        "plywood-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    let (tables, _, errors) = storage::load(&path);
    assert!(errors.is_empty(), "{errors:?}");
    std::fs::remove_dir_all(path).unwrap();
    let mut o = Order::blank([tables[5].clone(), tables[6].clone()], tables[7].clone());
    o.by_length = true;
    for (key, value) in [
        ("length", "30"),
        ("depth", "3"),
        ("x", "500"),
        ("y", "500"),
        ("sz", "18"),
    ] {
        o.fields.insert(key.into(), value.into());
    }
    o
}

#[test]
fn plywood_prices_for_thirty_meters() {
    let mut o = plywood_order();
    o.plywood.reverse();
    for (thickness, total) in [("6", 1334), ("10", 2259), ("12", 2259), ("18", 2824)] {
        o.fields.insert("sz".into(), thickness.into());
        let r = o.calculate().unwrap();
        assert_eq!(r.current().total, D::from(total), "{} мм", thickness);
    }
    let report = o.calculate().unwrap();
    assert_eq!(report.current().cost, D::new(14625, 1));
    assert_eq!(report.current().profit, D::new(13615, 1));
    o.fields.insert("speed".into(), "1".into());
    let slow = o.calculate().unwrap();
    assert_eq!(slow.current().cost, D::from(2925));
    assert_eq!(slow.current().total, D::from(3671));
    o.fields.insert("speed".into(), "0".into());
    assert!(o.calculate().is_err());
    o.fields.insert("speed".into(), "2".into());
    o.fields.insert("sz".into(), "30.01".into());
    assert!(o.calculate().is_err());
}

#[test]
fn service_minimum_excludes_stock() {
    let mut o = plywood_order();
    o.fields.insert("length".into(), "1".into());
    o.fields.insert("price".into(), "9000".into());
    assert_eq!(o.calculate().unwrap().current().total, D::from(2300));
    o.whole_sheet = true;
    assert_eq!(o.calculate().unwrap().current().total, D::from(12700));
    o.customer_material = true;
    assert_eq!(o.calculate().unwrap().current().total, D::from(1000));
    o.fields.insert("min".into(), "0".into());
    assert_eq!(o.calculate().unwrap().current().total, D::from(98));
}
